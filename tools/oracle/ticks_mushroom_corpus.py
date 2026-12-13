#!/usr/bin/env python3
"""Capture/audit bounded mushroom ticks (tl.a for ids 39/40) from the pinned Beta 1.7.3 client."""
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
FIXTURES = ROOT / "tests/fixtures/ticks_mushroom"
ORACLE = ROOT / "tools/oracle/src/TicksMushroomOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_HASHES = {
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "tl": "1838ab3568ff6100c5d3f0a8d8e270cfab5fb4296ca4ba394d700f13321cdc27",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
}
SCENES = [
    "mushroom-spread-39", "mushroom-spread-40", "mushroom-noop",
    "mushroom-light-ban", "mushroom-opacity-ban", "mushroom-target-occupied",
    "mushroom-y-boundary",
]
MAGIC = "#TICKS_MUSHROOM_NATIVE\t1\t"
SETUP = ("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; "
         "explicit saved-light constant; no save/provider reads")
METHODS = ("#methods\ttl.a(fd,III,Random) via uu.m[39]/uu.m[40]; "
           "fd.a/d/m/f intercepts; Random.nextInt")
BOUNDS = "#bounds\tstorage chunks cx,cz=-1..1; edits<=16 draws<=256 per case"
CHUNKS_ROW = "chunks\t-1,-1;-1,0;-1,1;0,-1;0,0;0,1;1,-1;1,0;1,1"
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
HEX8 = re.compile(r"[0-9a-f]{8}\Z")
MAX_EDITS = 16
MAX_DRAWS = 256
TRACE_PREFIXES = ("q\t", "draw\t", "edit\t", "state\t", "queue\t", "summary\t")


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


