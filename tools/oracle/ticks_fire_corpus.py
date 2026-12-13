#!/usr/bin/env python3
"""Capture/audit bounded fire-block ticks (yq.a / yq.b) from the pinned Beta 1.7.3 client."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fixtures/ticks_fire"
ORACLE = ROOT / "tools/oracle/src/TicksFireOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_HASHES = {
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "yq": "f50b918dc91679185ed42e84ef5e16262ec9f69ab3c84fb9cd083db3ceda79c6",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
}
SCENES = [
    "idle-meta0", "idle-meta15", "burnable-wood-meta7", "burnable-leaves-meta15",
    "no-support", "rain-exposed", "rain-sheltered", "spread-into-air",
    "fire-neighbors", "y-zero", "loaded-edge", "infinite-burn-netherrack",
    "non-burnable-surround", "animate-support-smoke", "animate-free-particles",
    "animate-free-sound",
]
MAGIC = "#TICKS_FIRE_NATIVE\t1\t"
SETUP = ("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; "
         "explicit storage/loaded chunk sets; no save/provider reads")
METHODS = ("#methods\tuu.as.a(fd,III,Random) yq.a; uu.as.b(fd,III,Random) yq.b; "
           "fd.a/e/d/h/C/t/f/b/c intercepts; Random.nextInt/nextFloat")
BOUNDS = ("#bounds\tstorage chunks cx,cz=-1..1 unless listed; loaded subset for fd.c area; "
          "edits<=256 draws<=4096 per case; no TNT id 46 in scenes")
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
HEX8 = re.compile(r"[0-9a-f]{8}\Z")
HEX16 = re.compile(r"[0-9a-f]{16}\Z")
MAX_EDITS = 256
MAX_DRAWS = 4096
TRACE_PREFIXES = ("q\t", "draw\t", "edit\t", "schedule\t", "tnt\t", "sound\t", "particle\t",
                  "state\t", "queue\t", "summary\t")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _int(value: str) -> int:
    if not DECIMAL.fullmatch(value):
        raise ValueError("non-decimal value: " + value[:40])
    return int(value)


def _i64(value: str) -> int:
    number = _int(value)
    if not -(2 ** 63) <= number < 2 ** 63:
        raise ValueError("value outside signed i64")
    return number


def _i32(value: str) -> int:
    number = _int(value)
    if not -(2 ** 31) <= number < 2 ** 31:
        raise ValueError("value outside signed i32")
    return number


def _fields(line: str) -> dict[str, str]:
    result = {}
    for field in line.split("\t")[1:]:
        if "=" not in field:
            continue
        name, value = field.split("=", 1)
        if name in result:
            raise ValueError("duplicate header field")
        result[name] = value
    return result


def _coord(value: str) -> tuple[int, int, int]:
    parts = tuple(_i32(piece) for piece in value.split(","))
    if len(parts) != 3:
        raise ValueError("malformed coordinate")
    return parts


def _chunks(value: str) -> list[tuple[int, int]]:
    if not value:
        raise ValueError("empty chunk set")
    chunks = []
    for piece in value.split(";"):
        coords = tuple(_i32(part) for part in piece.split(","))
        if len(coords) != 2 or not (-1 <= coords[0] <= 1 and -1 <= coords[1] <= 1):
            raise ValueError("chunk outside bounded storage range")
        chunks.append(coords)
    if chunks != sorted(set(chunks)):
        raise ValueError("chunk set is not strictly sorted/unique")
    return chunks


def _cells(value: str, allow_empty: bool) -> list[tuple[int, int, int]]:
    if value == "-":
        if allow_empty:
            return []
        raise ValueError("empty cell set")
    cells = [_coord(piece) for piece in value.split(";")]
    if cells != sorted(set(cells)):
        raise ValueError("cell set is not strictly sorted/unique")
    return cells


def _state(value: str, totals: dict) -> dict:
    result = {}
    if value == "-":
        return result
    for cell in value.split(";"):
        position, sep, rest = cell.partition("=")
        if not sep or position in result:
            raise ValueError("malformed or duplicate state cell")
        _coord(position)
        pieces = rest.split(":")
        if len(pieces) != 2:
            raise ValueError("malformed state cell")
        block_id, meta = _int(pieces[0]), _int(pieces[1])
        if not (1 <= block_id <= 255) or not (0 <= meta <= 15):
            raise ValueError("state cell outside id/meta range")
        result[position] = (block_id, meta)
    tuples = [_coord(key) for key in result]
    if tuples != sorted(tuples):
        raise ValueError("state cells are not sorted")
    return result


def _queue(value: str) -> list[tuple[int, ...]]:
    if value == "-":
        return []
    entries = []
    for piece in value.split(";"):
        parts = tuple(_i64(field) for field in piece.split(":"))
        if len(parts) != 6:
            raise ValueError("malformed queue entry")
        x, y, z, block_id, due, seq = parts
        if not (0 <= block_id <= 255) or seq < 0:
            raise ValueError("queue entry outside contract")
        entries.append(parts)
    ordered = sorted(entries, key=lambda entry: (entry[4], entry[5]))
    if entries != ordered or len({entry[5] for entry in entries}) != len(entries):
        raise ValueError("queue is not strictly ordered by (due, sequence)")
    return entries


def _trace_row(parts: list[str], counters: dict) -> None:
    kind = parts[0]
    if kind == "q":
        counters["query_count"] += 1
        sub = parts[1]
        if sub == "block" and len(parts) == 6:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not 0 <= _int(parts[5]) <= 255:
                raise ValueError("block query id outside byte range")
            counters["q_block"] += 1
        elif sub == "meta" and len(parts) == 6:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not 0 <= _int(parts[5]) <= 15:
                raise ValueError("meta query outside nibble range")
            counters["q_meta"] += 1
        elif sub in ("air", "normal", "strike") and len(parts) == 6:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if parts[5] not in ("0", "1"):
                raise ValueError("malformed boolean query result")
            counters["q_" + sub] += 1
        elif sub == "raining" and len(parts) == 3:
            if parts[2] not in ("0", "1"):
                raise ValueError("malformed raining result")
            counters["q_raining"] += 1
        else:
            raise ValueError("unknown or malformed q row")
    elif kind == "draw":
        counters["draw_count"] += 1
        if parts[1] == "nextInt" and len(parts) == 4:
            bound, value = _int(parts[2]), _int(parts[3])
            if bound <= 0 or not 0 <= value < bound:
                raise ValueError("nextInt draw outside bound")
        elif parts[1] == "nextFloat" and len(parts) == 3:
            if not HEX8.fullmatch(parts[2]):
                raise ValueError("malformed nextFloat draw")
        else:
            raise ValueError("unknown draw row")
    elif kind == "edit":
        counters["edit_count"] += 1
        sub = parts[1]
        if sub == "f" and len(parts) == 7:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not 0 <= _int(parts[5]) <= 255 or parts[6] not in ("0", "1"):
                raise ValueError("malformed f edit")
            counters["edit_f"] += 1
        elif sub == "b" and len(parts) == 8:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not (0 <= _int(parts[5]) <= 255 and 0 <= _int(parts[6]) <= 15) or parts[7] not in ("0", "1"):
                raise ValueError("malformed b edit")
            counters["edit_b"] += 1
        elif sub == "meta" and len(parts) == 7:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not 0 <= _int(parts[5]) <= 15 or parts[6] not in ("0", "1"):
                raise ValueError("malformed meta edit")
            counters["edit_meta"] += 1
        else:
            raise ValueError("unknown edit row")
    elif kind == "schedule" and len(parts) == 6:
        _i32(parts[1]); _i32(parts[2]); _i32(parts[3])
        if not 0 <= _int(parts[4]) <= 255:
            raise ValueError("schedule id outside byte range")
        _i32(parts[5])
        counters["schedule_calls"] += 1
    elif kind == "tnt" and len(parts) == 4:
        _i32(parts[1]); _i32(parts[2]); _i32(parts[3])
        counters["tnt"] += 1
    elif kind == "sound" and len(parts) == 7:
        for piece in parts[2:5]:
            if not HEX16.fullmatch(piece):
                raise ValueError("malformed sound double bits")
        for piece in parts[5:7]:
            if not HEX8.fullmatch(piece):
                raise ValueError("malformed sound float bits")
        counters["sound_calls"] += 1
    elif kind == "particle" and len(parts) == 8:
        for piece in parts[2:8]:
            if not HEX16.fullmatch(piece):
                raise ValueError("malformed particle double bits")
        counters["particle_calls"] += 1
    else:
        raise ValueError("unknown trace row: " + kind)


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = SCENES if expected_cases is None else expected_cases
    try:
        text = raw.decode("ascii", errors="strict")
    except UnicodeDecodeError as error:
        raise ValueError("native fire capture is not ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise ValueError("native fire capture must use LF with a final LF")
    lines = text.splitlines()
    if len(lines) < 5 or not lines[0].startswith(MAGIC):
        raise ValueError("native fire header missing")
    header = _fields(lines[0])
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or fire classes changed")
    if lines[1:4] != [SETUP, METHODS, BOUNDS]:
        raise ValueError("synthetic setup, method provenance or bounds changed")

    cursor = 4
    cases, input_rows = [], []
    totals = {"query_count": 0, "draw_count": 0, "edit_count": 0}
    computed_totals = {}
    while cursor < len(lines):
        line = lines[cursor]
        if line.startswith("#totals\t"):
            break
        if not line.startswith("case\t"):
            raise ValueError("expected case at line %d" % (cursor + 1))
        parts = line.split("\t")
        if len(parts) != 7 or not NAME.fullmatch(parts[1]):
            raise ValueError("malformed case header")
        name = parts[1]
        if name in {case["name"] for case in cases}:
            raise ValueError("duplicate fire case")
        attrs = _fields("\t" + "\t".join(parts[2:]))
        if set(attrs) != {"seed", "time", "raining", "action", "target"}:
            raise ValueError("fire case metadata fields changed")
        _i64(attrs["seed"]); _i64(attrs["time"])
        if attrs["raining"] not in ("0", "1") or attrs["action"] not in ("tick", "animate"):
            raise ValueError("malformed fire case metadata")
        target = _coord(attrs["target"])
        if not (0 <= target[1] <= 127):
            raise ValueError("fire target y outside 0..127")
        input_rows.append(line)
        cursor += 1

        rows = {}
        for row_name in ("chunks", "loaded"):
            if cursor >= len(lines) or not lines[cursor].startswith(row_name + "\t"):
                raise ValueError("missing " + row_name + " row in " + name)
            value = lines[cursor].split("\t", 1)[1]
            rows[row_name] = _chunks(value)
            input_rows.append(lines[cursor])
            cursor += 1
        if not set(rows["loaded"]) <= set(rows["chunks"]):
            raise ValueError("loaded chunks are not a subset of storage chunks in " + name)
        blocks = {}
        while cursor < len(lines) and lines[cursor].startswith("block\t"):
            bparts = lines[cursor].split("\t")
            if len(bparts) != 6:
                raise ValueError("malformed block setup row")
            x, y, z = _i32(bparts[1]), _i32(bparts[2]), _i32(bparts[3])
            block_id, meta = _int(bparts[4]), _int(bparts[5])
            if not (0 <= y <= 127 and 0 <= block_id <= 255 and block_id != 46 and 0 <= meta <= 15):
                raise ValueError("block setup outside bounded contract")
            if (x, y, z) in blocks:
                raise ValueError("duplicate setup block cell")
            if (x >> 4, z >> 4) not in set(rows["chunks"]):
                raise ValueError("setup block outside storage chunks")
            blocks[(x, y, z)] = (block_id, meta)
            input_rows.append(lines[cursor])
            cursor += 1
        if cursor >= len(lines) or not lines[cursor].startswith("exposed\t"):
            raise ValueError("missing exposed row in " + name)
        exposed = _cells(lines[cursor].split("\t", 1)[1], allow_empty=True)
        input_rows.append(lines[cursor])
        cursor += 1

        counters = {"query_count": 0, "draw_count": 0, "edit_count": 0,
                    "q_block": 0, "q_meta": 0, "q_air": 0, "q_normal": 0,
                    "q_raining": 0, "q_strike": 0, "edit_f": 0, "edit_b": 0,
                    "edit_meta": 0, "schedule_calls": 0, "sound_calls": 0,
                    "particle_calls": 0}
        while cursor < len(lines) and lines[cursor].startswith(TRACE_PREFIXES) \
                and not lines[cursor].startswith(("state\t", "queue\t", "summary\t")):
            row_parts = lines[cursor].split("\t")
            _trace_row(row_parts, counters)
            if row_parts[:2] == ["q", "raining"] and row_parts[2] != attrs["raining"]:
                raise ValueError("raining query disagrees with case raining flag in " + name)
            cursor += 1
        if counters["draw_count"] > MAX_DRAWS or counters["edit_count"] > MAX_EDITS:
            raise ValueError("fire case exceeds draw/edit limits in " + name)
        if cursor >= len(lines) or not lines[cursor].startswith("state\t"):
            raise ValueError("state row missing in " + name)
        state = _state(lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else "-", counters)
        cursor += 1
        if cursor >= len(lines) or not lines[cursor].startswith("queue\t"):
            raise ValueError("queue row missing in " + name)
        queue = _queue(lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else "-")
        cursor += 1
        if cursor >= len(lines) or not lines[cursor].startswith("summary\t"):
            raise ValueError("summary row missing in " + name)
        summary = _fields(lines[cursor])
        if set(summary) != {"draws", "edits", "queue_size", "qy_f"}:
            raise ValueError("summary fields changed in " + name)
        draws, edits = _int(summary["draws"]), _int(summary["edits"])
        queue_size, qy_f = _int(summary["queue_size"]), _i64(summary["qy_f"])
        if draws != counters["draw_count"] or edits != counters["edit_count"]:
            raise ValueError("summary counts disagree with trace rows in " + name)
        if queue_size != len(queue):
            raise ValueError("queue size disagrees with queue row in " + name)
        if any(entry[5] >= qy_f for entry in queue):
            raise ValueError("queue sequence not below qy_f in " + name)
        if attrs["action"] == "tick" and qy_f != counters["schedule_calls"]:
            raise ValueError("qy_f disagrees with schedule calls in " + name)
        if attrs["action"] == "animate" and (queue_size != 0 or qy_f != 0):
            raise ValueError("animate case must not schedule in " + name)
        for key in totals:
            totals[key] += counters[key]
        for key, value in counters.items():
            if value and key not in totals:
                computed_totals[key] = computed_totals.get(key, 0) + value
        computed_totals["case_starts"] = computed_totals.get("case_starts", 0) + 1
        cursor += 1
        if cursor >= len(lines) or lines[cursor] != "#case_end\t" + name:
            raise ValueError("case terminator missing or mismatched for " + name)
        cursor += 1
        cases.append({"name": name, "attrs": attrs, "target": target, "chunks": rows["chunks"],
                      "loaded": rows["loaded"], "blocks": blocks, "exposed": exposed,
                      "state": state, "queue": queue,
                      "summary": {"draws": draws, "edits": edits, "queue_size": queue_size,
                                  "qy_f": qy_f}})

    if cursor >= len(lines) or not lines[cursor].startswith("#totals\t"):
        raise ValueError("totals trailer missing")
    total_fields = {}
    for token in lines[cursor].split("\t", 1)[1].split(";"):
        key, sep, value = token.partition("=")
        if not sep or key in total_fields:
            raise ValueError("malformed totals token")
        total_fields[key] = _int(value)
    if cursor + 1 != len(lines):
        raise ValueError("trailing native fire rows")
    if [case["name"] for case in cases] != expected:
        raise ValueError("native fire matrix is incomplete or out of order")
    if total_fields != computed_totals:
        raise ValueError("totals trailer disagrees with parsed trace rows")
    return {
        "cases": cases,
        "case_count": len(cases),
        **totals,
        "input_rows": input_rows,
        "input_sha256": digest(("\n".join(input_rows) + "\n").encode("ascii")),
        "native_sha256": digest(raw),
        "totals": total_fields,
        "repeatable": True,
    }


def configured_jar() -> Path:
    configured = os.environ.get("MINECRAFT_BETA_173_JAR")
    if configured:
        return Path(configured).expanduser().resolve(strict=True)
    config = ROOT / "config/local.toml"
    if config.is_file():
        for line in config.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line.startswith("client_jar") and "=" in line:
                return (ROOT / line.split("=", 1)[1].strip().strip('"')).resolve(strict=True)
    raise ValueError("MINECRAFT_BETA_173_JAR/config client_jar not configured")


def one_live(jar: Path, run_dir: Path) -> bytes:
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
         "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, timeout=120)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "TicksFireOracle", str(jar)]
    result = subprocess.run(command, capture_output=True, timeout=180)
    if result.returncode or result.stderr:
        raise RuntimeError("native fire oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def fixture_check(raw_override: bytes | None = None,
                  input_override: bytes | None = None) -> dict:
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("fire audit does not bind frozen native bytes and client JAR")
    if audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("fire audit class hashes differ from pins")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("fire audit does not bind the Java adapter source")
    input_bytes = (FIXTURES / "input.tsv").read_bytes() if input_override is None else input_override
    if input_bytes != ("\n".join(result["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("fire input file differs from the native setup matrix")
    if audit.get("input_sha256") != result["input_sha256"]:
        raise ValueError("fire input hash does not match the native setup matrix")
    for key in ("case_count", "query_count", "draw_count", "edit_count"):
        if audit.get(key) != result[key]:
            raise ValueError("fire audit count differs: " + key)
    if audit.get("captures") != 2 or audit.get("repeat_identical") is not True:
        raise ValueError("fire audit does not prove two identical captures")
    if audit.get("save_access") is not False:
        raise ValueError("fire audit claims save access")
    if audit.get("totals") != result["totals"]:
        raise ValueError("fire audit totals differ from the native trailer")
    return result


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live fire capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="ticks-fire-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, temp / "first")
        second = one_live(jar, temp / "second")
    if first != second:
        raise AssertionError("independent native fire captures differ")
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    result = parse_native(first)
    audit = {key: result[key] for key in ("case_count", "query_count", "draw_count",
                                          "edit_count", "input_sha256", "native_sha256",
                                          "repeatable")}
    audit.update({"schema_version": 1, "jar_sha256": JAR_SHA,
                  "class_sha256": CLASS_HASHES,
                  "oracle_source_sha256": digest(ORACLE.read_bytes()),
                  "captures": 2, "repeat_identical": True, "save_access": False,
                  "totals": result["totals"]})
    if write:
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "input.tsv").write_text("\n".join(result["input_rows"]) + "\n", encoding="ascii")
        (FIXTURES / "native.tsv").write_bytes(first)
        (FIXTURES / "audit.json").write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n",
                                              encoding="utf-8")
    elif first != (FIXTURES / "native.tsv").read_bytes():
        raise AssertionError("live fire output differs from committed fixture")
    return audit


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true",
                        help="run the pinned original client in isolated memory worlds twice")
    parser.add_argument("--write", action="store_true",
                        help="freeze fixture after two independent identical captures")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    result = verify_live(write=args.write) if args.live else fixture_check()
    print(json.dumps({key: value for key, value in result.items() if key != "cases"}, indent=2))
