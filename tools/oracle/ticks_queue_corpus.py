#!/usr/bin/env python3
"""Capture/audit bounded scheduled block ticks (fd.c / fd.a(Z) / qy) from the pinned Beta 1.7.3 client."""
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
FIXTURES = ROOT / "tests/fixtures/ticks_queue"
ORACLE = ROOT / "tools/oracle/src/TicksQueueOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_HASHES = {
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "qy": "500a13a82592d4aa09a9b36de409138962f7a43e31f5bd6906976d4d01630c83",
    "yy": "1e86590ca96808f36ea4e6c2954211308ac551e6058820bc08556d687545e8b7",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "gk": "37e191ced3871708dc7b7d886419f29efd32d3fdd6a820b387538dff1b93ed57",
    "ne": "70418abbee83f92523cee98aa4eef49dcca2ec1b0bd9b5eba59828cec40a67c3",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
    "ei": "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef",
}
SCENES = [
    "dedup-due-preserved", "dedup-sequence-consumed", "same-pos-different-id",
    "due-then-sequence-order", "pump-limit-1000", "time-gate", "pump-forced",
    "stale-block-id", "unloaded-at-schedule", "unloaded-at-pump", "y-boundary",
    "delay-zero-negative", "remote-immediate", "block-id-zero",
    "reschedule-after-commit", "nested-schedule-on-instant-fall",
    "rng-shared-across-callbacks", "due-overflow-wrap",
]
MAGIC = "#TICKS_QUEUE_NATIVE\t1\t"
SETUP = ("#setup\tUnsafe fd with synthetic cl/wt; byte-array lm chunks only; "
         "explicit loaded chunk set; no save/provider reads")
METHODS = ("#methods\tfd.c(IIIII); fd.a(Z); qy(int,int,int,int)/a(long)/a(qy); "
           "gk.a(fd,III,Random); uu.a(fd,III,Random)")
BOUNDS = ("#bounds\tloaded chunks x,z=-2..2 or an explicit subset; y=-8..135 scheduling "
          "plus 0..127 blocks; at most 1005 pending entries")
SETUP_PREFIXES = ("case\t", "step\t", "place\t", "schedule\t", "unload\t", "bulk\t", "pump\t")
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
HEX64 = re.compile(r"[0-9a-f]{64}\Z")
QUEUE_FIELDS = 6
IDENTITY_FIELDS = 4
MAX_LOADED = 25
MAX_PENDING = 1005


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _int(value: str) -> int:
    if not DECIMAL.fullmatch(value):
        raise ValueError("non-decimal native value: " + value[:40])
    return int(value)


def _i64(value: str) -> int:
    number = _int(value)
    if not -(2 ** 63) <= number < 2 ** 63:
        raise ValueError("value outside signed i64: " + value[:40])
    return number


def _i32(value: str) -> int:
    number = _int(value)
    if not -(2 ** 31) <= number < 2 ** 31:
        raise ValueError("value outside signed i32: " + value[:40])
    return number


def _fields(line: str, prefix: str) -> dict[str, str]:
    if not line.startswith(prefix):
        raise ValueError("missing " + prefix.strip() + " header")
    result = {}
    for field in line.split("\t")[1:]:
        if "=" not in field:
            continue  # magic-line version token
        name, value = field.split("=", 1)
        if name in result:
            raise ValueError("duplicate header field")
        result[name] = value
    return result


def _entry(value: str, fields: int) -> tuple[int, ...]:
    parts = tuple(_i64(piece) for piece in value.split(":"))
    if len(parts) != fields:
        raise ValueError("malformed queue/identity entry")
    return parts


def _list(value: str, fields: int) -> list[tuple[int, ...]]:
    if not value:
        return []
    return [_entry(piece, fields) for piece in value.split(",")]


