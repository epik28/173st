#!/usr/bin/env python3
"""Capture/audit bounded water+lava fluid block ticks from the pinned Beta 1.7.3 client."""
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
FIXTURES = ROOT / "tests/fixtures/fluids_tick"
ORACLE = ROOT / "tools/oracle/src/FluidsTickOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_HASHES = {
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "om": "189fe9f8e3a363be62eefbbdd60052b811fb1d25a011f42df265f9a436e49fb2",
    "nx": "0a2191eee933fa9ae5207d9f6d085f5f93e006ec35459b0fa073ef859104d213",
    "rp": "659aba3f004ae066c05560529480f3f03db59a3dc1412325847ac01d2f1bbec6",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "qy": "500a13a82592d4aa09a9b36de409138962f7a43e31f5bd6906976d4d01630c83",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
}
MAGIC = "#FLUIDS_TICK_NATIVE\t1\t"
SETUP = ("#setup\tfd copy-constructor over Unsafe seed; synthetic wt/bf with "
         "byte-array lm chunks only; explicitly preloaded chunk set; no save/provider reads")
METHODS = ("#methods\tom.a(fd,int,int,int,Random); nx.b(fd,int,int,int,int); "
           "nx.a(fd,int,int,int,Random); fd.c(int,int,int,int,int); "
           "fd.i(int,int,int,int); fd.a(boolean); "
           "fd.a(int,int,int,int,int)/fd.c(IIII) raw writes")
BOUNDS = ("#bounds\tstate snapshot x,z=center+-2 y=centerY+1..centerY-2 (100 cells); "
          "at most 25 chunks and 100 state cells per scene; synthetic chunks only")
SCENES = [
    "water-still-source", "water-flow-meta0", "water-flow-meta1", "water-flow-meta4",
    "water-flow-meta8", "water-decay-meta2", "water-decay-meta3", "water-decay-meta7",
    "water-decay-meta9", "water-decay-meta15", "water-downward-column", "water-basin",
    "water-ties-downhill", "water-two-source-supported", "water-control-one-source",
    "water-control-unsupported", "water-control-source-below", "water-two-tick-spread",
    "water-direct-flow", "water-direct-still-neighbor",
    "lava-still-source", "lava-flow-meta0", "lava-flow-meta1", "lava-flow-meta4",
    "lava-flow-meta8", "lava-decay-meta3", "lava-downward", "lava-slower-overworld",
    "lava-fast-nether", "lava-two-tick-spread", "lava-direct-still-neighbor", "lava-random-tick",
    "queue-direct-placement", "queue-adjacent-solid", "queue-support-removal",
    "queue-duplicate-requests", "queue-earlier-due", "queue-later-due", "queue-same-due",
    "queue-batch-order",
    "boundary-one-unloaded-neighbor", "boundary-flow-into-unloaded",
    "boundary-chunk-load-notification", "boundary-negative-coordinates", "boundary-y-limit",
]
GROUP_BY_SCENE = {
    **{name: "water" for name in SCENES if name.startswith("water-")},
    **{name: "lava" for name in SCENES if name.startswith("lava-")},
    **{name: "queue" for name in SCENES if name.startswith("queue-")},
    **{name: "boundary" for name in SCENES if name.startswith("boundary-")},
}
CASE_ATTRS = {"group", "id", "meta", "seed", "cx", "cy", "cz", "dim", "ticks", "trigger", "action"}
TRIGGERS = {"pump", "actions", "flow-tick", "still-neighbor", "random-tick"}
EVENT_FIELDS = {"edit": 8, "schedule": 6, "neighbor": 5, "light": 4,
                "lightupdate": 7, "write": 7, "load": 3}
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _int(value: str) -> int:
    if not DECIMAL.fullmatch(value):
        raise ValueError("non-decimal native value: " + value[:40])
    return int(value)


def _fields(line: str, prefix: str) -> dict[str, str]:
    if not line.startswith(prefix):
        raise ValueError("missing " + prefix.strip() + " header")
    result = {}
    for field in line.split("\t")[1:]:
        if "=" not in field:
            continue  # the magic-line version token
        name, value = field.split("=", 1)
        if name in result:
            raise ValueError("duplicate header field")
        result[name] = value
    return result


