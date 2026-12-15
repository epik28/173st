#!/usr/bin/env python3
"""SAVE-002 native full loaded-world corpus: read-only source manifest,
disposable copies, the native quit-path capture and canonical projections.

The user's Prism world is only stat/read/hash/copied. Native save classes see
marked copies below artifacts/ exclusively.

Protocol (all details are pinned in tests/fixtures/save-full/audit.json and
provenance.md):

  full.tsv        strict ASCII/TSV corpus, contiguous case blocks, exactly ten
                  mandatory cases in a fixed order
  native.tsv      one canonical row per case
  audit.json      deterministic pins: JAR/class hashes, source manifest,
                  corpus/native hashes, per-case native observations
  provenance.md   human-readable origin and comparison policy
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import zlib

try:
    from tools.oracle import save_corpus
except ImportError:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "oracle"))
    import save_corpus

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/save-full"
LIVE = FIXTURE / "full.tsv"
NATIVE = FIXTURE / "native.tsv"
AUDIT = FIXTURE / "audit.json"
PROVENANCE = FIXTURE / "provenance.md"
TILE = Path("tests/fixtures/save-full/tile-entity")
ORACLE = Path("tools/oracle/src/SaveFullOracle.java")
VERIFY = Path("tools/oracle/src/SaveFullVerify.java")
CORPUS = Path("tools/oracle/save_full_corpus.py")

JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_NAMES = ["mx", "fm", "ld", "to", "qj", "hz", "rj", "as", "ij", "nu", "ei", "sn", "ls",
               "gs", "lm", "fd", "xa", "uu", "kx", "cl", "bf", "ow", "ix", "iz", "hc", "yb",
               "sp", "xp", "rh", "vi", "gm", "jc", "wi", "dl", "js", "p", "sz", "eb", "in"]
INPUT_FILES = ["level.dat", "region/r.-1.-1.mcr", "region/r.-1.0.mcr",
               "region/r.0.-1.mcr", "region/r.0.0.mcr"]
SPAWN_X, SPAWN_Z = -1, -1
SCENE_MIN, SCENE_MAX = -3, 1
SCENE = [(cx, cz) for cz in range(SCENE_MIN, SCENE_MAX + 1) for cx in range(SCENE_MIN, SCENE_MAX + 1)]
MANDATORY = ["all25", "cross-region", "entity", "player", "both", "no-edit",
             "metadata", "new-region", "tile-entity", "second-save"]
MARKER = "SAVE-002 copied inputs\n"
CASE_MARKER = "SAVE-002 case copy\n"
VERIFY_MARKER = "SAVE-002 verify copy\n"
ROW_FIELDS = ["case_id", "row_point", "point_last_played", "point_size_on_disk",
              "first_alloc_delta", "second_alloc_delta", "point_level_old_status",
              "new_region_status", "reload_native", "retained_dir"]
CANON_FIELDS = ["case_id", "level_known_sha256", "player_nbt_sha256", "chunks_sha256",
                "regions_sha256", "last_played_status", "size_on_disk_status",
                "level_dat_old_status", "new_region_status", "reload_native", "reload_rust"]
REGION_NAMES = [f"r.{rx}.{rz}.mcr" for rx in (-1, 0) for rz in (-1, 0)]


class SaveError(Exception):
    pass


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    return sha256(Path(path).read_bytes())


def artifacts_root(root=ROOT):
    return save_corpus.artifacts_root(root)


def configuration(root=ROOT):
    return save_corpus.configuration(root)


def source_manifest(root=ROOT):
    return save_corpus.source_manifest(root)


def input_copy_hashes(directory):
    return {name: sha256_file(Path(directory) / name) for name in INPUT_FILES}


# --------------------------------------------------------------------------
# NBT encoding (only used for pinned fixtures; decodes come from save_corpus.Nbt)

def encode_payload(kind, value):
    if kind in (1, 2, 3, 4):
        return int(value).to_bytes({1: 1, 2: 2, 3: 4, 4: 8}[kind], "big", signed=True)
    if kind in (5, 6):
        return bytes(value)
    if kind == 7:
        return len(value).to_bytes(4, "big") + bytes(value)
    if kind == 8:
        return len(value).to_bytes(2, "big") + value
    if kind == 9:
        element, items = value
        return bytes([element]) + len(items).to_bytes(4, "big") + b"".join(
            encode_payload(element, item) for item in items)
    if kind == 10:
        return b"".join(encode_tag(child, name) for name, child in value.items()) + b"\x00"
    if kind == 11:
        return len(value).to_bytes(4, "big") + b"".join(
            int(item).to_bytes(4, "big", signed=True) for item in value)
    raise SaveError(f"cannot encode NBT tag {kind}")


def encode_tag(tag, name=b""):
    kind, value = tag
    return bytes([kind]) + len(name).to_bytes(2, "big") + name + encode_payload(kind, value)


def read_level_dat_exact(path):
    """Parse level.dat and prove the parser/encoder round-trips byte-exactly."""
    raw = gzip.decompress(Path(path).read_bytes())
    kind, name, value = save_corpus.nbt_root(raw)
    if kind != 10 or name != b"" or b"Data" not in value or value[b"Data"][0] != 10:
        raise SaveError("level.dat must be one named/unnamed Data compound")
    if encode_tag((kind, value)) != raw:
        raise SaveError("level.dat NBT round-trip is not byte-exact")
    return raw, value[b"Data"][1]


# --------------------------------------------------------------------------
# Corpus

INT_RE = __import__("re").compile(r"-?(0|[1-9][0-9]*)")
HEX64_RE = __import__("re").compile(r"[0-9a-f]{16}")
HEX32_RE = __import__("re").compile(r"[0-9a-f]{8}")
ID_RE = __import__("re").compile(r"[A-Za-z0-9_-]+")


def _int(text, line):
    if not INT_RE.fullmatch(text):
        raise SaveError(f"corpus line {line}: non-canonical integer")
    try:
        return int(text)
    except ValueError:
        raise SaveError(f"corpus line {line}: integer overflow")


def _hex_double(text, line):
    if not HEX64_RE.fullmatch(text):
        raise SaveError(f"corpus line {line}: invalid f64 bits")
    return text


def _hex_float(text, line):
    if not HEX32_RE.fullmatch(text):
        raise SaveError(f"corpus line {line}: invalid f32 bits")
    return text


def parse_corpus(data):
    """Strict SAVE-002 corpus parser; mirrors SaveFullOracle.parseCorpus."""
    if isinstance(data, str):
        data = data.encode("utf-8")
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        raise SaveError("corpus is not UTF-8")
    cases, order, closed, current = {}, [], set(), None
    for number, line in enumerate(text.split("\n"), 1):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) < 2 or not ID_RE.fullmatch(fields[0]):
            raise SaveError(f"corpus line {number}: invalid case id")
        case_id = fields[0]
        if case_id != current:
            if current is not None:
                closed.add(current)
            if case_id in closed:
                raise SaveError(f"corpus line {number}: case rows are not contiguous")
            current = case_id
        case = cases.setdefault(case_id, {"id": case_id, "edits": [], "player": None,
                                          "clock": None, "weather": None, "drop_region": None,
                                          "inject": None})
        if case_id not in order:
            order.append(case_id)
        kind = fields[1]
        if kind == "edit":
            if len(fields) not in (9, 11):
                raise SaveError(f"corpus line {number}: invalid edit row")
            values = [_int(text_value, number) for text_value in fields[2:]]
            edit = dict(zip(("cx", "cz", "x", "y", "z", "old_id", "new_id", "old_meta", "new_meta"),
                            values + ([0, 0] if len(values) == 7 else [])))
            if not (SCENE_MIN <= edit["cx"] <= SCENE_MAX and SCENE_MIN <= edit["cz"] <= SCENE_MAX
                    and 0 <= edit["x"] <= 15 and 0 <= edit["y"] <= 127 and 0 <= edit["z"] <= 15
                    and 0 <= edit["old_id"] <= 255 and 0 <= edit["new_id"] <= 255
                    and 0 <= edit["old_meta"] <= 15 and 0 <= edit["new_meta"] <= 15):
                raise SaveError(f"corpus line {number}: edit outside the 5x5 scene contract")
            case["edits"].append(edit)
        elif kind == "player":
            if case["player"] is not None:
                raise SaveError(f"corpus line {number}: duplicate player row")
            try:
                spec = {"pos": [_hex_double(fields[2 + i], number) for i in range(3)],
                        "yaw": _hex_float(fields[5], number), "pitch": _hex_float(fields[6], number),
                        "motion": [_hex_double(fields[7 + i], number) for i in range(3)],
                        "fall": _hex_float(fields[10], number),
                        "fire": _int(fields[11], number), "air": _int(fields[12], number),
                        "on_ground": _int(fields[13], number), "health": _int(fields[14], number),
                        "hurt": _int(fields[15], number), "death": _int(fields[16], number),
                        "attack": _int(fields[17], number), "dimension": _int(fields[18], number),
                        "sleeping": _int(fields[19], number), "sleep_timer": _int(fields[20], number)}
            except IndexError:
                raise SaveError(f"corpus line {number}: truncated player row")
            index = 21
            if fields[index] == "-":
                spec["spawn"] = None
                index += 1
            else:
                try:
                    spec["spawn"] = [_int(fields[index + i], number) for i in range(3)]
                except IndexError:
                    raise SaveError(f"corpus line {number}: truncated player spawn")
                index += 3
            if index != len(fields) - 1:
                raise SaveError(f"corpus line {number}: invalid player row width")
            if (spec["on_ground"] not in (0, 1) or spec["sleeping"] not in (0, 1)
                    or spec["dimension"] != 0 or not 0 <= spec["health"] <= 32767
                    or abs(spec["fire"]) > 32767 or abs(spec["air"]) > 32767
                    or abs(spec["hurt"]) > 32767 or abs(spec["death"]) > 32767
                    or abs(spec["attack"]) > 32767 or abs(spec["sleep_timer"]) > 32767):
                raise SaveError(f"corpus line {number}: player scalar outside contract")
            inventory = []
            for token in ([] if not fields[index] else fields[index].split(";")):
                parts = token.split(":")
                if len(parts) != 4:
                    raise SaveError(f"corpus line {number}: invalid inventory token")
                slot, item_id, count, damage = (_int(part, number) for part in parts)
                if not (0 <= slot <= 35 or 100 <= slot <= 103) or not 0 <= item_id <= 65535 \
                        or not 1 <= count <= 127 or not 0 <= damage <= 255:
                    raise SaveError(f"corpus line {number}: inventory outside contract")
                if any(entry[0] == slot for entry in inventory):
                    raise SaveError(f"corpus line {number}: duplicate inventory slot")
                inventory.append([slot, item_id, count, damage])
            spec["inventory"] = inventory
            case["player"] = spec
        elif kind == "clock":
            if len(fields) != 3 or case["clock"] is not None:
                raise SaveError(f"corpus line {number}: invalid/duplicate clock row")
            if not INT_RE.fullmatch(fields[2]):
                raise SaveError(f"corpus line {number}: non-canonical integer")
            case["clock"] = int(fields[2])
        elif kind == "weather":
            if len(fields) != 6 or case["weather"] is not None:
                raise SaveError(f"corpus line {number}: invalid/duplicate weather row")
            weather = [_int(value, number) for value in fields[2:]]
            if weather[1] not in (0, 1) or weather[3] not in (0, 1):
                raise SaveError(f"corpus line {number}: weather flag outside contract")
            case["weather"] = weather
        elif kind == "setup":
            if len(fields) == 5 and fields[2] == "drop-region":
                if case["drop_region"] is not None:
                    raise SaveError(f"corpus line {number}: duplicate drop-region")
                case["drop_region"] = [_int(fields[3], number), _int(fields[4], number)]
            elif len(fields) == 6 and fields[2] == "inject-tile-entity":
                if case["inject"] is not None:
                    raise SaveError(f"corpus line {number}: duplicate inject-tile-entity")
                if not ID_RE.fullmatch(fields[5]):
                    raise SaveError(f"corpus line {number}: invalid fixture id")
                cx, cz = _int(fields[3], number), _int(fields[4], number)
                if not (SCENE_MIN <= cx <= SCENE_MAX and SCENE_MIN <= cz <= SCENE_MAX):
                    raise SaveError(f"corpus line {number}: injected chunk outside the scene")
                case["inject"] = {"fixture": fields[5], "cx": cx, "cz": cz}
            else:
                raise SaveError(f"corpus line {number}: invalid setup row")
        elif kind == "case":
            if len(fields) != 2:
                raise SaveError(f"corpus line {number}: invalid case row")
        else:
            raise SaveError(f"corpus line {number}: unknown kind {kind}")
    validate_cases(cases)
    return [cases[case_id] for case_id in order]


def _require(condition, message):
    if not condition:
        raise SaveError(f"corpus contract: {message}")


def validate_cases(cases):
    if list(cases) != MANDATORY:
        raise SaveError(f"corpus case order must be {','.join(MANDATORY)}")
    for case in cases.values():
        case_id = case["id"]
        if case_id == "all25":
            _require(len(case["edits"]) == 25, "all25 must edit all 25 chunks")
            _require({(e["cx"], e["cz"]) for e in case["edits"]} == set(SCENE),
                     "all25 must edit each chunk exactly once")
        elif case_id == "cross-region":
            _require(len(case["edits"]) == 4, "cross-region must edit four chunks")
            _require({(e["cx"], e["cz"]) for e in case["edits"]} == {(-1, -1), (0, -1), (-1, 0), (0, 0)},
                     "cross-region chunks")
        elif case_id == "entity":
            _require(len(case["edits"]) == 1 and (case["edits"][0]["cx"], case["edits"][0]["cz"]) == (0, -3),
                     "entity must edit chunk (0,-3)")
            _require(case["player"] is None, "entity case has no player row")
        elif case_id == "player":
            _require(not case["edits"] and case["player"] is not None, "player case")
            _require(case["clock"] is None and case["weather"] is None and case["drop_region"] is None
                     and case["inject"] is None, "player case has no setup rows")
        elif case_id == "both":
            _require(len(case["edits"]) >= 2 and case["player"] is not None and case["clock"] is not None
                     and case["weather"] is not None, "both case")
        elif case_id == "no-edit":
            _require(not case["edits"] and case["player"] is None and case["clock"] is None
                     and case["weather"] is None and case["drop_region"] is None and case["inject"] is None,
                     "no-edit case")
        elif case_id == "metadata":
            _require(len(case["edits"]) == 1, "metadata case")
            edit = case["edits"][0]
            _require(edit["old_id"] == edit["new_id"] and edit["old_meta"] != edit["new_meta"],
                     "metadata edit must be metadata-only")
        elif case_id == "new-region":
            _require(case["drop_region"] == [0, 0], "new-region must drop region 0,0")
            _require(any(e["cx"] >> 5 == 0 and e["cz"] >> 5 == 0 for e in case["edits"]),
                     "new-region must edit a chunk of region 0,0")
        elif case_id == "tile-entity":
            _require(case["inject"] is not None and case["inject"]["cx"] == 1 and case["inject"]["cz"] == 1,
                     "tile-entity injection")
            _require(any(e["cx"] == 1 and e["cz"] == 1 for e in case["edits"]),
                     "tile-entity must edit the injected chunk")
        elif case_id == "second-save":
            _require(len(case["edits"]) == 2, "second-save needs two edits")
            a, b = case["edits"]
            _require((a["cx"], a["cz"]) == (b["cx"], b["cz"]) and (a["x"], a["y"], a["z"]) != (b["x"], b["y"], b["z"]),
                     "second-save edits must differ")


# --------------------------------------------------------------------------
# Tile-entity fixture and injection

def load_tile_fixture(root, fixture_id):
    path = Path(root) / TILE / f"{fixture_id}.json"
    if not path.is_file():
        raise SaveError(f"tile-entity fixture is missing: {path}")
    try:
        data = json.loads(path.read_text())
        block, tile = data["block"], data["tile"]
        if set(data) != {"chunk_x", "chunk_z", "block", "tile"}:
            raise SaveError("tile-entity fixture has unexpected keys")
        if set(block) != {"x", "y", "z", "old_id", "id", "meta"} or set(tile) != {"id", "x", "y", "z", "Items"}:
            raise SaveError("tile-entity fixture block/tile keys")
        if not (0 <= block["x"] <= 15 and 0 <= block["y"] <= 127 and 0 <= block["z"] <= 15):
            raise SaveError("tile-entity fixture block outside a chunk")
        if tile["x"] != data["chunk_x"] * 16 + block["x"] or tile["z"] != data["chunk_z"] * 16 + block["z"] \
                or tile["y"] != block["y"]:
            raise SaveError("tile-entity fixture world coordinates are inconsistent")
        if tile["id"] != "Chest" or block["id"] != 54 or tile["Items"] != []:
            raise SaveError("tile-entity fixture must be an empty Chest")
    except (KeyError, TypeError, json.JSONDecodeError) as error:
        raise SaveError(f"tile-entity fixture is invalid: {error}")
    return data, path


def inject_tile_entity(world, fixture):
    """Apply the pinned mutation to one disposable region copy (append-only sectors)."""
    chunk_x, chunk_z = fixture["chunk_x"], fixture["chunk_z"]
    region = Path(world) / f"region/r.{chunk_x >> 5}.{chunk_z >> 5}.mcr"
    records = save_corpus.region_records(region)
    slot = (chunk_x & 31) + 32 * (chunk_z & 31)
    if slot not in records:
        raise SaveError("tile-entity target chunk is absent")
    data = bytearray(region.read_bytes())
    location = int.from_bytes(data[slot * 4:slot * 4 + 4], "big")
    offset, count = location >> 8, location & 255
    raw = records[slot]["raw"]
    kind, name, fields = save_corpus.nbt_root(raw)
    if kind != 10 or b"Level" not in fields or fields[b"Level"][0] != 10:
        raise SaveError("tile-entity target record has no Level compound")
    level = dict(fields[b"Level"][1])
    blocks = bytearray(level[b"Blocks"][1])
    block = fixture["block"]
    index = block["y"] + block["z"] * 128 + block["x"] * 2048
    if blocks[index] != block["old_id"]:
        raise SaveError("tile-entity fixture old block id does not match the source")
    blocks[index] = block["id"]
    level[b"Blocks"] = (7, bytes(blocks))
    tile = fixture["tile"]
    compound = {b"id": (8, tile["id"].encode("ascii")),
                b"x": (3, tile["x"]), b"y": (3, tile["y"]), b"z": (3, tile["z"]),
                b"Items": (9, (1, []))}  # empty sp() list: native element type is 1
    entities = level.get(b"TileEntities")
    items = [] if entities is None else list(entities[1][1])
    items.append(compound)
    level[b"TileEntities"] = (9, (10, items))
    fields = dict(fields)
    fields[b"Level"] = (10, level)
    encoded = encode_tag((10, fields))
    payload = zlib.compress(encoded, 6)
    record = (len(payload) + 1).to_bytes(4, "big") + b"\x02" + payload
    sectors = (len(record) + 4095) // 4096
    start = len(data) // 4096
    data[slot * 4:slot * 4 + 4] = ((start << 8) | sectors).to_bytes(4, "big")
    data += record + b"\x00" * (sectors * 4096 - len(record))
    region.write_bytes(bytes(data))
    after = save_corpus.region_records(region)[slot]
    return {"slot": slot, "old_record_sha256": records[slot]["raw_sha256"],
            "new_record_sha256": after["raw_sha256"],
            "old_offset": offset, "old_sectors": count,
            "new_offset": start, "new_sectors": sectors}


# --------------------------------------------------------------------------
# Disposable copies

def make_pristine(root, directory, side):
    directory = Path(directory)
    if directory.exists():
        raise SaveError(f"pristine copy already exists: {directory}")
    world, hashes = source_manifest(root)
    (directory / "region").mkdir(parents=True)
    copied = {}
    for name in INPUT_FILES:
        source_data = (world / name).read_bytes()
        if sha256(source_data) != hashes[name]["sha256"]:
            raise SaveError(f"source changed while copying: {name}")
        with (directory / name).open("xb") as output:
            output.write(source_data)
        copied[name] = sha256_file(directory / name)
        if copied[name] != hashes[name]["sha256"]:
            raise SaveError(f"copy hash mismatch: {name}")
    (directory / ".save-input-copy").write_text(MARKER)
    _, after = source_manifest(root)
    if after != hashes:
        raise SaveError("source world changed while preparing the pristine copy")
    return directory, {"side": side, "hashes": copied, "source_manifest": hashes}


def make_case_copies(root, pristine, work_root, side, cases):
    pristine = Path(pristine).resolve(strict=True)
    work_root = Path(work_root)
    result = {}
    for case in cases:
        directory = work_root / f"case-{case['id']}-{side}" / "world"
        if directory.exists():
            raise SaveError(f"case copy already exists: {directory}")
        (directory / "region").mkdir(parents=True)
        for name in INPUT_FILES:
            data = (pristine / name).read_bytes()
            with (directory / name).open("xb") as output:
                output.write(data)
        (directory / ".save-case-copy").write_text(CASE_MARKER)
        result[case["id"]] = {"world": directory}
        if case["inject"] is not None:
            fixture, fixture_path = load_tile_fixture(root, case["inject"]["fixture"])
            if fixture["chunk_x"] != case["inject"]["cx"] or fixture["chunk_z"] != case["inject"]["cz"]:
                raise SaveError("tile-entity fixture chunk differs from the corpus row")
            result[case["id"]]["injection"] = inject_tile_entity(directory, fixture)
            result[case["id"]]["fixture_sha256"] = sha256_file(fixture_path)
    return result


# --------------------------------------------------------------------------
# Native capture

def class_hashes(jar):
    import zipfile
    with zipfile.ZipFile(jar) as archive:
        return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}


def pinned_jar(path):
    path = Path(path)
    if not path.is_file() or sha256_file(path) != JAR_SHA:
        raise SaveError("wrong or missing pinned Beta 1.7.3 client JAR")
    return path.resolve()


def compile_oracle(root, jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise SaveError("javac is required for the native save-full oracle")
    classes.mkdir(parents=True, exist_ok=False)
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(root / ORACLE), str(root / VERIFY)]
    result = subprocess.run(command, cwd=root, capture_output=True, timeout=180)
    if result.returncode:
        raise SaveError("javac failed: " + result.stderr.decode("utf-8", "replace")[-3000:])
    return command


def run_oracle(root, jar, classes, pristine, work_root, retained, audit_path, corpus_bytes, timeout):
    java = shutil.which("java")
    if java is None:
        raise SaveError("java is required for the native save-full oracle")
    command = [java, "-XX:-UsePerfData", "-Xmx1024m", "-cp",
               str(classes) + os.pathsep + str(jar), "SaveFullOracle", str(jar), str(pristine),
               str(work_root), str(retained), str(audit_path)]
    result = subprocess.run(command, cwd=root, input=corpus_bytes, capture_output=True, timeout=timeout)
    if result.returncode:
        raise SaveError("native save-full oracle failed: " + result.stderr.decode("utf-8", "replace")[-4000:])
    if b"SAVE_FULL_ORACLE_OK" not in result.stderr:
        raise SaveError("native save-full oracle did not confirm completion")
    return command, result.stdout, result.stderr


def parse_oracle_rows(stdout, cases, retained_root):
    lines = stdout.decode("utf-8").splitlines()
    if len(lines) != len(cases):
        raise SaveError(f"native oracle returned {len(lines)} rows, expected {len(cases)}")
    retained_root = Path(retained_root).resolve()
    rows = []
    for line, case in zip(lines, cases):
        fields = line.split("\t")
        if len(fields) != len(ROW_FIELDS) or fields[0] != case["id"]:
            raise SaveError(f"native oracle row protocol/order mismatch: {line[:200]}")
        if fields[1] not in ("first", "second"):
            raise SaveError(f"native oracle row point is invalid: {line[:200]}")
        try:
            [int(fields[index]) for index in (2, 3, 4, 5)]
        except ValueError:
            raise SaveError(f"native oracle row has a non-integer field: {line[:200]}")
        if fields[8] != "ok":
            raise SaveError(f"native oracle did not report a reload for {case['id']}")
        path = Path(fields[9])
        if not path.is_absolute() or not path.resolve().is_relative_to(retained_root) or not path.is_dir():
            raise SaveError(f"native oracle path escapes its run directory: {fields[9]}")
        rows.append(dict(zip(ROW_FIELDS, fields)))
    return rows


def rows_text(table):
    return "".join("\t".join(row) + "\n" for row in table).encode("utf-8")


# --------------------------------------------------------------------------
# Canonical projections

def region_path(directory, cx, cz):
    return Path(directory) / f"region/r.{cx >> 5}.{cz >> 5}.mcr"


def _multiset_hash(items):
    return sha256("\n".join(sorted(items)).encode("ascii"))


def _list_items(tag):
    if tag is None:
        return 0, []
    if tag[0] != 9:
        raise SaveError("expected an NBT list")
    element, items = tag[1]
    return element, items


def chunks_projection(directory):
    entries, stats = [], {"present": 0, "absent": 0, "entity_chunks": 0}
    for cx, cz in SCENE:
        path = region_path(directory, cx, cz)
        if not path.is_file():
            entries.append(f"{cx},{cz}:absent")
            stats["absent"] += 1
            continue
        records = save_corpus.region_records(path)
        slot = (cx & 31) + 32 * (cz & 31)
        record = records.get(slot)
        if record is None:
            entries.append(f"{cx},{cz}:absent")
            stats["absent"] += 1
            continue
        level_bytes, fields = save_corpus.level_tag_bytes(record["raw"])
        entity_element, entities = _list_items(fields.get(b"Entities"))
        tile_element, tiles = _list_items(fields.get(b"TileEntities"))
        if entities or tiles:
            stats["entity_chunks"] += 1
            normalized = dict(fields)
            normalized[b"Entities"] = (9, (entity_element, []))
            normalized[b"TileEntities"] = (9, (tile_element, []))
            entries.append(f"{cx},{cz}:normalized:{sha256(save_corpus.tag_canon((10, normalized)).encode('ascii'))}"
                           f":e={_multiset_hash(save_corpus.tag_canon((10, item)) for item in entities)}"
                           f":t={_multiset_hash(save_corpus.tag_canon((10, item)) for item in tiles)}")
        else:
            entries.append(f"{cx},{cz}:exact:{sha256(level_bytes)}")
        stats["present"] += 1
    return sha256("\n".join(entries).encode("ascii")), entries, stats


def regions_projection(directory):
    lines = []
    for rx in (-1, 0):
        for rz in (-1, 0):
            path = Path(directory) / f"region/r.{rx}.{rz}.mcr"
            if not path.is_file():
                lines.append(f"{rx},{rz}:absent")
                continue
            records = save_corpus.region_records(path)
            body = ";".join(f"{slot}:{record['raw_sha256']}" for slot, record in sorted(records.items()))
            lines.append(f"{rx},{rz}:{body}")
    return sha256("\n".join(lines).encode("ascii")), lines


def source_level_multisets(world, case):
    """Canonical entity/tile multisets of the case input (after the pinned injection)."""
    result = {}
    for cx, cz in SCENE:
        path = region_path(world, cx, cz)
        records = save_corpus.region_records(path)
        slot = (cx & 31) + 32 * (cz & 31)
        if slot not in records:
            continue
        _, fields = save_corpus.level_tag_bytes(records[slot]["raw"])
        _, entities = _list_items(fields.get(b"Entities"))
        _, tiles = _list_items(fields.get(b"TileEntities"))
        if entities or tiles:
            result[f"{cx},{cz}"] = {
                "entities": _multiset_hash(save_corpus.tag_canon((10, item)) for item in entities),
                "tiles": _multiset_hash(save_corpus.tag_canon((10, item)) for item in tiles),
                "entity_count": len(entities), "tile_count": len(tiles)}
    return result


def saved_level_multisets(directory):
    result = {}
    for cx, cz in SCENE:
        path = region_path(directory, cx, cz)
        if not path.is_file():
            continue
        records = save_corpus.region_records(path)
        slot = (cx & 31) + 32 * (cz & 31)
        if slot not in records:
            continue
        _, fields = save_corpus.level_tag_bytes(records[slot]["raw"])
        _, entities = _list_items(fields.get(b"Entities"))
        _, tiles = _list_items(fields.get(b"TileEntities"))
        if entities or tiles:
            result[f"{cx},{cz}"] = {
                "entities": _multiset_hash(save_corpus.tag_canon((10, item)) for item in entities),
                "tiles": _multiset_hash(save_corpus.tag_canon((10, item)) for item in tiles),
                "entity_count": len(entities), "tile_count": len(tiles)}
    return result


def canonical_row(case, row, audit_case, retained_root, side):
    """Project one written row-point copy into the strict 11-column comparison row."""
    retained = Path(row["retained_dir"]).resolve()
    if not retained.is_relative_to(Path(retained_root).resolve()):
        raise SaveError(f"{case['id']}: retained directory escapes the run")
    point = row["row_point"]
    if point != audit_case["row_point"]:
        raise SaveError(f"{case['id']}: row point differs from the native audit")
    point_dir = retained / point
    raw, data = read_level_dat_exact(point_dir / "level.dat")
    if sha256_file(point_dir / "level.dat") != audit_case[f"{point}_level_sha256"]:
        raise SaveError(f"{case['id']}: retained level.dat hash differs from the native audit")
    level_hash = save_corpus.level_known_hash(data)
    player_hash = "-"
    if b"Player" in data:
        if data[b"Player"][0] != 10:
            raise SaveError(f"{case['id']}: written Player is not a compound")
        player_hash = sha256(encode_tag(data[b"Player"], b"Player"))
    chunks_hash, _, chunk_stats = chunks_projection(point_dir)
    regions_hash, _ = regions_projection(point_dir)

    value = int(row["point_last_played"])
    source = audit_case["source_last_played"]
    start, end = audit_case["started_ms"], audit_case["finished_ms"]
    if value == source:
        last_played_status = "unchanged"
    elif start - 1000 <= value <= end + 1000:
        last_played_status = "updated"
    else:
        last_played_status = "violated"

    source_size = audit_case["source_size_on_disk"]
    if point == "first":
        size_status = ("first_save_unchanged" if int(row["point_size_on_disk"]) == source_size
                       else "violated")
    else:
        size_status = ("second_save_accumulated"
                       if int(row["point_size_on_disk"]) == source_size + int(row["first_alloc_delta"])
                       else "violated")

    old_path = point_dir / "level.dat_old"
    if not old_path.is_file():
        old_status = "absent"
    elif point == "first":
        old_status = "source" if sha256_file(old_path) == audit_case["source_level_sha256"] else "violated"
    else:
        old_status = ("first-save" if sha256_file(old_path) == audit_case["first_level_sha256"]
                      else "violated")
    if old_status != row["point_level_old_status"]:
        raise SaveError(f"{case['id']}: level.dat_old status differs from the native audit")

    if int(row["point_size_on_disk"]) != data[b"SizeOnDisk"][1] \
            or int(row["point_last_played"]) != data[b"LastPlayed"][1]:
        raise SaveError(f"{case['id']}: row scalars differ from the written level.dat")

    if side == "java":
        reload_native, reload_rust = row["reload_native"], "-"
    else:
        reload_native, reload_rust = "-", row["reload_native"]
    return [case["id"], level_hash, player_hash, chunks_hash, regions_hash,
            last_played_status, size_status, old_status, row["new_region_status"],
            reload_native, reload_rust], {"chunks": chunk_stats}


def capture(root, directory, timeout=600, side="java"):
    root = Path(root)
    jar = pinned_jar(root / configuration(root)["client_jar"])
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    pristine, copy_evidence = make_pristine(root, directory / "input-pristine", side)
    corpus_bytes = (root / LIVE).read_bytes()
    cases = parse_corpus(corpus_bytes)
    work_root = directory / "work"
    work_root.mkdir()
    copies = make_case_copies(root, pristine, work_root, side, cases)
    source_multisets = {case["id"]: source_level_multisets(copies[case["id"]]["world"], case)
                        for case in cases}
    retained = directory / "retained"
    retained.mkdir()
    classes = directory / "classes"
    compile_command = compile_oracle(root, jar, classes)
    audit_path = directory / "native-audit.json"
    command, stdout, stderr = run_oracle(root, jar, classes, pristine, work_root, retained,
                                        audit_path, corpus_bytes, timeout)
    (directory / "oracle.stdout").write_bytes(stdout)
    (directory / "oracle.stderr").write_bytes(stderr)
    audit = json.loads(audit_path.read_text())
    rows = parse_oracle_rows(stdout, cases, retained)
    canonical, details = [], {}
    for case, row in zip(cases, rows):
        audit_case = audit["cases"][case["id"]]
        if audit_case.get("reload_native") != "ok":
            raise SaveError(f"{case['id']}: native audit did not confirm reload")
        if not audit_case.get("working_copy_mutated"):
            raise SaveError(f"{case['id']}: native save did not mutate the disposable copy")
        values, extra = canonical_row(case, row, audit_case, retained, side)
        saved_multisets = saved_level_multisets(Path(row["retained_dir"]) / row["row_point"])
        multiset = {}
        for key in sorted(set(source_multisets[case["id"]]) | set(saved_multisets)):
            before = source_multisets[case["id"]].get(key)
            after = saved_multisets.get(key)
            multiset[key] = {"source": before, "saved": after,
                             "equal": before == after}
        canonical.append(values)
        details[case["id"]] = {"row": row, "audit": audit_case, "multisets": multiset, **extra}
    _, after_manifest = source_manifest(root)
    if after_manifest != copy_evidence["source_manifest"]:
        raise SaveError("source world manifest changed during native capture")
    if input_copy_hashes(pristine) != copy_evidence["hashes"]:
        raise SaveError("pristine input copy changed during native capture")
    return {
        "directory": str(directory), "jar_sha256": JAR_SHA, "class_sha256": class_hashes(jar),
        "code_sources": audit["code_sources"], "compile_command": compile_command,
        "command": command, "corpus_sha256": sha256(corpus_bytes),
        "oracle_source_sha256": sha256_file(root / ORACLE),
        "verify_source_sha256": sha256_file(root / VERIFY),
        "audit": audit, "rows": rows, "canonical": canonical, "details": details,
        "source_manifest": copy_evidence["source_manifest"],
        "pristine_hashes": copy_evidence["hashes"],
        "copies": {case_id: {key: value for key, value in copy.items() if key != "world"}
                   for case_id, copy in copies.items()},
    }


# --------------------------------------------------------------------------
# Deterministic audit pins

def _region_headers(audit_case):
    headers = {}
    for name, entry in sorted(audit_case["region_headers"].items()):
        headers[name] = {"file_length_before": entry["file_length_before"],
                         "file_length_after": entry["file_length_after"],
                         "occupied": entry["occupied"],
                         "timestamp_changed_slots": entry["timestamp_changed_slots"]}
    return headers


def expected_audit(capture_result):
    """Deterministic pins only: no wall-clock values, compressed sizes or paths."""
    cases = {}
    tile_fixtures = {}
    for case_id, copy in capture_result["copies"].items():
        if "injection" in copy:
            tile_fixtures[case_id] = {"fixture_sha256": copy["fixture_sha256"],
                                      "chunk_record_sha256": copy["injection"]["new_record_sha256"],
                                      "old_record_sha256": copy["injection"]["old_record_sha256"],
                                      "slot": copy["injection"]["slot"],
                                      "old_offset": copy["injection"]["old_offset"],
                                      "old_sectors": copy["injection"]["old_sectors"],
                                      "new_offset": copy["injection"]["new_offset"],
                                      "new_sectors": copy["injection"]["new_sectors"]}
    for row in capture_result["canonical"]:
        case_id = row[0]
        detail = capture_result["details"][case_id]
        audit = detail["audit"]
        cases[case_id] = {
            "canonical": row,
            "row_point": audit["row_point"],
            "source_last_played": audit["source_last_played"],
            "source_size_on_disk": audit["source_size_on_disk"],
            "source_level_sha256": audit["source_level_sha256"],
            "first_written_size_on_disk": audit["first_written_size_on_disk"],
            "first_alloc_delta": audit["first_alloc_delta"],
            "second_written_size_on_disk": audit["second_written_size_on_disk"],
            "second_alloc_delta": audit["second_alloc_delta"],
            "point_level_old_status": audit["point_level_old_status"],
            "new_region_status": audit["new_region_status"],
            "regions_byte_identical": audit["regions_byte_identical"],
            "source_player_keys": audit["source_player_keys"],
            "written_player_keys": audit["written_player_keys"],
            "native_dropped_player_fields": audit["native_dropped_player_fields"],
            "source_entities": audit["source_entities"],
            "reload_entities": audit["reload_entities"],
            "source_tiles": audit["source_tiles"],
            "reload_tiles": audit["reload_tiles"],
            "edits": audit["edits"],
            "second_edit": audit["second_edit"],
            "region_headers": _region_headers(audit),
            "chunk_projection": detail["chunks"],
            "multisets": detail["multisets"],
        }
    return {
        "jar_sha256": capture_result["jar_sha256"],
        "class_sha256": capture_result["class_sha256"],
        "native_classes": CLASS_NAMES,
        "oracle_source_sha256": capture_result["oracle_source_sha256"],
        "verify_source_sha256": capture_result["verify_source_sha256"],
        "corpus_sha256": capture_result["corpus_sha256"],
        "native_rows_sha256": sha256(rows_text(capture_result["canonical"])),
        "source_manifest": capture_result["source_manifest"],
        "spawn_chunk": [SPAWN_X, SPAWN_Z],
        "scene": [f"{cx},{cz}" for cx, cz in SCENE],
        "tile_entity_fixtures": tile_fixtures,
        "cases": cases,
    }


def provenance_text(audit):
    tile = audit["tile_entity_fixtures"]
    tile_lines = "".join(f"- `{case}`: fixture `{value['fixture_sha256']}`, injected chunk record "
                         f"`{value['old_record_sha256']}` -> `{value['chunk_record_sha256']}` "
                         f"(slot {value['slot']}, {value['old_offset']}:{value['old_sectors']} -> "
                         f"{value['new_offset']}:{value['new_sectors']} sectors)\n"
                         for case, value in tile.items())
    return f"""# SAVE-002 full loaded-world save corpus

