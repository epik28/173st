#!/usr/bin/env python3
"""Capture and verify the native Beta 1.7.3 mob/entity corpus (ENTITIES-001-C01)."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src/EntityMobOracle.java"
FIXTURE = ROOT / "tests/fixtures/entities"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SCHEMA = "1"
CLASS_NAMES = (
    "sn", "ls", "gs", "ii", "bg", "gz", "jc", "fw", "dh", "d",
    "hl", "ju", "cy", "fd", "eq", "iz", "nu",
)
MOBS = ("Creeper", "Pig", "Sheep", "Zombie")
SEEDS = (0, 1, 42, 12345)
TICKS = (0, 1)
INPUTS = ("air", "wall")
CASE_COUNT = len(MOBS) * len(SEEDS) * len(TICKS) * len(INPUTS)
ROW_TYPES = ("registry", "damage", "drops", "wander", "target", "ai", "path", "spawn")
ROWS_PER_CASE = 7
EXPECTED_ROWS = 24 + CASE_COUNT * ROWS_PER_CASE
HEADER = f"#ENTITIES_NATIVE {SCHEMA} {JAR_SHA}"
ROW_HEADERS = (
    "#row registry name class id in_scope",
    "#row damage case_id mob seed tick input health_before amount by_before applied health_after by Z au aa ab av events",
    "#row drops case_id mob seed tick input item_id count events",
    "#row wander case_id mob seed tick input path_len tx ty tz events",
    "#row target case_id mob seed tick input found tx ty tz",
    "#row ai case_id mob seed tick input av ae path_len target_found attack_cooldown player_health events",
    "#row path case_id mob seed tick input found len nx ny nz finished entity_path_found entity_path_len",
    "#row spawn case_id mob seed tick input delay_before delay_after delay_bits spawned x_bits y_bits z_bits events",
)
METHOD_SIGNATURES = (
    "jc.a(String,fd):sn",
    "jc.a(sn):int",
    "jc.b(sn):String",
    "ls.a(sn,int):boolean",
    "ls.b(sn):void",
    "ls.q():void",
    "ls.b(int):void",
    "ii.E():void",
    "gz.g_():sn",
    "gz.o():void",
    "gz.a(sn,float):void",
    "fw.a(sn,sn,float):dh",
    "fw.a(sn,int,int,int,float):dh",
    "cy.n_():void",
    "cy.d():void",
    "fd.a(sn,int,int,int,float):dh",
)
NATIVE_CALLS = ("jc.a(String,fd);ls.a(sn,int);ls.b(sn);ls.q();ii.E();"
                "gz.o();fw.a(...);cy.n_()")
EVENT_TOKENS = frozenset({
    "add", "spawn", "effect:2", "effect:3", "path_coords", "path_entity",
    "particle:smoke", "particle:flame", "particle:explode", "sound:random.fuse",
    "sound:random.hurt", "sound:mob.creeper", "sound:mob.pig", "sound:mob.sheep",
    "sound:mob.zombiehurt", "move", "angle",
})
MANIFEST_FIELDS = (
    "schema_version", "jar_sha256", "source_sha256", "output_sha256",
    "capture_output_sha256", "capture_audit_sha256", "class_sha256",
    "class_source", "method_signatures", "case_count", "row_count",
    "row_type_counts", "math_random_calls", "registry_probe_ok",
    "native_calls", "provenance_sha256", "tsv_schema",
)
FIELD_COUNTS = {
    "registry": 5, "damage": 18, "drops": 9, "wander": 11,
    "target": 10, "ai": 13, "path": 14, "spawn": 14,
}


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def pinned_jar(path: pathlib.Path) -> pathlib.Path:
    path = path.resolve()
    if not path.is_file() or sha(path.read_bytes()) != JAR_SHA:
        raise ValueError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar: pathlib.Path) -> dict[str, str]:
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha(archive.read(f"{name}.class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise ValueError(f"cannot verify pinned JAR class entries: {exc}") from exc


def canonical_int(field: str, context: str) -> int:
    if not re.fullmatch(r"-?(?:0|[1-9][0-9]*)", field):
        raise ValueError(f"{context}: non-canonical integer {field!r}")
    return int(field, 10)


def raw_bits(field: str, context: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{16}", field):
        raise ValueError(f"{context}: value is not 16 lowercase hex digits: {field!r}")
    return field


def sha_hex(field: str, context: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{64}", field):
        raise ValueError(f"{context}: value is not a lowercase SHA-256: {field!r}")
    return field


def case_context(fields: list[str], context: str) -> tuple[str, int, int, str]:
    if len(fields) < 6:
        raise ValueError(f"{context}: row is too short for a case prefix")
    case_id, mob, seed, tick, input_name = fields[1:6]
    expected = f"{mob}|{int(seed):05d}|{int(tick)}|{input_name}" if seed.isdecimal() and tick.isdecimal() else None
    if case_id != expected:
        raise ValueError(f"{context}: case_id does not match cases prefix")
    if mob not in MOBS or input_name not in INPUTS:
        raise ValueError(f"{context}: mob/input outside captured matrix")
    if canonical_int(seed, context) not in SEEDS or canonical_int(tick, context) not in TICKS:
        raise ValueError(f"{context}: seed/tick outside captured matrix")
    return case_id, mob, int(seed), int(tick), input_name


def expected_case_order() -> list[str]:
    return [f"{mob}|{seed:05d}|{tick}|{input_name}"
            for mob in MOBS for seed in SEEDS for tick in TICKS for input_name in INPUTS]


def parse_events(field: str, context: str) -> None:
    if field == "-":
        return
    for token in field.split(","):
        if token in EVENT_TOKENS:
            continue
        if re.fullmatch(r"path_(?:coords|entity):-?[0-9]+;-?[0-9]+;-?[0-9]+", token):
            continue
        if re.fullmatch(r"drop:[0-9]+:[0-9]+", token):
            continue
        if re.fullmatch(r"(?:move|angle):[0-9a-f]{16},[0-9a-f]{16}", token):
            continue
        raise ValueError(f"{context}: unknown event token {token!r}")


def parse_native(output: bytes) -> list[tuple[str, tuple[str, ...]]]:
    """Strictly parse the native TSV. Raises ValueError on any shape/order/domain defect."""
    if not output.endswith(b"\n") or b"\r" in output:
        raise ValueError("native entity output must use LF line endings and end with LF")
    try:
        lines = output.decode("ascii").splitlines()
    except UnicodeDecodeError as exc:
        raise ValueError("native entity output must be ASCII") from exc
    header_size = 1 + len(CLASS_NAMES) + len(ROW_HEADERS)
    if len(lines) < header_size + EXPECTED_ROWS:
        raise ValueError("native entity output is truncated")
    if lines[0] != HEADER:
        raise ValueError("native entity header or JAR hash mismatch")
    for offset, name in enumerate(CLASS_NAMES, start=1):
        fields = lines[offset].split(" ")
        if len(fields) != 3 or fields[0] != "#class_sha256" or fields[1] != name:
            raise ValueError(f"class hash row {offset} is malformed or reordered")
        sha_hex(fields[2], f"class hash row {offset}")
    for offset, expected in enumerate(ROW_HEADERS, start=1 + len(CLASS_NAMES)):
        if lines[offset] != expected:
            raise ValueError(f"row schema header {offset} is malformed or reordered")

    rows = lines[header_size:]
    if len(rows) != EXPECTED_ROWS:
        raise ValueError(f"native entity corpus must contain exactly {EXPECTED_ROWS} rows, got {len(rows)}")

    result: list[tuple[str, tuple[str, ...]]] = []
    parsed_registry: set[str] = set()
    for index, line in enumerate(rows):
        context = f"row {index}"
        fields = line.split("\t")
        kind = fields[0]
        if kind not in FIELD_COUNTS:
            raise ValueError(f"{context}: unknown row type {kind!r}")
        if len(fields) != FIELD_COUNTS[kind]:
            raise ValueError(f"{context}: {kind} expected {FIELD_COUNTS[kind]} fields, got {len(fields)}")

        if index < 24:
            if kind != "registry":
                raise ValueError(f"{context}: registry rows must come first")
            name, native_class, native_id, in_scope = fields[1:5]
            if not re.fullmatch(r"[A-Za-z]+", name) or not re.fullmatch(r"[a-z]{2}", native_class):
                raise ValueError(f"{context}: malformed registry name/class")
            canonical_int(native_id, context)
            if in_scope not in ("0", "1") or (name in MOBS) != (in_scope == "1"):
                raise ValueError(f"{context}: registry in_scope flag mismatch")
            if name in parsed_registry:
                raise ValueError(f"{context}: duplicate registry name {name!r}")
            if parsed_registry and name <= max(parsed_registry):
                raise ValueError(f"{context}: registry rows are not in lexicographic order")
            parsed_registry.add(name)
            result.append((kind, tuple(fields[1:])))
            continue

        case_index = (index - 24) // ROWS_PER_CASE
        type_index = (index - 24) % ROWS_PER_CASE
        expected_type = ROWTYPE_ORDER[type_index]
        if kind != expected_type:
            raise ValueError(f"{context}: expected {expected_type} row, got {kind}")
        case_id, mob, seed, tick, input_name = case_context(fields, context)
        if case_id != expected_case_order()[case_index]:
            raise ValueError(f"{context}: case rows are not in lexicographic case order")

        if kind == "damage":
            health_before, amount, by_before, applied, health_after, by, z, au, aa, ab, av = fields[6:17]
            for value in (health_before, amount, by_before, health_after, by, z, au, aa, ab, av):
                canonical_int(value, context)
            if applied not in ("0", "1") or health_before != "20" or amount not in ("2", "3"):
                raise ValueError(f"{context}: damage state outside captured contract")
            parse_events(fields[17], context)
        elif kind == "drops":
            canonical_int(fields[6], context)
            canonical_int(fields[7], context)
            parse_events(fields[8], context)
        elif kind == "wander":
            for value in fields[6:10]:
                canonical_int(value, context)
            parse_events(fields[10], context)
        elif kind == "target":
            if fields[6] not in ("0", "1"):
                raise ValueError(f"{context}: target found must be 0/1")
            for value in fields[7:10]:
                canonical_int(value, context)
        elif kind == "ai":
            for value in fields[6:12]:
                canonical_int(value, context)
            parse_events(fields[12], context)
        elif kind == "path":
            for value in fields[6:14]:
                canonical_int(value, context)
            if any(value not in ("0", "1") for value in (fields[6], fields[11], fields[12])):
                raise ValueError(f"{context}: path flags must be 0/1")
        elif kind == "spawn":
            canonical_int(fields[6], context)
            canonical_int(fields[7], context)
            for value in fields[9:13]:
                canonical_int(value, context)
            if fields[9] not in ("0", "1"):
                raise ValueError(f"{context}: spawn flags/bits outside captured contract")
            for index in (8, 10, 11, 12):
                raw_bits(fields[index], context)
            parse_events(fields[13], context)
        result.append((kind, tuple(fields[1:])))
    return result


ROWTYPE_ORDER = ("damage", "drops", "wander", "target", "ai", "path", "spawn")


def summarize(rows: list[tuple[str, tuple[str, ...]]]) -> dict:
    counts = {kind: 0 for kind in ROW_TYPES}
    for kind, _ in rows:
        counts[kind] += 1
    return {"row_type_counts": counts, "case_count": CASE_COUNT, "row_count": len(rows)}


def audit_fields(stderr: bytes) -> dict[str, list[str]]:
    if b"\r" in stderr:
        raise ValueError("native audit must use LF line endings")
    result: dict[str, list[str]] = {}
    for line in stderr.decode("ascii", "strict").splitlines():
        if not line.startswith("AUDIT "):
            continue
        fields = line.split(" ", 2)
        if len(fields) != 3:
            raise ValueError("malformed native audit line")
        result.setdefault(fields[1], []).append(fields[2])
    return result


def audit_bytes(stderr: bytes) -> bytes:
    return b"".join(line + b"\n" for line in stderr.splitlines() if line.startswith(b"AUDIT "))


def expected_audit(jar: pathlib.Path, hashes: dict[str, str]) -> dict[str, list[str]]:
    expected: dict[str, list[str]] = {
        "schema": [SCHEMA],
        "jar_sha256": [JAR_SHA],
        "jar_sha256_after": [JAR_SHA],
        "class_sha256": [f"{name} {hashes[name]}" for name in CLASS_NAMES],
        "class_source": [f"{name} {jar}" for name in CLASS_NAMES],
        "method_signature": list(METHOD_SIGNATURES),
        "case_count": [str(CASE_COUNT)],
        "row_count": [str(EXPECTED_ROWS)],
        "registry_probe_ok": ["1"],
        "math_random_calls": ["0"],
        "native_calls": [NATIVE_CALLS],
    }
    return expected


def validate_audit(stderr: bytes, jar: pathlib.Path, hashes: dict[str, str]) -> None:
    actual = audit_fields(stderr)
    expected = expected_audit(jar, hashes)
    if actual != expected:
        raise ValueError(f"native audit mismatch: expected {sorted(expected)}, got {sorted(actual)}")


def capture(jar: pathlib.Path, build: pathlib.Path) -> tuple[bytes, bytes]:
    javac, java = shutil.which("javac"), shutil.which("java")
    if not javac or not java:
        raise ValueError("javac and java are required for the native entity audit")
    classes = build / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        [javac, "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(classes), str(SOURCE)],
        capture_output=True, timeout=60, check=False,
    )
    if compiled.returncode:
        raise ValueError("javac failed: " + compiled.stderr.decode("utf-8", "replace")[-3000:])
    result = subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", f"{classes}{os.pathsep}{jar}",
         "EntityMobOracle", str(jar)],
        capture_output=True, timeout=60, check=False,
    )
    if result.returncode:
        raise ValueError("native oracle failed: " + result.stderr.decode("utf-8", "replace")[-3000:])
    parse_native(result.stdout)
    validate_audit(result.stderr, jar, class_hashes(jar))
    return result.stdout, result.stderr


def provenance(manifest: dict) -> bytes:
    lines = [
        "# ENTITIES-001 native mob/entity corpus provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        f"jar_sha256={manifest['jar_sha256']}",
        f"source_sha256={manifest['source_sha256']['EntityMobOracle.java']}",
        "java_compile_release=8",
        "instances=sun.misc.Unsafe.allocateInstance of subclasses; RNG via reflection (sn.bs, fd.r)",
        "world=synthetic fd subclass returning deterministic block/material/collision answers",
        "native_calls=" + manifest["native_calls"],
        "registry=jc static maps jc.a(String,fd) + jc.a(sn)/jc.b(sn) cross-check for four in-scope mobs",
        "method_signatures=" + ";".join(manifest["method_signatures"]),
        "synthetic_mutations=separate from live rows; no GUI/LWJGL, no user world, no server JAR",
        f"case_count={manifest['case_count']}",
        f"row_count={manifest['row_count']}",
        "row_type_counts=" + ",".join(f"{k}:{v}" for k, v in sorted(manifest["row_type_counts"].items())),
        f"math_random_calls={manifest['math_random_calls']} (source supplied, distance > 0.01)",
        f"native.tsv sha256={manifest['output_sha256']}",
        "Columns are tab separated with LF endings; doubles are Double.doubleToRawLongBits as 16 hex.",
        "No Rust code, JAR, class file, save or game asset is stored in Git.",
        "",
    ]
    text = "\n".join(lines)
    if not text.isascii():
        raise ValueError("provenance must be ASCII")
    return text.encode("ascii")


def manifest_from(jar: pathlib.Path, source_bytes: bytes, output: bytes,
                  stderr: bytes, hashes: dict[str, str]) -> dict:
    rows = parse_native(output)
    return {
        "schema_version": int(SCHEMA),
        "jar_sha256": sha(jar.read_bytes()),
        "source_sha256": {"EntityMobOracle.java": sha(source_bytes)},
        "output_sha256": sha(output),
        "capture_output_sha256": [sha(output), sha(output)],
        "capture_audit_sha256": sha(audit_bytes(stderr)),
        "class_sha256": hashes,
        "class_source": {name: str(jar) for name in CLASS_NAMES},
        "method_signatures": list(METHOD_SIGNATURES),
        **summarize(rows),
        "math_random_calls": 0,
        "registry_probe_ok": True,
        "native_calls": NATIVE_CALLS,
        "tsv_schema": {"header": HEADER, "row_headers": list(ROW_HEADERS),
                       "separator": "tab", "line_ending": "LF",
                       "double_encoding": "Double.doubleToRawLongBits as 16 lowercase hex",
                       "case_order": [c for c in expected_case_order()]},
    }


def _set_provenance_hash(manifest: dict) -> dict:
    result = dict(manifest)
    result["provenance_sha256"] = sha(provenance(result))
    return result


def validate_manifest(manifest: dict, source_bytes: bytes, jar: pathlib.Path,
                      output: bytes, stderr: bytes) -> None:
    missing = [field for field in MANIFEST_FIELDS if field not in manifest]
    if missing:
        raise ValueError("audit manifest is missing fields: " + ", ".join(missing))
    actual = _set_provenance_hash(manifest_from(
        jar, source_bytes, output, stderr, class_hashes(jar)))
    for field in MANIFEST_FIELDS:
        if manifest[field] != actual[field]:
            raise ValueError(f"audit manifest {field} mismatch")


def run(jar_path: pathlib.Path, live: bool, write: bool) -> None:
    jar = pinned_jar(jar_path)
    source_bytes = SOURCE.read_bytes()
    hashes = class_hashes(jar)
    if live:
        with tempfile.TemporaryDirectory(prefix="entities-oracle-") as temporary:
            base = pathlib.Path(temporary)
            captures = [capture(jar, base / f"run-{index}") for index in (1, 2)]
        if captures[0][0] != captures[1][0] or audit_bytes(captures[0][1]) != audit_bytes(captures[1][1]):
            raise ValueError("two independent native captures differ")
        output, stderr = captures[0]
        manifest = manifest_from(jar, source_bytes, output, stderr, hashes)
        manifest["capture_output_sha256"] = [sha(c[0]) for c in captures]
        manifest = _set_provenance_hash(manifest)
        document = provenance(manifest)
        if write:
            FIXTURE.mkdir(parents=True, exist_ok=True)
            (FIXTURE / "native.tsv").write_bytes(output)
            (FIXTURE / "audit.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
            (FIXTURE / "provenance.md").write_bytes(document)
        else:
            expected_output = (FIXTURE / "native.tsv").read_bytes()
            expected_manifest = json.loads((FIXTURE / "audit.json").read_text())
            expected_document = (FIXTURE / "provenance.md").read_bytes()
            if output != expected_output:
                raise ValueError("live native output differs from committed native.tsv")
            if expected_manifest != manifest:
                raise ValueError("live audit manifest differs from committed audit.json")
            if expected_document != document:
                raise ValueError("live provenance differs from committed provenance.md")
    else:
        output = (FIXTURE / "native.tsv").read_bytes()
        manifest = json.loads((FIXTURE / "audit.json").read_text())
        document = (FIXTURE / "provenance.md").read_bytes()
        if provenance(manifest) != document:
            raise ValueError("committed provenance.md differs from audit.json")
        # A saved audit has no stderr; all other fields are recomputed from the JAR and fixture.
        expected = manifest_from(jar, source_bytes, output, b"", hashes)
        expected["capture_audit_sha256"] = manifest.get("capture_audit_sha256")
        expected = _set_provenance_hash(expected)
        for field in MANIFEST_FIELDS:
            if manifest.get(field) != expected.get(field):
                raise ValueError(f"committed manifest {field} mismatch")

    rows = parse_native(output)
    summary = summarize(rows)
    print(f"PASS: {CASE_COUNT} native entity cases, {summary['row_count']} rows "
          f"({summary['row_type_counts']['registry']} registry); "
          f"native SHA-256 {sha(output)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=pathlib.Path, default=JAR)
    parser.add_argument("--live", action="store_true", help="run two fresh JVM captures")
    parser.add_argument("--write", action="store_true", help="replace the committed fixture after two fresh identical runs")
    args = parser.parse_args()
    try:
        run(args.jar, args.live, args.write)
    except (OSError, ValueError, subprocess.SubprocessError, json.JSONDecodeError,
            UnicodeDecodeError, zipfile.BadZipFile) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
