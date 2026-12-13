#!/usr/bin/env python3
"""Retained-evidence review for SAVE-001 reports, including synthetic mutations."""
import json
from pathlib import Path
import zlib

try:
    import run as parity
    from save_run import compare_canonical, NATIVE, LIVE, AUDIT
except ImportError:
    from tools.parity import run as parity
    from tools.parity.save_run import compare_canonical, NATIVE, LIVE, AUDIT

try:
    from tools.oracle import save_corpus
except ImportError:
    import save_corpus

ROOT = parity.ROOT


def require(condition, message):
    if not condition:
        raise SystemExit(f"FAIL: {message}")


def rows(data):
    return [line.split("\t") for line in data.decode("utf-8").splitlines()]


def rows_text(table):
    return "".join("\t".join(row) + "\n" for row in table).encode("utf-8")


def encode_tag(tag, name=b""):
    kind, value = tag
    out = bytearray([kind]) + len(name).to_bytes(2, "big") + name
    if kind in (1, 2, 3, 4):
        out += int(value).to_bytes({1: 1, 2: 2, 3: 4, 4: 8}[kind], "big", signed=True)
    elif kind in (5, 6):
        out += value
    elif kind == 7:
        out += len(value).to_bytes(4, "big") + value
    elif kind == 8:
        out += len(value).to_bytes(2, "big") + value
    elif kind == 9:
        element, items = value
        out += bytes([element]) + len(items).to_bytes(4, "big")
        out += b"".join(encode_tag((element, item)) for item in items)
    elif kind == 10:
        for child_name, child in value.items():
            out += encode_tag(child, child_name)
        out += b"\x00"
    elif kind == 11:
        out += len(value).to_bytes(4, "big") + b"".join(int(item).to_bytes(4, "big", signed=True) for item in value)
    else:
        raise SystemExit(f"FAIL: cannot encode tag {kind}")
    return bytes(out)


def mutate_region_timestamp(path, slot):
    data = bytearray(Path(path).read_bytes())
    offset = 4096 + slot * 4
    timestamp = int.from_bytes(data[offset:offset + 4], "big")
    data[offset:offset + 4] = ((timestamp + 1) & 0xffffffff).to_bytes(4, "big")
    target = Path(path).with_suffix(".timestamp-mutated.mcr")
    target.write_bytes(bytes(data))
    return target


def mutate_region_neighbor(path, target_slot=0):
    """Replace one neighbor record with a changed, still valid NBT payload."""
    data = bytearray(Path(path).read_bytes())
    records = save_corpus.region_records(path)
    for slot, record in sorted(records.items()):
        if slot == target_slot:
            continue
        location = int.from_bytes(data[slot * 4:slot * 4 + 4], "big")
        offset, count = location >> 8, location & 255
        capacity = count * 4096 - 5
        kind, name, fields = save_corpus.nbt_root(record["raw"])
        if kind != 10 or b"Level" not in fields or fields[b"Level"][0] != 10:
            continue
        level = dict(fields[b"Level"][1])
        last = level.get(b"LastUpdate")
        if last is None or last[0] != 4:
            continue
        level[b"LastUpdate"] = (4, last[1] + 1)
        fields = dict(fields)
        fields[b"Level"] = (10, level)
        raw = encode_tag((10, fields))
        payload = zlib.compress(raw, 6)
        if len(payload) + 1 > capacity:
            continue
        record_bytes = (len(payload) + 1).to_bytes(4, "big") + b"\x02" + payload
        start = offset * 4096
        data[start:start + len(record_bytes)] = record_bytes
        data[start + len(record_bytes):start + count * 4096] = b"\x00" * (count * 4096 - len(record_bytes))
        changed_path = Path(path).with_suffix(".neighbor-mutated.mcr")
        changed_path.write_bytes(bytes(data))
        changed_records = save_corpus.region_records(changed_path)
        if changed_records[slot]["raw_sha256"] == record["raw_sha256"]:
            raise SystemExit("FAIL: synthetic neighbor mutation did not change the payload")
        return changed_path
    raise SystemExit("FAIL: fixture has no mutable neighbor slot")