Origin: the pinned Beta 1.7.3 client JAR
`{audit['jar_sha256']}` (1465375 bytes) executed against a marked disposable
copy of the Prism world `New World` (level.dat, level.dat_old and four region
files pinned by the ignored local manifest `artifacts/user-world-postplay.sha256`).
The source world is only stat/read/hash/copied; no native save class ever sees it.

Scene: spawn chunk ({SPAWN_X},{SPAWN_Z}), 25 chunks cx,cz in [-3..1], overworld only.
Source manifest (size, sha256):

```
{json.dumps(audit['source_manifest'], indent=2, sort_keys=True)}
```

Native classes pinned by SHA-256 (and each one's CodeSource must be the supplied JAR):
`{' '.join(CLASS_NAMES)}`.

Corpus `full.tsv` sha256 `{audit['corpus_sha256']}`; canonical rows `native.tsv`
sha256 `{audit['native_rows_sha256']}`. Oracle source `{audit['oracle_source_sha256']}`,
verifier source `{audit['verify_source_sha256']}`.

Cases, in order: {', '.join(audit['cases'])}. Each case runs on its own
disposable copy under `artifacts/parity/save-full/run-*/`; the pristine input
copy is marked `SAVE-002 copied inputs` and is re-hashed after every run.

Tile-entity mutations (applied to the disposable copy before the native save):

{tile_lines}
## Protocol

`native.tsv` has one 11-column row per case:

```
case_id level_known_sha256 player_nbt_sha256 chunks_sha256 regions_sha256
        last_played_status size_on_disk_status level_dat_old_status
        new_region_status reload_native reload_rust
```

- `level_known_sha256`: canonical typed `Data` without `Player`, `LastPlayed`,
  `SizeOnDisk`.
- `player_nbt_sha256`: exact decompressed `Data.Player` tag bytes (type, name and
  payload in the native writer's order), `-` when no player was written.
- `chunks_sha256`: SHA-256 of the sorted `cx,cz:<projection>` lines for all 25
  chunks. A present chunk is `exact:<sha256 of the exact Level tag bytes>`, or
  for a chunk with entities `normalized:<sha of Level with empty Entities/
  TileEntities>:e=<entity multiset>:t=<tile multiset>`; a chunk lost by a
  documented region recreation is `absent`.
- `regions_sha256`: SHA-256 of the sorted `rx,rz:slot:payload_sha256;...` lines
  for all occupied slots of all four regions. Offsets, sector counts and
  timestamps are excluded.
- `last_played_status`: `updated` (native wall clock inside the run window),
  `unchanged` (equal to the source value) or `violated`.
- `size_on_disk_status`: `first_save_unchanged` when the first quit loop wrote
  the source SizeOnDisk (D() runs before the chunks), `second_save_accumulated`
  when the second save wrote source + allocation delta of the first save, or
  `violated`. Each side is evaluated with its own recorded deltas.
- `level_dat_old_status`: `source` when level.dat_old is the original level.dat
  after the first save, `first-save` after the second save of `second-save`,
  `absent` or `violated`.
- `new_region_status`: `created` when the dropped region file was recreated,
  `absent` when no region file appeared, `violated`.
- `reload_native`/`reload_rust`: `ok` only after the written copy was read back
  through the original read path (player and all affected chunks verified) and,
  except for `second-save`, another edit+save+reload succeeded.

Comparison policy: exact canonical rows. Compressed zlib/gzip bytes, region
offsets, sector counts and timestamps are never compared between sides;
allocation policy is checked per side from the native header audit
(`file_length`, occupied `slot:offset:sectors`, changed timestamp slots).
`session.lock`, empty `data/`/`players/` directories, file modes and mtimes are
not compared. Two independent native JVM runs must be canonically identical.

`second-save` does not re-read `ei` between its two quit loops, so the second
`level.dat` carries the first save's accumulated SizeOnDisk; the per-case
allocation deltas are pinned in `audit.json` and the status formula plus the
report mutations reject any wrong value. `new-region` documents the loss of the
unloaded chunks of the recreated region: it is not a continuation of the whole
world.
"""


def load_audit(root=ROOT):
    path = Path(root) / AUDIT
    if not path.is_file():
        raise SaveError("committed SAVE-002 audit.json is missing")
    return json.loads(path.read_text())


def verify_only(root=ROOT):
    """Static checks without running native code."""
    root = Path(root)
    audit = load_audit(root)
    jar = pinned_jar(root / configuration(root)["client_jar"])
    if audit["jar_sha256"] != JAR_SHA:
        raise SaveError("pinned JAR hash differs")
    if audit["class_sha256"] != class_hashes(jar):
        raise SaveError("pinned class hashes differ from the configured JAR")
    if audit["native_classes"] != CLASS_NAMES:
        raise SaveError("audit native class list differs from the oracle list")
    if audit["oracle_source_sha256"] != sha256_file(root / ORACLE):
        raise SaveError("SaveFullOracle.java changed; re-pin the fixture explicitly")
    if audit["verify_source_sha256"] != sha256_file(root / VERIFY):
        raise SaveError("SaveFullVerify.java changed; re-pin the fixture explicitly")
    if audit["corpus_sha256"] != sha256_file(root / LIVE):
        raise SaveError("full.tsv changed; re-pin the fixture explicitly")
    native = (root / NATIVE).read_bytes()
    if audit["native_rows_sha256"] != sha256(native):
        raise SaveError("native.tsv hash differs from the audit pin")
    cases = parse_corpus((root / LIVE).read_bytes())
    lines = native.decode("utf-8").splitlines()
    if len(lines) != len(cases):
        raise SaveError("native.tsv row count differs from the corpus cases")
    for line, case in zip(lines, cases):
        fields = line.split("\t")
        if len(fields) != len(CANON_FIELDS) or fields[0] != case["id"]:
            raise SaveError("native.tsv row schema/order mismatch")
        if fields != audit["cases"][case["id"]]["canonical"]:
            raise SaveError(f"{case['id']}: native.tsv row differs from audit.json")
    tile = audit["tile_entity_fixtures"]
    for case in cases:
        if case["inject"] is not None:
            fixture, path = load_tile_fixture(root, case["inject"]["fixture"])
            if tile[case["id"]]["fixture_sha256"] != sha256_file(path):
                raise SaveError("tile-entity fixture changed")
    provenance = (root / PROVENANCE).read_text()
    for needle in (JAR_SHA, audit["corpus_sha256"], audit["native_rows_sha256"]):
        if needle not in provenance:
            raise SaveError("provenance.md does not pin JAR/corpus/native hashes")
    return audit, native


def run(live=False, write=False, timeout=600, root=ROOT):
    root = Path(root)
    audit = None
    if live:
        artifacts = artifacts_root(root)
        parent = artifacts / "parity/save-full"
        parent.mkdir(parents=True, exist_ok=True)
        runs = []
        for index in (1, 2):
            directory = Path(tempfile.mkdtemp(prefix=f"corpus-{index}-", dir=parent))
            runs.append(capture(root, directory, timeout=timeout))
        first, second = expected_audit(runs[0]), expected_audit(runs[1])
        if rows_text(runs[0]["canonical"]) != rows_text(runs[1]["canonical"]):
            raise SaveError("two independent native runs are not canonically identical")
        if first != second:
            for key in sorted(set(first) | set(second)):
                if first.get(key) != second.get(key):
                    raise SaveError(f"two independent native runs disagree: {key}")
        audit = first
        if write:
            (root / NATIVE).write_bytes(rows_text(runs[0]["canonical"]))
            (root / AUDIT).write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
            (root / PROVENANCE).write_text(provenance_text(audit))
        else:
            committed = load_audit(root)
            if audit != committed:
                for key in sorted(set(audit) | set(committed)):
                    if audit.get(key) != committed.get(key):
                        raise SaveError(f"live SAVE-002 audit differs from committed pin: {key}")
            if (root / NATIVE).read_bytes() != rows_text(runs[0]["canonical"]):
                raise SaveError("live canonical rows differ from committed native.tsv")
    else:
        audit, _ = verify_only(root)
    print(f"PASS: SAVE-002 native full-save corpus; cases={len(audit['cases'])} "
          f"rows_sha256={audit['native_rows_sha256']} classes={len(audit['class_sha256'])}")
    return audit


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="run the pinned native oracle twice")
    parser.add_argument("--write", action="store_true", help="replace native.tsv/audit.json/provenance.md with a live capture")
    parser.add_argument("--timeout", type=float, default=600)
    args = parser.parse_args(argv)
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    try:
        run(live=args.live, write=args.write, timeout=args.timeout)
    except (SaveError, OSError, ValueError, KeyError, json.JSONDecodeError, subprocess.SubprocessError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