def _queue(value: str) -> list[tuple[int, int, int, int, int]]:
    if not value:
        return []
    out = []
    for entry in value.split(","):
        parts = tuple(_int(n) for n in entry.split(":"))
        if len(parts) != 5:
            raise ValueError("malformed native scheduled-tick entry")
        out.append(parts)
    return out


def _registry(line: str) -> dict[str, str]:
    if not line.startswith("#registry\t"):
        raise ValueError("registry header missing")
    result = {}
    for token in line.split("\t", 1)[1].split(";"):
        if "=" not in token:
            raise ValueError("malformed registry token")
        name, value = token.split("=", 1)
        if name in result:
            raise ValueError("duplicate registry token")
        result[name] = value
    expected = {"water_flow": "om@8", "water_still": "nx@9", "lava_flow": "om@10",
                "lava_still": "nx@11", "rp_e[8]": "5", "rp_e[9]": "5",
                "rp_e[10]": "30", "rp_e[11]": "30", "ln_g_water": "1", "ln_h_lava": "1"}
    for name in ("uu_n[8]", "uu_n[9]", "uu_n[10]", "uu_n[11]"):
        if name not in result or result[name] not in {"0", "1"}:
            raise ValueError("native random-tick flags changed")
    for name, value in expected.items():
        if result.get(name) != value:
            raise ValueError("native fluid registry changed: " + name)
    if set(result) != set(expected) | {"uu_n[8]", "uu_n[9]", "uu_n[10]", "uu_n[11]"}:
        raise ValueError("unexpected native registry tokens")
    return result


