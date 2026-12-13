#!/usr/bin/env python3
"""Capture/audit bounded random block ticks (fd.n) from the pinned Beta 1.7.3 client."""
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
FIXTURES = ROOT / "tests/fixtures/ticks_random"
ORACLE = ROOT / "tools/oracle/src/TicksRandomOracle.java"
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
    "wp": "194fac825e575ea47cbec520419a188f40e633549c6451751a254d99dbf532bf",
    "he": "61ee6a39ac8534f7a62388aa74c64ec495ce762dbde0177d2513a452b8ad39a4",
    "ni": "846d1a8472b5fe51439272cab4875a344086b4d7cf68981db9e23c3a15f027dc",
    "vl": "a6f48adfba6482c56f8e85d428c676b676d959722a9197d8cad68297bda9e539",
    "or": "cc3e2a3c8f38ef3204f09aeccc985ee1438910426fd061dc6ea397fe87678296",
    "ri": "6ecb444cbeb380afeea0f562272ff39d2aad434e97f4a4ca6e53b21a1d7bbf0b",
    "tl": "1838ab3568ff6100c5d3f0a8d8e270cfab5fb4296ca4ba394d700f13321cdc27",
    "yq": "f50b918dc91679185ed42e84ef5e16262ec9f69ab3c84fb9cd083db3ceda79c6",
    "bk": "e02f35d24f4cdd895f0969d016d35038d32fbef5fe610003f8b8aec1fa38dc82",
}
CASES = [
    "air-only", "all-tickable", "mixed-gate", "shared-rng", "callback-mutates-later",
    "negative-chunk", "lcg-extremes-min", "lcg-extremes-max", "lcg-extremes-zero",
    "lcg-extremes-neg1", "cave-sound-trigger", "cave-sound-miss",
    "weather-no-trigger", "rain-branch", "lightning-branch",
]
MAGIC = "#TICKS_RANDOM_NATIVE\t1\t"
SETUP = ("#setup\tUnsafe fd with synthetic cl; byte-array lm chunks; P replaced by "
         "one-element AbstractSet; r is a recording java.util.Random; no save/provider reads")
METHODS = ("#methods\tfd.n(); lm.a(III)/b(III)/a(eb,III); "
           "fd.e(II)/m(III)/a(eb,III)/a(DDDD)/t(III)/C()/B()/a(sn)/f(IIII); uu.a(fd,III,Random)")
OBSERVATION = ("#observation\tevery selection is routed through a recorder that reproduces "
               "the original uu.n/uu.m RNG consumption; the registry is restored after each case")
CASE_FIELDS = {"chunk", "g0", "seed", "q", "time", "players", "height", "rain", "thunder",
               "lightning", "biome_snow", "cave_light"}
SETUP_PREFIXES = ("case\t", "pattern\t", "layer\t", "block\t")
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
HEX32 = re.compile(r"[0-9a-f]{8}\Z")
HEX64 = re.compile(r"[0-9a-f]{64}\Z")
SELECTIONS_PER_CASE = 80
QUERY_SHAPES = {
    "height": 4, "biome": 4, "lightning": 5, "cave-saved": 5,
    "cave-light": 5, "player": 5, "sound": 4,
}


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


def _players(value: str) -> list[tuple[int, int, int]]:
    if not value:
        return []
    rows = []
    for piece in value.split(";"):
        coords = tuple(_i32(part) for part in piece.split(","))
        if len(coords) != 3:
            raise ValueError("malformed player coordinate")
        rows.append(coords)
    return rows