def _state(value: str) -> dict:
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
        elif sub == "air" and len(parts) == 6:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if parts[5] not in ("0", "1"):
                raise ValueError("malformed boolean query result")
            counters["q_air"] += 1
        elif sub == "light" and len(parts) == 6:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            if not 0 <= _int(parts[5]) <= 15:
                raise ValueError("saved-light query outside nibble range")
            counters["q_light"] += 1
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
        if parts[1] == "f" and len(parts) == 7:
            _i32(parts[2]); _i32(parts[3]); _i32(parts[4])
            block_id = _int(parts[5])
            if block_id not in (39, 40) or parts[6] not in ("0", "1"):
                raise ValueError("malformed mushroom f edit")
            counters["edit_f"] += 1
        else:
            raise ValueError("unknown edit row")
    else:
        raise ValueError("unknown trace row: " + kind)


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = SCENES if expected_cases is None else expected_cases
    try:
        text = raw.decode("ascii", errors="strict")
    except UnicodeDecodeError as error:
        raise ValueError("native mushroom capture is not ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise ValueError("native mushroom capture must use LF with a final LF")
    lines = text.splitlines()
    if len(lines) < 5 or not lines[0].startswith(MAGIC):
        raise ValueError("native mushroom header missing")
    header = _fields(lines[0])
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or mushroom classes changed")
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
        if len(parts) != 5 or not NAME.fullmatch(parts[1]):
            raise ValueError("malformed case header")
        name = parts[1]
        if name in {case["name"] for case in cases}:
            raise ValueError("duplicate mushroom case")
        attrs = _fields("\t" + "\t".join(parts[2:]))
        if set(attrs) != {"seed", "savelight", "target"}:
            raise ValueError("mushroom case metadata fields changed")
        _i64(attrs["seed"])
        savelight = _int(attrs["savelight"])
        if not 0 <= savelight <= 15:
            raise ValueError("savelight outside nibble range")
        target = _coord(attrs["target"])
        if not (0 <= target[1] <= 127):
            raise ValueError("mushroom target y outside 0..127")
        input_rows.append(line)
        cursor += 1
        if cursor >= len(lines) or lines[cursor] != CHUNKS_ROW:
            raise ValueError("missing or changed chunks row in " + name)
        input_rows.append(lines[cursor])
        cursor += 1
        blocks = {}
        while cursor < len(lines) and lines[cursor].startswith("block\t"):
            bparts = lines[cursor].split("\t")
            if len(bparts) != 6:
                raise ValueError("malformed block setup row")
            x, y, z = _i32(bparts[1]), _i32(bparts[2]), _i32(bparts[3])
            block_id, meta = _int(bparts[4]), _int(bparts[5])
            if not (0 <= y <= 127 and 0 <= block_id <= 255 and 0 <= meta <= 15):
                raise ValueError("block setup outside bounded contract")
            if (x, y, z) in blocks:
                raise ValueError("duplicate setup block cell")
            if not (-1 <= (x >> 4) <= 1 and -1 <= (z >> 4) <= 1):
                raise ValueError("setup block outside storage chunks")
            blocks[(x, y, z)] = (block_id, meta)
            input_rows.append(lines[cursor])
            cursor += 1
        if blocks.get(target, (0, 0))[0] not in (39, 40):
            raise ValueError("mushroom target block is not id 39/40 in " + name)

        counters = {"query_count": 0, "draw_count": 0, "edit_count": 0,
                    "q_block": 0, "q_air": 0, "q_light": 0, "edit_f": 0}
        while cursor < len(lines) and lines[cursor].startswith(TRACE_PREFIXES) \
                and not lines[cursor].startswith(("state\t", "queue\t", "summary\t")):
            row_parts = lines[cursor].split("\t")
            _trace_row(row_parts, counters)
            if row_parts[:2] == ["q", "light"] and _int(row_parts[5]) != savelight:
                raise ValueError("saved-light query disagrees with case savelight in " + name)
            cursor += 1
        if counters["draw_count"] > MAX_DRAWS or counters["edit_count"] > MAX_EDITS:
            raise ValueError("mushroom case exceeds draw/edit limits in " + name)
        # The first draw must be the nextInt(100) gate of tl.a.
        if counters["draw_count"] == 0:
            raise ValueError("mushroom case without the gate draw in " + name)
        if cursor >= len(lines) or not lines[cursor].startswith("state\t"):
            raise ValueError("state row missing in " + name)
        state = _state(lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else "-")
        cursor += 1
        if cursor >= len(lines) or lines[cursor] != "queue\t-":
            raise ValueError("mushroom queue row must be empty in " + name)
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
        if queue_size != 0 or qy_f != 0:
            raise ValueError("mushroom case must not schedule in " + name)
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
        cases.append({"name": name, "attrs": attrs, "target": target, "blocks": blocks,
                      "state": state,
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
        raise ValueError("trailing native mushroom rows")
    if [case["name"] for case in cases] != expected:
        raise ValueError("native mushroom matrix is incomplete or out of order")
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
               os.pathsep.join((str(classes), str(jar))), "TicksMushroomOracle", str(jar)]
    result = subprocess.run(command, capture_output=True, timeout=180)
    if result.returncode or result.stderr:
        raise RuntimeError("native mushroom oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def fixture_check(raw_override: bytes | None = None,
                  input_override: bytes | None = None) -> dict:
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("mushroom audit does not bind frozen native bytes and client JAR")
    if audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("mushroom audit class hashes differ from pins")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("mushroom audit does not bind the Java adapter source")
    input_bytes = (FIXTURES / "input.tsv").read_bytes() if input_override is None else input_override
    if input_bytes != ("\n".join(result["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("mushroom input file differs from the native setup matrix")
    if audit.get("input_sha256") != result["input_sha256"]:
        raise ValueError("mushroom input hash does not match the native setup matrix")
    for key in ("case_count", "query_count", "draw_count", "edit_count"):
        if audit.get(key) != result[key]:
            raise ValueError("mushroom audit count differs: " + key)
    if audit.get("captures") != 2 or audit.get("repeat_identical") is not True:
        raise ValueError("mushroom audit does not prove two identical captures")
    if audit.get("save_access") is not False:
        raise ValueError("mushroom audit claims save access")
    if audit.get("totals") != result["totals"]:
        raise ValueError("mushroom audit totals differ from the native trailer")
    return result


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live mushroom capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="ticks-mushroom-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, temp / "first")
        second = one_live(jar, temp / "second")
    if first != second:
        raise AssertionError("independent native mushroom captures differ")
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
        raise AssertionError("live mushroom output differs from committed fixture")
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