def _queue(value: str) -> tuple[list[tuple[int, ...]], bool]:
    if value.startswith("count="):
        summary = _fields("\t" + value, "\t")
        if set(summary) != {"count", "first", "last"}:
            raise ValueError("malformed queue summary")
        count = _int(summary["count"])
        if count <= 8:
            raise ValueError("queue summary for a short queue")
        first, last = _entry(summary["first"], QUEUE_FIELDS), _entry(summary["last"], QUEUE_FIELDS)
        return [first, last], True
    entries = _list(value, QUEUE_FIELDS)
    if len(entries) > MAX_PENDING:
        raise ValueError("pending queue exceeds 1005 entries")
    for entry in entries:
        if entry[5] < 0:
            raise ValueError("negative qy sequence")
    return entries, False


def _identities(value: str) -> tuple[list[tuple[int, ...]], bool]:
    if not value:
        return [], False
    if value.startswith("count="):
        summary = _fields("\t" + value, "\t")
        if set(summary) != {"count", "first", "last"}:
            raise ValueError("malformed identities summary")
        count = _int(summary["count"])
        if count <= 8:
            raise ValueError("identities summary for a short set")
        return [_entry(summary["first"], IDENTITY_FIELDS), _entry(summary["last"], IDENTITY_FIELDS)], True
    rows = [_entry(piece, IDENTITY_FIELDS) for piece in value.split(";")]
    if rows != sorted(set(rows)):
        raise ValueError("identity set is not strictly sorted/unique")
    return rows, False


def _loaded(value: str) -> list[tuple[int, int]]:
    if not value:
        raise ValueError("empty loaded chunk set")
    chunks = []
    for piece in value.split(";"):
        coords = tuple(_i32(part) for part in piece.split(","))
        if len(coords) != 2:
            raise ValueError("malformed loaded chunk coordinate")
        chunks.append(coords)
    if chunks != sorted(set(chunks)):
        raise ValueError("loaded chunk set is not strictly sorted/unique")
    if len(chunks) > MAX_LOADED:
        raise ValueError("loaded chunk set exceeds 25 chunks")
    return chunks


def _state(value: str) -> dict[str, int]:
    result = {}
    if not value:
        return result
    for cell in value.split(";"):
        position, sep, block = cell.partition("=")
        if not sep or position in result:
            raise ValueError("malformed or duplicate state cell")
        coords = tuple(_i32(part) for part in position.split(","))
        if len(coords) != 3:
            raise ValueError("malformed state coordinate")
        block_id = _int(block)
        if not 0 <= block_id <= 255:
            raise ValueError("state block id outside byte range")
        result[position] = block_id
    keys = list(result)
    tuples = [tuple(int(part) for part in key.split(",")) for key in keys]
    if tuples != sorted(tuples):
        raise ValueError("state cells are not sorted")
    return result