def _state(line: str) -> dict[str, str]:
    fields = _fields("\t" + line, "\t")
    if set(fields) != {"g", "q", "draws", "chunk_sha256"}:
        raise ValueError("state fields changed")
    _i32(fields["g"])
    _i32(fields["q"])
    if _int(fields["draws"]) < 0:
        raise ValueError("negative draw count")
    if not HEX64.fullmatch(fields["chunk_sha256"]):
        raise ValueError("malformed final chunk hash")
    return fields


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = CASES if expected_cases is None else expected_cases
    try:
        lines = raw.decode("ascii", errors="strict").splitlines()
    except UnicodeDecodeError as error:
        raise ValueError("native random capture is not ASCII") from error
    if len(lines) < 5 or not lines[0].startswith(MAGIC):
        raise ValueError("native random header missing")
    header = _fields(lines[0], MAGIC)
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or random-tick classes changed")
    if lines[1:4] != [SETUP, METHODS, OBSERVATION]:
        raise ValueError("synthetic setup, method provenance or observation changed")

    cursor = 4
    cases, input_rows = [], []
    draw_total = callback_total = edit_total = query_total = spawn_total = 0
    while cursor < len(lines):
        line = lines[cursor]
        if not line.startswith("case\t"):
            raise ValueError("expected case at line %d" % (cursor + 1))
        parts = line.split("\t")
        if len(parts) < 2 or not NAME.fullmatch(parts[1]):
            raise ValueError("malformed random case header")
        name = parts[1]
        if name in {case["name"] for case in cases}:
            raise ValueError("duplicate random case")
        attrs = _fields("\t" + "\t".join(parts[2:]), "\t")
        if set(attrs) != CASE_FIELDS:
            raise ValueError("random case metadata fields changed")
        cxz = tuple(_i32(value) for value in attrs["chunk"].split(","))
        if len(cxz) != 2:
            raise ValueError("malformed active chunk")
        _i32(attrs["g0"])
        _i64(attrs["seed"])
        _i32(attrs["q"])
        _i64(attrs["time"])
        _i32(attrs["height"])
        _int(attrs["cave_light"])
        for flag in ("rain", "thunder", "lightning", "biome_snow"):
            if attrs[flag] not in {"0", "1"}:
                raise ValueError("malformed boolean case metadata")
        players = _players(attrs["players"])
        input_rows.append(line)
        cursor += 1

        if cursor >= len(lines) or not lines[cursor].startswith("pattern\t"):
            raise ValueError("pattern row missing for " + name)
        pattern = tuple(_int(piece) for piece in lines[cursor].split("\t", 1)[1].split(","))
        if not pattern or any(not 0 <= block <= 255 for block in pattern):
            raise ValueError("malformed pattern")
        input_rows.append(lines[cursor])
        cursor += 1

        layers = []
        while cursor < len(lines) and lines[cursor].startswith("layer\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 3:
                raise ValueError("malformed layer")
            y, block = _i32(fields[1]), _int(fields[2])
            if not 0 <= y <= 127 or not 0 <= block <= 255:
                raise ValueError("layer outside contract")
            layers.append((y, block))
            input_rows.append(lines[cursor])
            cursor += 1
        blocks = []
        while cursor < len(lines) and lines[cursor].startswith("block\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 5:
                raise ValueError("malformed block")
            x, y, z, block = _i32(fields[1]), _i32(fields[2]), _i32(fields[3]), _int(fields[4])
            if x >> 4 != cxz[0] or z >> 4 != cxz[1] or not 0 <= y <= 127 or not 0 <= block <= 255:
                raise ValueError("block outside active chunk")
            blocks.append((x, y, z, block))
            input_rows.append(lines[cursor])
            cursor += 1
        if cursor >= len(lines) or not lines[cursor].startswith("chunk_sha256\t"):
            raise ValueError("initial chunk hash missing for " + name)
        if not HEX64.fullmatch(lines[cursor].split("\t", 1)[1]):
            raise ValueError("malformed initial chunk hash")
        cursor += 1

        selections = []
        while cursor < len(lines) and lines[cursor].startswith("selection\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 10:
                raise ValueError("malformed selection row")
            index = _int(fields[1])
            if index != len(selections):
                raise ValueError("selection index is not sequential")
            gb, ga = _i32(fields[2]), _i32(fields[3])
            x, y, z = _i32(fields[4]), _i32(fields[5]), _i32(fields[6])
            block = _int(fields[7])
            tickable, callback = _int(fields[8]), _int(fields[9])
            if not 0 <= block <= 255 or tickable not in {0, 1} or callback not in {0, 1}:
                raise ValueError("selection field outside contract")
            if callback > tickable:
                raise ValueError("callback without tickable")
            if x >> 4 != cxz[0] or z >> 4 != cxz[1] or not 0 <= y <= 127:
                raise ValueError("selection outside active chunk")
            if selections and gb != selections[-1][1]:
                raise ValueError("selection g chain is broken")
            selections.append((gb, ga, x, y, z, block, tickable, callback))
            cursor += 1
        if len(selections) != SELECTIONS_PER_CASE:
            raise ValueError("case %s has %d selections, expected 80" % (name, len(selections)))

        draws = []
        while cursor < len(lines) and lines[cursor].startswith("draw\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 5:
                raise ValueError("malformed draw row")
            scope, kind, arg, value = fields[1], fields[2], fields[3], fields[4]
            if scope not in {"cave", "lightning", "rain", "other"} and not re.fullmatch(r"callback:[0-9]+", scope):
                raise ValueError("unknown draw scope")
            if kind == "nextInt":
                bound, number = _int(arg), _int(value)
                if bound <= 0 or not 0 <= number < bound:
                    raise ValueError("nextInt draw outside bound")
            elif kind == "nextFloat":
                if arg != "-" or not HEX32.fullmatch(value):
                    raise ValueError("malformed nextFloat draw")
            else:
                raise ValueError("unknown draw kind")
            draws.append((scope, kind, arg, value))
            cursor += 1
        draw_total += len(draws)

        callbacks = []
        while cursor < len(lines) and lines[cursor].startswith("callback\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 8:
                raise ValueError("malformed callback row")
            index, block = _int(fields[1]), _int(fields[2])
            x, y, z = _i32(fields[3]), _i32(fields[4]), _i32(fields[5])
            before, after = _int(fields[6]), _int(fields[7])
            if not 0 <= index < SELECTIONS_PER_CASE or before > after:
                raise ValueError("callback row outside contract")
            selection = selections[index]
            if selection[7] != 1 or (block, x, y, z) != selection[5:6] + selection[2:5]:
                raise ValueError("callback row does not match its selection")
            if after - before != sum(1 for draw in draws if draw[0] == "callback:%d" % index):
                raise ValueError("callback draw span does not match draw rows")
            callbacks.append(index)
            cursor += 1
        if callbacks != [i for i, selection in enumerate(selections) if selection[7] == 1]:
            raise ValueError("callback set does not match tickable selections")
        callback_total += len(callbacks)

        edits = []
        while cursor < len(lines) and lines[cursor].startswith("edit\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 6:
                raise ValueError("malformed edit row")
            _i32(fields[1]), _i32(fields[2]), _i32(fields[3])
            before, after = _int(fields[4]), _int(fields[5])
            if not 0 <= before <= 255 or not 0 <= after <= 255:
                raise ValueError("edit id outside byte range")
            edits.append(tuple(fields[1:]))
            cursor += 1
        edit_total += len(edits)

        queries = []
        while cursor < len(lines) and lines[cursor].startswith("query\t"):
            fields = lines[cursor].split("\t")
            kind = fields[1]
            if kind not in QUERY_SHAPES or len(fields) != QUERY_SHAPES[kind] + 2:
                raise ValueError("malformed query row")
            for value in fields[2:]:
                if value.startswith("g="):
                    _i32(value.split("=", 1)[1])
                elif value in {"none", "hit"} or re.fullmatch(r"[0-9a-f]{8}", value) or value == "ambient.cave.cave":
                    pass
                else:
                    _int(value)
            if not fields[-1].startswith("g="):
                raise ValueError("query row misses the LCG value")
            queries.append(tuple(fields[1:]))
            cursor += 1
        query_total += len(queries)

        spawns = 0
        while cursor < len(lines) and lines[cursor].startswith("spawn\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 5 or fields[1] != "lightning":
                raise ValueError("malformed spawn row")
            _i32(fields[2]), _i32(fields[3]), _i32(fields[4])
            spawns += 1
            cursor += 1
        spawn_total += spawns

        if cursor >= len(lines) or not lines[cursor].startswith("state\t"):
            raise ValueError("final state missing for " + name)
        state = _state(lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else "")
        cursor += 1
        if state["g"] != str(selections[-1][1]):
            raise ValueError("final g does not match the last selection")
        if _int(state["draws"]) != len(draws):
            raise ValueError("final draw count does not match draw rows")
        cases.append({"name": name, "attrs": attrs, "chunk": cxz, "players": players,
                      "pattern": pattern, "layers": layers, "blocks": blocks,
                      "selections": selections, "draws": draws, "callbacks": callbacks,
                      "edits": edits, "queries": queries, "spawns": spawns, "state": state})

    if [case["name"] for case in cases] != expected:
        raise ValueError("native random matrix is incomplete or out of order")
    return {
        "cases": cases,
        "case_count": len(cases),
        "selection_count": sum(len(case["selections"]) for case in cases),
        "draw_count": draw_total,
        "callback_count": callback_total,
        "edit_count": edit_total,
        "query_count": query_total,
        "spawn_count": spawn_total,
        "input_rows": input_rows,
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
        ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
         "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, timeout=120)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "TicksRandomOracle", str(jar)]
    result = subprocess.run(command, capture_output=True, timeout=180)
    if result.returncode or result.stderr:
        raise RuntimeError("native random oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout)
    return result.stdout


def fixture_check(raw_override: bytes | None = None,
                  input_override: bytes | None = None) -> dict:
    raw = (FIXTURES / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw)
    audit = json.loads((FIXTURES / "audit.json").read_text(encoding="utf-8"))
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("random audit does not bind frozen native bytes and client JAR")
    if audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("random audit class hashes differ from pins")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("random audit does not bind the Java adapter source")
    input_bytes = (FIXTURES / "input.tsv").read_bytes() if input_override is None else input_override
    if input_bytes != ("\n".join(result["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("random input file differs from the native setup matrix")
    if audit.get("input_sha256") != result["input_sha256"]:
        raise ValueError("random input hash does not match the native setup matrix")
    for key in ("case_count", "selection_count", "draw_count", "callback_count",
                "edit_count", "query_count", "spawn_count"):
        if audit.get(key) != result[key]:
            raise ValueError("random audit count differs: " + key)
    if audit.get("captures") != 2 or audit.get("repeat_identical") is not True:
        raise ValueError("random audit does not prove two identical captures")
    if audit.get("save_access") is not False:
        raise ValueError("random audit claims save access")
    return result


def verify_live(write: bool = False) -> dict:
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live random capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="ticks-random-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, temp / "first")
        second = one_live(jar, temp / "second")
    if first != second:
        raise AssertionError("independent native random captures differ")
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    result = parse_native(first)
    audit = {key: result[key] for key in ("case_count", "selection_count", "draw_count",
                                          "callback_count", "edit_count", "query_count",
                                          "spawn_count", "input_sha256", "native_sha256",
                                          "repeatable")}
    audit.update({"schema_version": 1, "jar_sha256": JAR_SHA,
                  "class_sha256": CLASS_HASHES,
                  "oracle_source_sha256": digest(ORACLE.read_bytes()),
                  "captures": 2, "repeat_identical": True, "save_access": False})
    if write:
        FIXTURES.mkdir(parents=True, exist_ok=True)
        (FIXTURES / "input.tsv").write_text("\n".join(result["input_rows"]) + "\n", encoding="ascii")
        (FIXTURES / "native.tsv").write_bytes(first)
        (FIXTURES / "audit.json").write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n",
                                             encoding="utf-8")
    elif first != (FIXTURES / "native.tsv").read_bytes():
        raise AssertionError("live random output differs from committed fixture")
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