def _event(line: str, prefix: str = "") -> tuple[str, ...]:
    if not line.startswith(prefix):
        raise ValueError("expected " + (prefix or "event") + " row")
    parts = tuple(line[len(prefix):].split("\t"))
    kind = parts[0]
    if kind not in EVENT_FIELDS or len(parts) != EVENT_FIELDS[kind]:
        raise ValueError("unknown or malformed native fluid event")
    for value in parts[1:]:
        _int(value)
    if kind == "write" and parts[-1] not in {"0", "1"}:
        raise ValueError("malformed setup write acceptance")
    return parts


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = SCENES if expected_cases is None else expected_cases
    try:
        lines = raw.decode("ascii", errors="strict").splitlines()
    except UnicodeDecodeError as error:
        raise ValueError("native fluid capture is not ASCII") from error
    if len(lines) < 7 or not lines[0].startswith(MAGIC):
        raise ValueError("native fluid tick header missing")
    header = _fields(lines[0], MAGIC)
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or fluid/scheduler classes changed")
    registry = _registry(lines[4])
    if lines[1:4] != [SETUP, METHODS, BOUNDS]:
        raise ValueError("synthetic setup, method provenance or bounds changed")

    cursor = 5
    cases = []
    input_rows = []
    event_total = 0
    state_total = 0
    while cursor < len(lines):
        line = lines[cursor]
        if not line.startswith("case\t"):
            raise ValueError("expected case at line %d" % (cursor + 1))
        parts = line.split("\t")
        if len(parts) != 13:
            raise ValueError("malformed fluid scene header")
        name = parts[1]
        attrs = _fields("\t" + "\t".join(parts[2:]), "\t")
        if set(attrs) != CASE_ATTRS:
            raise ValueError("fluid scene metadata fields changed")
        if name not in expected or name in {case["name"] for case in cases}:
            raise ValueError("unknown or duplicate fluid scene")
        if attrs["group"] != GROUP_BY_SCENE.get(name):
            raise ValueError("fluid scene group does not match name")
        for key in ("id", "meta", "cx", "cy", "cz", "dim", "ticks"):
            _int(attrs[key])
        _int(attrs["seed"])
        if _int(attrs["id"]) not in {8, 9, 10, 11} or not 0 <= _int(attrs["meta"]) <= 15:
            raise ValueError("fluid id/metadata outside contract")
        if _int(attrs["dim"]) not in {-1, 0} or not 0 <= _int(attrs["ticks"]) <= 2:
            raise ValueError("dimension or tick count outside contract")
        if attrs["trigger"] not in TRIGGERS:
            raise ValueError("unknown fluid trigger")
        input_rows.append(line)
        cursor += 1

        inputs = []
        while cursor < len(lines) and lines[cursor].startswith("input\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 6:
                raise ValueError("malformed fluid scene input row")
            inputs.append(tuple(_int(value) for value in fields[1:]))
            input_rows.append(lines[cursor])
            cursor += 1
        if not inputs:
            raise ValueError("fluid scene inputs missing")
        if cursor >= len(lines) or not lines[cursor].startswith("loaded\t"):
            raise ValueError("loaded chunk list missing")
        loaded_raw = lines[cursor].split("\t", 1)[1]
        loaded = []
        if loaded_raw:
            for entry in loaded_raw.split(";"):
                coords = tuple(_int(value) for value in entry.split(","))
                if len(coords) != 2:
                    raise ValueError("malformed loaded chunk coordinate")
                loaded.append(coords)
        if not loaded or len(loaded) > 25:
            raise ValueError("loaded chunk set outside bounded matrix")
        input_rows.append(lines[cursor])
        cursor += 1

        if cursor >= len(lines) or not lines[cursor].startswith("setup_queue\t"):
            raise ValueError("setup queue missing")
        setup_queue = _queue(lines[cursor].split("\t", 1)[1])
        cursor += 1
        setup_events = []
        while cursor < len(lines) and lines[cursor].startswith("setup_"):
            setup_events.append(_event(lines[cursor], "setup_"))
            cursor += 1
        event_total += len(setup_events)

        action = None
        action_events = []
        direct = None
        if attrs["trigger"] == "actions":
            if cursor >= len(lines) or not lines[cursor].startswith("action\t"):
                raise ValueError("action row missing")
            action = tuple(lines[cursor].split("\t"))
            if not 5 <= len(action) <= 7:
                raise ValueError("malformed action row")
            cursor += 1
            while cursor < len(lines) and lines[cursor].startswith("action_"):
                action_events.append(_event(lines[cursor], "action_"))
                cursor += 1
            event_total += len(action_events)
        steps = []
        for index in range(_int(attrs["ticks"])):
            if cursor >= len(lines) or not lines[cursor].startswith("queue_before\t"):
                raise ValueError("queue-before snapshot missing")
            qparts = lines[cursor].split("\t")
            if len(qparts) != 3 or not qparts[2].startswith("world_time="):
                raise ValueError("malformed queue-before row")
            qbefore = _queue(qparts[1])
            world_time = _int(qparts[2].split("=", 1)[1])
            if qbefore and world_time <= min(row[4] for row in qbefore):
                raise ValueError("tick dispatched before its native due time")
            cursor += 1
            if attrs["trigger"] in {"flow-tick", "still-neighbor", "random-tick"}:
                if cursor >= len(lines) or not lines[cursor].startswith("direct\t"):
                    raise ValueError("direct native call row missing")
                fields = lines[cursor].split("\t")
                if len(fields) != 6 or fields[1] != attrs["trigger"]:
                    raise ValueError("direct native call row malformed")
                direct = tuple(fields[:2]) + tuple(_int(value) for value in fields[2:])
                cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("step\t"):
                raise ValueError("scheduler step result missing")
            fields = lines[cursor].split("\t")
            if len(fields) != 4 or fields[1] != str(index):
                raise ValueError("malformed scheduler step result")
            pending = _fields("\t" + "\t".join(fields[2:]), "\t")
            if set(pending) != {"pending", "queue_after"} or pending["pending"] not in {"0", "1"}:
                raise ValueError("malformed scheduler result fields")
            qafter = _queue(pending["queue_after"])
            cursor += 1
            if cursor >= len(lines) or not lines[cursor].startswith("state\t"):
                raise ValueError("bounded block state missing")
            state = {}
            for cell in lines[cursor].split("\t", 1)[1].rstrip(";").split(";"):
                position, sep, value = cell.partition("=")
                if not sep or position in state:
                    raise ValueError("malformed or duplicate state cell")
                coords = tuple(_int(v) for v in position.split(","))
                if len(coords) != 3:
                    raise ValueError("malformed state coordinate")
                block_id, meta = (_int(v) for v in value.split(":"))
                if not 0 <= block_id <= 255 or not 0 <= meta <= 15:
                    raise ValueError("native state cell outside byte/nibble range")
                state[position] = (block_id, meta)
            cx, cy, cz = (_int(attrs[k]) for k in ("cx", "cy", "cz"))
            expected_cells = {"%d,%d,%d" % (x, y, z)
                              for y in range(cy + 1, cy - 3, -1)
                              for z in range(cz - 2, cz + 3)
                              for x in range(cx - 2, cx + 3)}
            if set(state) != expected_cells or len(state) != 100:
                raise ValueError("bounded state must contain exactly the 100 scene cells")
            state_total += 1
            cursor += 1
            events = []
            while cursor < len(lines) and not lines[cursor].startswith(
                    ("#case_end\t", "queue_before\t", "rng_after\t")):
                events.append(_event(lines[cursor]))
                cursor += 1
            event_total += len(events)
            if cursor >= len(lines) or not lines[cursor].startswith("rng_after\t"):
                raise ValueError("random draw summary missing")
            rng_fields = lines[cursor].split("\t")
            if len(rng_fields) != 3:
                raise ValueError("malformed random draw summary")
            count = _int(rng_fields[1])
            draws = [] if not rng_fields[2] else [_int(v) for v in rng_fields[2].split(";")]
            if count != len(draws) or count > 128:
                raise ValueError("random draw count outside bound")
            cursor += 1
            steps.append({"queue_before": qbefore, "queue_after": qafter,
                          "world_time": world_time, "pending": pending["pending"] == "1",
                          "state": state, "events": events, "rng_draws": draws})
        if cursor >= len(lines) or lines[cursor] != "#case_end\t" + name:
            raise ValueError("case terminator missing or mismatched for " + name)
        cursor += 1
        cases.append({"name": name, "attrs": attrs, "inputs": inputs, "loaded": loaded,
                      "setup_queue": setup_queue, "setup_events": setup_events,
                      "action": action, "action_events": action_events, "direct": direct,
                      "steps": steps})

    if [case["name"] for case in cases] != expected:
        raise ValueError("native fluid scene matrix is incomplete or out of order")
    return {
        "cases": cases,
        "case_count": len(cases),
        "state_count": state_total,
        "events": event_total,
        "registry": registry,
        "input_sha256": digest(("\n".join(input_rows) + "\n").encode("ascii")),
        "native_sha256": digest(raw),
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
        ["javac", "-Xlint:none", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, timeout=60)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "FluidsTickOracle", str(jar)]
    result = subprocess.run(command, capture_output=True, timeout=120)
    if result.returncode or result.stderr:
        raise RuntimeError("native fluid oracle failed/noisy: " + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def fixture_check(raw_override: bytes | None = None) -> dict:
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("fluid tick audit does not bind frozen native bytes and client JAR")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("fluid tick audit does not bind the Java adapter source")
    if digest((FIXTURES / "input.tsv").read_bytes()) != result["input_sha256"]:
        raise ValueError("fluid tick input file differs from native scene matrix")
    if (audit.get("input_sha256") != result["input_sha256"]
            or audit.get("case_count") != result["case_count"]
            or audit.get("state_count") != result["state_count"]):
        raise ValueError("fluid tick input matrix or case/state count does not match audit")
    return result


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live fluid tick capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="fluids-tick-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, temp / "first")
        second = one_live(jar, temp / "second")
    if first != second:
        raise AssertionError("independent native fluid captures differ")
    result = parse_native(first)
    audit = {key: result[key] for key in ("case_count", "state_count", "input_sha256",
                                          "native_sha256", "events", "repeatable")}
    audit.update({"jar_sha256": JAR_SHA, "oracle_source_sha256": digest(ORACLE.read_bytes()),
                  "captures": 2, "repeat_identical": True, "save_access": False,
                  "groups": {group: sum(1 for name in SCENES if GROUP_BY_SCENE[name] == group)
                             for group in ("water", "lava", "queue", "boundary")}})
    if write:
        FIXTURES.mkdir(parents=True, exist_ok=True)
        input_rows = [line for line in first.decode("ascii").splitlines()
                      if line.startswith(("case\t", "input\t", "loaded\t"))]
        (FIXTURES / "input.tsv").write_text("\n".join(input_rows) + "\n", encoding="ascii")
        (FIXTURES / "native.tsv").write_bytes(first)
        (FIXTURES / "audit.json").write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n",
                                             encoding="utf-8")
    elif first != (FIXTURES / "native.tsv").read_bytes():
        raise AssertionError("live fluid output differs from committed fixture")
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