def verify_save(path, report=None, mutations=False):
    path = Path(path)
    report = report if report is not None else json.loads(path.read_text())
    require(report.get("schema_version") == 1, "schema_version")
    require(report.get("suite") == "save", "suite")
    require(report.get("status") in {"pass", "fail", "error", "not_implemented", "skip"}, "status")
    require(report.get("reference_jar_sha256") == save_corpus.JAR_SHA, "pinned JAR hash")
    audit = json.loads((ROOT / AUDIT).read_text())
    require(report.get("reference_class_sha256") == audit["class_sha256"], "native class pins")
    native = (ROOT / NATIVE).read_bytes()
    require(report.get("expected_fixture_sha256") == save_corpus.sha256(native), "native fixture pin")
    require(report.get("input_sha256") == save_corpus.sha256((ROOT / LIVE).read_bytes()), "corpus hash")
    require(report.get("reference_output_sha256") == save_corpus.sha256(native),
            "native output differs from the committed pin")
    require(report.get("source_manifest") == audit["source_manifest"], "source manifest pin")
    if report.get("source_manifest_after"):
        require(report["source_manifest_after"] == report["source_manifest"], "source manifest changed")
    if report.get("source_hashes_after"):
        require(report["source_hashes_after"] == report["source_hashes"], "source snapshot changed")
    cases = save_corpus.parse_corpus((ROOT / LIVE).read_bytes())
    expected = rows(native)
    canonical = report.get("canonical_rows")
    require(canonical == expected, "canonical rows differ from native.tsv")
    require([row[0] for row in canonical] == [case["id"] for case in cases], "case order")
    for row in canonical:
        require(len(row) == len(save_corpus.CANON_FIELDS), "canonical row width")
        require(row[6] in {"updated", "unchanged"}, "last_played status")
        require(row[7] in {"source_plus_alloc", "unchanged"}, "size status")
        require(row[8] == "ok" and row[9] == "-", "Java side statuses")
    native_audit = report.get("native_audit", {})
    require(native_audit.get("jar_sha256") == save_corpus.JAR_SHA, "native audit JAR")
    require(native_audit.get("class_sha256") == audit["class_sha256"], "native audit classes")
    pristine = report.get("pristine_hashes", {})
    if isinstance(pristine.get("java"), dict):
        pristine = {"java": pristine}
    expected_copy = {key: value["sha256"] for key, value in audit["source_manifest"].items()
                     if key in save_corpus.INPUT_FILES}
    if "java" in pristine:
        require(pristine["java"] == expected_copy, "pristine copy hashes")
    elif pristine and all(isinstance(value, str) for value in pristine.values()):
        require(pristine == expected_copy, "pristine copy hashes")
    for label, process in report.get("processes", {}).items():
        require(isinstance(process.get("command"), list) and process.get("cwd"), f"{label}: process metadata")
        for stream in ("stdout", "stderr"):
            saved = Path(process[stream]).read_bytes()
            require(save_corpus.sha256(saved) == process[stream + "_sha256"], f"{label}: {stream} hash")
    if report["status"] == "pass":
        require(report.get("rust_canonical_rows"), "pass requires Rust rows")
        require(report.get("mismatch_count") == 0, "pass requires zero mismatches")
        comparison = compare_canonical(native, rows_text(report["rust_canonical_rows"]))
        require(comparison["mismatch_count"] == 0, "Rust rows no longer match")
    if report["status"] == "not_implemented":
        require("rust-run" not in report.get("processes", {}), "not_implemented must not claim a Rust run")
    if mutations:
        checks = []
        # Row-level mutations: every canonical field class must be rejected by the comparator.
        for name, index, replacement in (
                ("scalar", 1, lambda value: value[:-1] + ("0" if value[-1] != "0" else "1")),
                ("array-byte", 3, lambda value: value[:-1] + ("0" if value[-1] != "0" else "1")),
                ("player-slot", 2, lambda value: value[:-1] + ("0" if value[-1] != "0" else "1")),
                ("region-neighbor", 5, lambda value: value[:-1] + ("0" if value[-1] != "0" else "1")),
                ("timestamp-class", 6, lambda value: "1794161159")):
            changed = [row[:] for row in expected]
            changed[0][index] = replacement(changed[0][index])
            result = compare_canonical(native, rows_text(changed))
            require(result["mismatch_count"] >= 1, f"{name} mutation not detected")
            checks.append({"kind": name, "detected": True, "comparison": result})
        # Missing / extra / reordered native rows must not match the pinned hash.
        lines = native.decode("utf-8").splitlines()
        for name, table in (("missing", lines[:-1]), ("extra", lines + [lines[0]]),
                           ("reordered", lines[::-1])):
            altered = "\n".join(table).encode() + b"\n"
            require(save_corpus.sha256(altered) != audit["native_rows_sha256"],
                    f"{name} rows were not rejected")
            checks.append({"kind": name + "-row", "rejected": True})
        # Timestamp-only region mutation must not change a canonical projection.
        first = report["native_first_saves"][cases[0]["id"]]["region"]
        before = save_corpus.region_projection(first)
        timestamped = mutate_region_timestamp(first, 0)
        after = save_corpus.region_projection(timestamped)
        require(after["target_nbt_sha256"] == before["target_nbt_sha256"]
                and after["other_slots_sha256"] == before["other_slots_sha256"],
                "timestamp-only mutation changed the canonical region projection")
        checks.append({"kind": "timestamp-excluded", "detected": False, "ignored": True})
        # Neighbor payload mutation must change the logical-slot projection.
        neighbor = mutate_region_neighbor(first, 0)
        changed = save_corpus.region_projection(neighbor)
        require(changed["other_slots_sha256"] != before["other_slots_sha256"],
                "neighbor payload mutation was not detected")
        checks.append({"kind": "region-neighbor-payload", "detected": True})
        saved = path.resolve().parent / "review-mutations.json"
        saved.write_text(json.dumps({"kind": "synthetic mutations of retained evidence; not live parity",
                                    "checks": checks}, indent=2) + "\n")
        print(f"PASS: mutations rejected={sum(1 for c in checks if c.get('detected') or c.get('rejected'))} "
              f"ignored={sum(1 for c in checks if c.get('ignored'))}: {saved}")
    print(f"PASS: saved save evidence: cases={len(canonical)} status={report['status']}")
    return 0


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--mutations", action="store_true")
    args = parser.parse_args(argv)
    return verify_save(args.report, mutations=args.mutations)


if __name__ == "__main__":
    raise SystemExit(main())