def _event(parts: list[str], counts: dict[str, int]) -> None:
    if len(parts) < 2 or parts[0] != "event":
        raise ValueError("malformed event row")
    kind = parts[1]
    if kind == "callback" and len(parts) == 7:
        block, x, y, z, draws = _int(parts[2]), _i32(parts[3]), _i32(parts[4]), _i32(parts[5]), _int(parts[6])
        if not 0 <= block <= 255 or draws < 0:
            raise ValueError("callback event outside contract")
        counts["callback"] += 1
    elif kind == "set" and len(parts) == 6:
        x, y, z, block = _i32(parts[2]), _i32(parts[3]), _i32(parts[4]), _int(parts[5])
        if not 0 <= block <= 255:
            raise ValueError("set event outside contract")
        counts["set"] += 1
    elif kind == "schedule" and len(parts) == 7:
        x, y, z, block, delay = _i32(parts[2]), _i32(parts[3]), _i32(parts[4]), _int(parts[5]), _i32(parts[6])
        if not 0 <= block <= 255:
            raise ValueError("schedule event outside contract")
        counts["schedule_event"] += 1
    elif kind == "spawn" and len(parts) == 6:
        block, x, y, z = _int(parts[2]), _i32(parts[3]), _i32(parts[4]), _i32(parts[5])
        if not 0 <= block <= 255:
            raise ValueError("spawn event outside contract")
        counts["spawn"] += 1
    elif kind == "draw" and len(parts) == 6:
        block, draw_kind, arg = _int(parts[2]), parts[3], parts[4]
        if not 0 <= block <= 255:
            raise ValueError("draw event block outside contract")
        if draw_kind == "nextInt":
            bound, value = _int(arg), _int(parts[5])
            if bound <= 0 or not 0 <= value < bound:
                raise ValueError("nextInt draw outside bound")
        elif draw_kind == "nextFloat":
            if arg != "-" or not re.fullmatch(r"[0-9a-f]{8}", parts[5]):
                raise ValueError("malformed nextFloat draw")
        else:
            raise ValueError("unknown draw kind")
        counts["draw"] += 1
    else:
        raise ValueError("unknown or malformed event kind")


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = SCENES if expected_cases is None else expected_cases
    try:
        lines = raw.decode("ascii", errors="strict").splitlines()
    except UnicodeDecodeError as error:
        raise ValueError("native queue capture is not ASCII") from error
    if len(lines) < 6 or not lines[0].startswith(MAGIC):
        raise ValueError("native queue header missing")
    header = _fields(lines[0], MAGIC)
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or queue classes changed")
    if lines[1:4] != [SETUP, METHODS, BOUNDS]:
        raise ValueError("synthetic setup, method provenance or bounds changed")

    cursor = 4
    cases, input_rows, totals = [], [], {"callback": 0, "set": 0, "schedule_event": 0,
                                         "spawn": 0, "draw": 0}
    steps = pumps = 0
    while cursor < len(lines):
        line = lines[cursor]
        if line.startswith("#totals\t"):
            break
        if not line.startswith("case\t"):
            raise ValueError("expected case at line %d" % (cursor + 1))
        parts = line.split("\t")
        if len(parts) < 2 or not NAME.fullmatch(parts[1]):
            raise ValueError("malformed case header")
        name = parts[1]
        if name in {case["name"] for case in cases}:
            raise ValueError("duplicate queue case")
        attrs = _fields("\t" + "\t".join(parts[2:]), "\t")
        allowed = {"seed", "gk_fall_instantly", "remote", "loaded"}
        if set(attrs) - allowed - {"queue_summary"} or not allowed <= set(attrs):
            raise ValueError("queue case metadata fields changed")
        if attrs.get("queue_summary", "0") not in {"0", "1"}:
            raise ValueError("malformed queue_summary flag")
        _i64(attrs["seed"])
        if attrs["gk_fall_instantly"] not in {"0", "1"} or attrs["remote"] not in {"0", "1"}:
            raise ValueError("malformed boolean case metadata")
        loaded = _loaded(attrs["loaded"])
        input_rows.append(line)
        cursor += 1

        case_steps = []
        while cursor < len(lines) and lines[cursor].startswith("step\t"):
            step_parts = lines[cursor].split("\t")
            if len(step_parts) != 3 or not NAME.fullmatch(step_parts[1]):
                raise ValueError("malformed step header")
            time = _i64(_fields("\t" + step_parts[2], "\t").get("time", "?"))
            if any(step["label"] == step_parts[1] for step in case_steps):
                raise ValueError("duplicate step label")
            input_rows.append(lines[cursor])
            cursor += 1
            actions = {"place": 0, "schedule": 0, "unload": 0, "bulk": 0, "pump": 0}
            while cursor < len(lines):
                current = lines[cursor].split("\t")
                if current[0] == "place" and len(current) == 5:
                    x, y, z, block = _i32(current[1]), _i32(current[2]), _i32(current[3]), _int(current[4])
                    if not 0 <= y <= 127 or not 0 <= block <= 255:
                        raise ValueError("place outside 0..127/byte id")
                    actions["place"] += 1
                elif current[0] == "schedule" and len(current) == 6:
                    x, y, z, block, delay = (_i32(current[1]), _i32(current[2]), _i32(current[3]),
                                            _int(current[4]), _i32(current[5]))
                    if not 0 <= block <= 255 or not -64 <= y <= 191:
                        raise ValueError("schedule outside bounded y/id")
                    actions["schedule"] += 1
                elif current[0] == "unload" and len(current) == 3:
                    _i32(current[1]), _i32(current[2])
                    actions["unload"] += 1
                elif current[0] == "bulk" and len(current) == 7:
                    count, x, y, z, block, delay = (_int(current[1]), _i32(current[2]), _i32(current[3]),
                                                    _i32(current[4]), _int(current[5]), _i32(current[6]))
                    if not 1 <= count <= MAX_PENDING or not 0 <= block <= 255:
                        raise ValueError("bulk outside contract")
                    actions["bulk"] += 1
                elif current[0] == "pump" and len(current) == 2:
                    if current[1] not in {"0", "1"} or actions["pump"]:
                        raise ValueError("malformed or duplicate pump")
                    actions["pump"] += 1
                else:
                    break
                input_rows.append(lines[cursor])
                cursor += 1
            if actions["pump"] > 1:
                raise ValueError("multiple pumps in one step")
            counts = {"callback": 0, "set": 0, "schedule_event": 0, "spawn": 0, "draw": 0}
            while cursor < len(lines) and lines[cursor].startswith("event\t"):
                _event(lines[cursor].split("\t"), counts)
                cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("queue\t"):
                raise ValueError("queue snapshot missing in %s/%s near line %d"
                                 % (name, step_parts[1], cursor + 1))
            queue_value = lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else ""
            queue_entries, queue_summary = _queue(queue_value)
            cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("identities\t"):
                raise ValueError("identity snapshot missing")
            identity_value = lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else ""
            identity_rows, identity_summary = _identities(identity_value)
            cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("state\t"):
                raise ValueError("state snapshot missing")
            state = _state(lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else "")
            cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("summary\t"):
                raise ValueError("summary missing")
            summary_parts = lines[cursor].split("\t")[1:]
            summary = _fields("\t" + "\t".join(summary_parts), "\t")
            if set(summary) != {"pump", "remaining", "qy_f", "e_size", "f_size", "draws"}:
                raise ValueError("summary fields changed")
            pump = summary["pump"]
            if pump not in {"none", "0", "1"} or summary["remaining"] not in {"0", "1"}:
                raise ValueError("malformed pump/remaining")
            qy_f, e_size, f_size, draws = (_i64(summary["qy_f"]), _int(summary["e_size"]),
                                           _int(summary["f_size"]), _int(summary["draws"]))
            if pump == "none" and actions["pump"]:
                raise ValueError("pump action without a pump summary")
            if pump != "none" and not actions["pump"]:
                raise ValueError("pump summary without a pump action")
            queue_count = (_int(_fields("\t" + queue_value, "\t")["count"])
                           if queue_summary else len(queue_entries))
            identity_count = (_int(_fields("\t" + identity_value, "\t")["count"])
                              if identity_summary else len(identity_rows))
            if (queue_summary or identity_summary) and attrs.get("queue_summary") != "1":
                raise ValueError("queue summary without the case flag")
            if e_size != queue_count or f_size != identity_count:
                raise ValueError("summary size does not match snapshots")
            if (summary["remaining"] == "1") != (e_size > 0):
                raise ValueError("remaining does not match queue size")
            if draws != counts["draw"]:
                raise ValueError("summary draw count does not match draw events")
            if not queue_summary:
                identities = {(entry[0], entry[1], entry[2], entry[3]) for entry in queue_entries}
                if identities != set(identity_rows):
                    raise ValueError("E/F identity sets disagree")
                ordered = sorted(queue_entries, key=lambda entry: (entry[4], entry[5]))
                if queue_entries != ordered:
                    raise ValueError("queue is not ordered by (due, sequence)")
                if any(entry[5] >= qy_f for entry in queue_entries):
                    raise ValueError("sequence not below qy.f")
            for key, value in counts.items():
                totals[key] += value
            cursor += 1
            steps += 1
            pumps += actions["pump"]
            case_steps.append({"label": step_parts[1], "time": time, "actions": actions,
                               "queue": queue_entries, "queue_summary": queue_summary,
                               "identities": identity_rows, "identity_summary": identity_summary,
                               "state": state, "summary": {**{key: summary[key] for key in summary},
                                                          "pump": pump, "qy_f": qy_f,
                                                          "e_size": e_size, "f_size": f_size,
                                                          "draws": draws},
                               "events": counts})
        if not case_steps:
            raise ValueError("case without steps")
        if cursor >= len(lines) or lines[cursor] != "#case_end\t" + name:
            raise ValueError("case terminator missing or mismatched for " + name)
        cursor += 1
        cases.append({"name": name, "attrs": attrs, "loaded": loaded, "steps": case_steps})

    if cursor >= len(lines) or not lines[cursor].startswith("#totals\t"):
        raise ValueError("totals trailer missing")
    if not lines[cursor].startswith("#totals\t"):
        raise ValueError("totals trailer missing")
    total_fields = {}
    for token in lines[cursor].split("\t", 1)[1].split(";"):
        name, sep, value = token.partition("=")
        if not sep or name in total_fields:
            raise ValueError("malformed totals token")
        total_fields[name] = value
        _int(value)
    if cursor + 1 != len(lines):
        raise ValueError("trailing native queue rows")

    if [case["name"] for case in cases] != expected:
        raise ValueError("native queue matrix is incomplete or out of order")
    if _int(total_fields.get("pump_calls", "0")) != pumps:
        raise ValueError("pump total does not match parsed steps")
    if _int(total_fields.get("callback_calls", "0")) != totals["callback"]:
        raise ValueError("callback total does not match events")
    if _int(total_fields.get("set_calls", "0")) != totals["set"]:
        raise ValueError("set total does not match events")
    if _int(total_fields.get("spawn_calls", "0")) != totals["spawn"]:
        raise ValueError("spawn total does not match events")
    scheduled = sum(1 for row in input_rows if row.startswith("schedule\t"))
    scheduled += sum(_int(row.split("\t")[1]) for row in input_rows if row.startswith("bulk\t"))
    scheduled += totals["schedule_event"]
    if _int(total_fields.get("schedule_calls", "0")) != scheduled:
        raise ValueError("schedule total does not match setup/bulk/nested calls")
    return {
        "cases": cases,
        "case_count": len(cases),
        "step_count": steps,
        "pump_count": pumps,
        "event_count": sum(totals.values()),
        "callback_count": totals["callback"],
        "schedule_event_count": totals["schedule_event"],
        "draw_count": totals["draw"],
        "input_rows": input_rows,
        "input_sha256": digest(("\n".join(input_rows) + "\n").encode("ascii")),
        "native_sha256": digest(raw),
        "totals": {key: _int(value) for key, value in total_fields.items()},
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
               os.pathsep.join((str(classes), str(jar))), "TicksQueueOracle", str(jar)]
    result = subprocess.run(command, capture_output=True, timeout=180)
    if result.returncode or result.stderr:
        raise RuntimeError("native queue oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def fixture_check(raw_override: bytes | None = None,
                  input_override: bytes | None = None) -> dict:
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("queue audit does not bind frozen native bytes and client JAR")
    if audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("queue audit class hashes differ from pins")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("queue audit does not bind the Java adapter source")
    input_bytes = (FIXTURES / "input.tsv").read_bytes() if input_override is None else input_override
    if input_bytes != ("\n".join(result["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("queue input file differs from the native setup matrix")
    if audit.get("input_sha256") != result["input_sha256"]:
        raise ValueError("queue input hash does not match the native setup matrix")
    for key in ("case_count", "step_count", "pump_count", "event_count",
                "callback_count", "schedule_event_count", "draw_count"):
        if audit.get(key) != result[key]:
            raise ValueError("queue audit count differs: " + key)
    if audit.get("captures") != 2 or audit.get("repeat_identical") is not True:
        raise ValueError("queue audit does not prove two identical captures")
    if audit.get("save_access") is not False:
        raise ValueError("queue audit claims save access")
    return result


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live queue capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="ticks-queue-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, temp / "first")
        second = one_live(jar, temp / "second")
    if first != second:
        raise AssertionError("independent native queue captures differ")
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    result = parse_native(first)
    audit = {key: result[key] for key in ("case_count", "step_count", "pump_count",
                                          "event_count", "callback_count",
                                          "schedule_event_count", "draw_count",
                                          "input_sha256", "native_sha256", "repeatable")}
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
        raise AssertionError("live queue output differs from committed fixture")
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
