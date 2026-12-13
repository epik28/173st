#!/usr/bin/env python3
"""SAVE-001 native corpus: read-only source manifest, disposable copies,
native save oracle capture, and canonical projections of the written world.

The user's Prism world is only stat/read/hash/copied. Native save classes see
marked copies below artifacts/ exclusively.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import tomllib
import zlib

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/save"
LIVE = FIXTURE / "live.tsv"
NATIVE = FIXTURE / "native.tsv"
AUDIT = FIXTURE / "audit.json"
PROVENANCE = FIXTURE / "provenance.md"
ORACLE = Path("tools/oracle/src/SaveOracle.java")
VERIFY = Path("tools/oracle/src/SaveVerify.java")
CORPUS = Path("tools/oracle/save_corpus.py")
MARKER = "SAVE-001 copied inputs\n"
CASE_MARKER = "SAVE-001 case copy\n"
VERIFY_MARKER = "SAVE-001 verify copy\n"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_NAMES = ["mx","fm","ld","to","qj","hz","rj","as","ij","nu","ei","sn","ls","gs","lm","fd","xa","uu"]
INPUT_FILES = ["level.dat", "region/r.-1.-1.mcr", "region/r.-1.0.mcr", "region/r.0.-1.mcr", "region/r.0.0.mcr"]
REGION = "region/r.0.0.mcr"
TARGET = {"chunk_x": 0, "chunk_z": 0, "x": 3, "y": 10, "z": 4, "old_id": 1, "new_id": 3}
SECOND = {"x": 4, "y": 10, "z": 4, "old_id": 1, "new_id": 3}
ROW_FIELDS = ["case_id", "last_played", "source_size_on_disk", "written_size_on_disk",
              "allocation_delta", "reload", "chunk_nbt", "first_level", "first_region"]
CANON_FIELDS = ["case_id", "level_known_sha256", "player_supported_sha256", "chunk_nbt_sha256",
                "region_target_nbt_sha256", "region_other_slots_sha256",
                "last_played_status", "size_on_disk_status", "reload_native", "reload_rust"]


class SaveError(Exception):
    pass


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    return sha256(Path(path).read_bytes())


def artifacts_root(root=ROOT):
    local = root / "config/local.toml"
    if local.is_file():
        value = tomllib.loads(local.read_text()).get("paths", {}).get("artifacts", "artifacts")
        return root / value
    return root / "artifacts"


def configuration(root=ROOT):
    path = root / "config/local.toml"
    if not path.is_file():
        raise SaveError("config/local.toml is required")
    return tomllib.loads(path.read_text())["paths"]


def source_manifest(root=ROOT):
    """Hash the six pinned source files without ever opening them for write."""
    paths = configuration(root)
    manifest_path = artifacts_root(root) / "user-world-postplay.sha256"
    if not manifest_path.is_file():
        raise SaveError(f"local source manifest is missing: {manifest_path}")
    world = (root / paths["prism_instance"] / "minecraft/saves/New World").resolve(strict=True)
    expected = {}
    for number, line in enumerate(manifest_path.read_text().splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 3 or fields[0] in expected:
            raise SaveError(f"manifest line {number}: invalid/duplicate entry")
        name, size, digest = fields
        if name not in {"level.dat", "level.dat_old", *[f for f in INPUT_FILES if f.startswith("region/")]}:
            raise SaveError(f"manifest line {number}: unexpected source file {name}")
        if not size.isdigit() or len(digest) != 64 or any(c not in "0123456789abcdef" for c in digest):
            raise SaveError(f"manifest line {number}: invalid size/hash")
        expected[name] = (int(size), digest)
    if set(expected) != {"level.dat", "level.dat_old", *[f for f in INPUT_FILES if f.startswith("region/")]}:
        raise SaveError("source manifest must pin level.dat, level.dat_old and four regions")
    result = {}
    for name, (size, digest) in sorted(expected.items()):
        path = world / name
        if Path(name).name != name and not name.startswith("region/"):
            raise SaveError(f"source path escape: {name}")
        if path.is_symlink() or not path.is_file() or path.resolve(strict=True).parent != (world / Path(name).parent).resolve():
            raise SaveError(f"source path is not a regular in-tree file: {name}")
        data = path.read_bytes()
        if len(data) != size or sha256(data) != digest:
            raise SaveError(f"source manifest mismatch: {name} (never refreshed automatically)")
        result[name] = {"size": size, "sha256": digest}
    return world, result


def input_copy_hashes(directory):
    return {name: sha256_file(Path(directory) / name) for name in INPUT_FILES}


def make_pristine(root, directory, side):
    """Two independent pristine copies: only level.dat + four regions, with a marker."""
    directory = Path(directory)
    if directory.exists():
        raise SaveError(f"pristine copy already exists: {directory}")
    world, hashes = source_manifest(root)
    (directory / "region").mkdir(parents=True)
    copied = {}
    for name in INPUT_FILES:
        source = world / name
        data = source.read_bytes()
        if sha256(data) != hashes[name]["sha256"]:
            raise SaveError(f"source changed while copying: {name}")
        with (directory / name).open("xb") as output:
            output.write(data)
        copied[name] = sha256_file(directory / name)
        if copied[name] != hashes[name]["sha256"]:
            raise SaveError(f"copy hash mismatch: {name}")
    (directory / ".save-input-copy").write_text(MARKER)
    _, after = source_manifest(root)
    if after != hashes:
        raise SaveError("source world changed while preparing the pristine copy")
    return directory, {"side": side, "hashes": copied, "source_manifest": hashes}


def make_case_copies(pristine, work_root, side, cases):
    """One disposable working copy per case; the pristine copy is never reused."""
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
        result[case["id"]] = str(directory)
    return result


# --------------------------------------------------------------------------
# Corpus

def parse_corpus(data):
    """Strict card corpus: contiguous case blocks, one edit and/or one player row."""
    if isinstance(data, str):
        data = data.encode("utf-8")
    cases, order, closed, current = {}, [], set(), None
    for number, line in enumerate(data.decode("utf-8").splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) < 2 or not fields[0] or not all(c.isalnum() or c in "_-" for c in fields[0]):
            raise SaveError(f"corpus line {number}: invalid case id")
        case_id = fields[0]
        if case_id != current:
            if current is not None:
                closed.add(current)
            if case_id in closed:
                raise SaveError(f"corpus line {number}: case rows are not contiguous")
            current = case_id
        case = cases.setdefault(case_id, {"id": case_id, "edit": None, "player": None})
        if case_id not in order:
            order.append(case_id)
        kind = fields[1]
        if kind == "edit":
            if len(fields) != 9 or case["edit"] is not None:
                raise SaveError(f"corpus line {number}: invalid/duplicate edit row")
            values = []
            for text in fields[2:]:
                if not text or (text[0] == "0" and len(text) > 1) or (text[0] == "-" and (len(text) < 2 or text[1] == "0")):
                    raise SaveError(f"corpus line {number}: non-canonical integer")
                try:
                    values.append(int(text))
                except ValueError:
                    raise SaveError(f"corpus line {number}: invalid integer")
            if values != [TARGET[k] for k in ("chunk_x", "chunk_z", "x", "y", "z", "old_id", "new_id")]:
                raise SaveError(f"corpus line {number}: edit outside the bounded C01 contract")
            case["edit"] = dict(zip(("chunk_x", "chunk_z", "x", "y", "z", "old_id", "new_id"), values))
        elif kind == "player":
            if len(fields) != 9 or case["player"] is not None:
                raise SaveError(f"corpus line {number}: invalid/duplicate player row")
            try:
                pos = [float(fields[index]) for index in (2, 3, 4)]
                health, air, fire = (int(fields[index]) for index in (5, 6, 7))
            except ValueError:
                raise SaveError(f"corpus line {number}: invalid player scalar")
            if not all(value == value and abs(value) != float("inf") for value in pos):
                raise SaveError(f"corpus line {number}: non-finite position")
            if not 0 <= health <= 32767 or abs(air) > 32767 or abs(fire) > 32767:
                raise SaveError(f"corpus line {number}: player scalar outside i16")
            inventory = []
            for token in ([] if not fields[8] else fields[8].split(";")):
                parts = token.split(":")
                if len(parts) != 4 or any(not part or (part[0] == "0" and len(part) > 1) for part in parts):
                    raise SaveError(f"corpus line {number}: invalid inventory token")
                try:
                    slot, item_id, count, damage = map(int, parts)
                except ValueError:
                    raise SaveError(f"corpus line {number}: invalid inventory number")
                if not 0 <= slot <= 35 or not 0 <= item_id <= 65535 or not 1 <= count <= 127 or not 0 <= damage <= 255:
                    raise SaveError(f"corpus line {number}: inventory outside contract")
                if any(entry[0] == slot for entry in inventory):
                    raise SaveError(f"corpus line {number}: duplicate inventory slot")
                inventory.append((slot, item_id, count, damage))
            case["player"] = {"pos": pos, "health": health, "air": air, "fire": fire,
                              "inventory": inventory}
        else:
            raise SaveError(f"corpus line {number}: unknown kind {kind}")
    if not cases:
        raise SaveError("corpus is empty")
    if not any(case["edit"] for case in cases.values()) or not any(case["player"] for case in cases.values()):
        raise SaveError("corpus must contain an edit case and a player case")
    return [cases[case_id] for case_id in order]


# --------------------------------------------------------------------------
# NBT wire inspection (independent of Java; compound order is canonicalized)

class Nbt:
    def __init__(self, data):
        self.data, self.offset = bytes(data), 0

    def take(self, count):
        if count < 0 or self.offset + count > len(self.data):
            raise SaveError("truncated NBT")
        result = self.data[self.offset:self.offset + count]
        self.offset += count
        return result

    def number(self, width, signed=True):
        return int.from_bytes(self.take(width), "big", signed=signed)

    def payload(self, kind, depth=0):
        if depth > 512:
            raise SaveError("NBT depth limit")
        if kind in (1, 2, 3, 4):
            return self.number({1: 1, 2: 2, 3: 4, 4: 8}[kind])
        if kind == 5:
            return self.take(4)  # raw IEEE-754 bits
        if kind == 6:
            return self.take(8)
        if kind == 7:
            length = self.number(4)
            if length < 0 or length > 32 * 1024 * 1024:
                raise SaveError("NBT byte-array length")
            return self.take(length)
        if kind == 8:
            return self.take(self.number(2, False))
        if kind == 9:
            element = self.number(1, False)
            length = self.number(4)
            if length < 0 or length > 2_000_000:
                raise SaveError("NBT list length")
            if element not in range(12) or (element == 0 and length):
                raise SaveError("NBT list element type")
            return element, [self.payload(element, depth + 1) for _ in range(length)]
        if kind == 10:
            fields = {}
            while True:
                child = self.number(1, False)
                if child == 0:
                    return fields
                name = self.take(self.number(2, False))
                if name in fields:
                    raise SaveError("duplicate NBT compound field")
                fields[name] = child, self.payload(child, depth + 1)
        if kind == 11:
            length = self.number(4)
            if length < 0 or length > 2_000_000:
                raise SaveError("NBT int-array length")
            return [self.number(4) for _ in range(length)]
        raise SaveError(f"unsupported NBT tag type {kind}")

    def root(self):
        kind = self.number(1, False)
        name = self.take(self.number(2, False))
        value = self.payload(kind)
        if self.offset != len(self.data):
            raise SaveError("trailing NBT bytes")
        return kind, name, value


def nbt_root(data):
    return Nbt(data).root()


def tag_canon(tag):
    kind, value = tag
    if kind in (1, 2, 3, 4):
        return f"{kind}:{value}"
    if kind == 5:
        return "5:" + value.hex()
    if kind == 6:
        return "6:" + value.hex()
    if kind == 7:
        return "7:" + value.hex()
    if kind == 8:
        return "8:" + value.hex()
    if kind == 9:
        element, items = value
        return f"9:{element}[" + ",".join(tag_canon((element, item)) for item in items) + "]"
    if kind == 10:
        return "10{" + ",".join(name.hex() + "=" + tag_canon(child)
                               for name, child in sorted(value.items())) + "}"
    if kind == 11:
        return "11[" + ",".join(map(str, value)) + "]"
    raise SaveError(f"unsupported tag {kind}")


def tag_hash(tag):
    return sha256(tag_canon(tag).encode("ascii"))


def read_level_dat(path):
    data = gzip.decompress(Path(path).read_bytes())
    kind, name, value = nbt_root(data)
    if kind != 10 or name != b"" or b"Data" not in value:
        raise SaveError("level.dat must be one named/unnamed Data compound")
    data_tag = value[b"Data"]
    if data_tag[0] != 10:
        raise SaveError("Data must be a compound")
    return data_tag[1]


def level_known_hash(data_compound):
    projected = {name: tag for name, tag in data_compound.items()
                 if name not in {b"Player", b"LastPlayed", b"SizeOnDisk"}}
    return tag_hash((10, projected))


def player_supported_hash(player_compound):
    required = {b"Pos": 9, b"Health": 2, b"Air": 2, b"Fire": 2, b"Inventory": 9}
    for name, kind in required.items():
        if name not in player_compound or player_compound[name][0] != kind:
            raise SaveError(f"player field {name!r} missing or wrong type")
    pos_kind, pos = player_compound[b"Pos"]
    if pos[0] != 6 or len(pos[1]) != 3:
        raise SaveError("player Pos must be three doubles")
    entries = []
    inv_kind, inventory = player_compound[b"Inventory"]
    if inv_kind != 9 or (inventory[1] and inventory[0] != 10):
        raise SaveError("player Inventory must be a compound list")
    seen = set()
    for entry in inventory[1]:
        slots = entry.get(b"Slot")
        if slots is None or slots[0] != 1:
            raise SaveError("inventory Slot must be a byte")
        slot = slots[1]
        if not 0 <= slot <= 35:
            continue  # armor is opaque to this projection
        if slot in seen:
            raise SaveError("duplicate main-inventory slot")
        seen.add(slot)
        for name, kind in ((b"id", 2), (b"Count", 1), (b"Damage", 2)):
            if name not in entry or entry[name][0] != kind:
                raise SaveError(f"inventory field {name!r} missing or wrong type")
        entries.append((slot, entry[b"id"][1], entry[b"Count"][1], entry[b"Damage"][1]))
    entries.sort()
    text = ("pos=" + ",".join(bits.hex() for bits in pos[1])
            + "|health=" + str(player_compound[b"Health"][1])
            + "|air=" + str(player_compound[b"Air"][1])
            + "|fire=" + str(player_compound[b"Fire"][1])
            + "|inv=" + ";".join(",".join(map(str, entry)) for entry in entries))
    return sha256(text.encode("ascii")), {"pos_bits": [bits.hex() for bits in pos[1]],
                                         "health": player_compound[b"Health"][1],
                                         "air": player_compound[b"Air"][1],
                                         "fire": player_compound[b"Fire"][1],
                                         "inventory": [list(entry) for entry in entries]}


def region_records(path):
    data = Path(path).read_bytes()
    if len(data) < 8192 or len(data) % 4096:
        raise SaveError("region file size/alignment")
    sectors = len(data) // 4096
    locations = [int.from_bytes(data[i*4:i*4+4], "big") for i in range(1024)]
    timestamps = [int.from_bytes(data[4096+i*4:4100+i*4], "big") for i in range(1024)]
    records = {}
    for slot, location in enumerate(locations):
        offset, count = location >> 8, location & 255
        if not location:
            continue
        if offset < 2 or count == 0 or offset + count > sectors:
            raise SaveError(f"region slot {slot}: invalid header")
        length = int.from_bytes(data[offset*4096:offset*4096+4], "big")
        if length < 1 or offset*4096 + 4 + length > len(data):
            raise SaveError(f"region slot {slot}: invalid record length")
        compression = data[offset*4096+4]
        payload = data[offset*4096+5:offset*4096+4+length]
        if compression == 1:
            raw = gzip.decompress(payload)
        elif compression == 2:
            raw = zlib.decompress(payload)
        else:
            raise SaveError(f"region slot {slot}: unsupported compression {compression}")
        nbt_root(raw)  # the payload must be one complete NBT root
        records[slot] = {"timestamp": timestamps[slot], "compression": compression,
                         "compressed_length": len(payload), "raw": raw,
                         "raw_sha256": sha256(raw)}
    return records


def level_tag_bytes(record):
    """Exact Level tag bytes inside a one-child root record (type, name and payload)."""
    reader = Nbt(record)
    if reader.number(1, False) != 10 or reader.take(reader.number(2, False)) != b"":
        raise SaveError("region record is not an unnamed compound root")
    start = reader.offset
    child = reader.number(1, False)
    if child != 10 or reader.take(reader.number(2, False)) != b"Level":
        raise SaveError("region record does not start with a Level compound")
    fields = reader.payload(child)
    end = reader.offset
    if reader.number(1, False) != 0 or reader.offset != len(record):
        raise SaveError("region record has trailing data after Level")
    return record[start:end], fields


def region_projection(path, target_slot=0):
    records = region_records(path)
    if target_slot not in records:
        raise SaveError("target region slot is absent after native save")
    target = records[target_slot]
    level_bytes, level_fields = level_tag_bytes(target["raw"])
    others = ";".join(f"{slot}:{record['raw_sha256']}" for slot, record in sorted(records.items())
                      if slot != target_slot)
    return {
        "target_nbt_sha256": target["raw_sha256"],
        "target_level_sha256": sha256(level_bytes),
        "target_level": tag_canon((10, level_fields)),
        "other_slots_sha256": sha256(others.encode("ascii")),
        "target": {key: target[key] for key in ("timestamp", "compression", "compressed_length")},
        "target_decompressed_length": len(target["raw"]),
        "slot_count": len(records),
    }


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
        raise SaveError("javac is required for the native save oracle")
    classes.mkdir(parents=True, exist_ok=False)
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(root / ORACLE), str(root / VERIFY)]
    result = subprocess.run(command, cwd=root, capture_output=True, timeout=120)
    if result.returncode:
        raise SaveError("javac failed: " + result.stderr.decode("utf-8", "replace")[-3000:])
    return command


def run_oracle(root, jar, classes, pristine, work_root, retained, audit_path,
               corpus_bytes, timeout):
    java = shutil.which("java")
    if java is None:
        raise SaveError("java is required for the native save oracle")
    command = [java, "-XX:-UsePerfData", "-Xmx512m", "-cp",
               str(classes) + os.pathsep + str(jar), "SaveOracle", str(jar), str(pristine),
               str(work_root), str(retained), str(audit_path)]
    result = subprocess.run(command, cwd=root, input=corpus_bytes, capture_output=True, timeout=timeout)
    if result.returncode:
        raise SaveError("native save oracle failed: " + result.stderr.decode("utf-8", "replace")[-4000:])
    if b"SAVE_ORACLE_OK" not in result.stderr:
        raise SaveError("native save oracle did not confirm completion")
    return command, result.stdout, result.stderr


def parse_oracle_rows(stdout, cases, work_root, retained):
    lines = stdout.decode("utf-8").splitlines()
    if len(lines) != len(cases):
        raise SaveError(f"native oracle returned {len(lines)} rows, expected {len(cases)}")
    work_root = Path(work_root).resolve()
    retained = Path(retained).resolve()
    rows = []
    for line, case in zip(lines, cases):
        fields = line.split("\t")
        if len(fields) != len(ROW_FIELDS) or fields[0] != case["id"]:
            raise SaveError(f"native oracle row protocol/order mismatch: {line[:200]}")
        try:
            numbers = [int(fields[index]) for index in (1, 2, 3, 4)]
        except ValueError:
            raise SaveError(f"native oracle row has a non-integer field: {line[:200]}")
        if fields[5] != "ok":
            raise SaveError(f"native oracle did not report a reload for {case['id']}")
        for index in (6, 7, 8):
            path = Path(fields[index])
            parent = retained if index == 6 else work_root
            if not path.is_absolute() or not path.resolve().is_relative_to(parent):
                raise SaveError(f"native oracle path escapes its run directory: {fields[index]}")
            if not path.is_file():
                raise SaveError(f"native oracle path is missing: {fields[index]}")
        rows.append({"case_id": fields[0], "last_played": numbers[0],
                     "source_size_on_disk": numbers[1], "written_size_on_disk": numbers[2],
                     "allocation_delta": numbers[3], "reload": fields[5],
                     "chunk_nbt": fields[6], "first_level": fields[7], "first_region": fields[8]})
    return rows


def canonical_row(root, case, row, audit_case, start_ms, end_ms, side, expected_now_ms=None):
    """Project one written first-save copy into the strict comparison row."""
    level_path = Path(row["first_level"])
    region_path = Path(row["first_region"])
    if audit_case.get("first_save_level_sha256") is not None \
            and sha256_file(level_path) != audit_case["first_save_level_sha256"]:
        raise SaveError(f"{case['id']}: retained level.dat hash differs from native audit")
    if audit_case.get("first_save_region_sha256") is not None \
            and sha256_file(region_path) != audit_case["first_save_region_sha256"]:
        raise SaveError(f"{case['id']}: retained region hash differs from native audit")
    data = read_level_dat(level_path)
    level_hash = level_known_hash(data)
    if b"Player" not in data:
        raise SaveError(f"{case['id']}: written Data.Player is absent")
    player_hash, player_facts = player_supported_hash(data[b"Player"][1])
    chunk = Path(row["chunk_nbt"]).read_bytes()
    kind, name, value = nbt_root(chunk)
    if kind != 10 or name != b"" or b"Level" not in value or value[b"Level"][0] != 10:
        raise SaveError(f"{case['id']}: native serialized NBT is not a Level root")
    region = region_projection(region_path)
    if tag_canon(value[b"Level"]) != region["target_level"]:
        raise SaveError(f"{case['id']}: native reload/serialize Level differs semantically from region record")
    if case["player"] is not None:
        if expected_now_ms is not None:
            last_played_status = "updated" if row["last_played"] == expected_now_ms else "wrong_now_ms"
        else:
            last_played_status = "updated" if row["last_played"] != 0 and start_ms <= row["last_played"] <= end_ms else "stale"
        size_status = "source_plus_alloc" if row["written_size_on_disk"] == row["source_size_on_disk"] + row["allocation_delta"] else "violated"
    else:
        last_played_status = "unchanged" if row["last_played"] == audit_case.get("source_last_played") else "unexpected"
        size_status = "unchanged" if row["written_size_on_disk"] == row["source_size_on_disk"] else "unexpected"
    return [case["id"], level_hash, player_hash, region["target_level_sha256"], region["target_nbt_sha256"],
            region["other_slots_sha256"], last_played_status, size_status,
            row["reload"] if side == "java" else "-", "-" if side == "java" else "ok"], {
        "player": player_facts, "region": region, "last_played": row["last_played"]}


def spawn_column(pristine):
    """The corpus Pos is meaningful only if the spawn column is standable air."""
    path = Path(pristine) / "region/r.-1.-1.mcr"
    records = region_records(path)
    slot = 31 + 31 * 32  # chunk (-1,-1) in region r.-1.-1
    if slot not in records:
        raise SaveError("spawn chunk (-1,-1) is absent from the input copy")
    kind, name, fields = nbt_root(records[slot]["raw"])
    if kind != 10 or b"Level" not in fields or fields[b"Level"][0] != 10:
        raise SaveError("spawn chunk has no Level compound")
    blocks = fields[b"Level"][1].get(b"Blocks")
    if blocks is None or blocks[0] != 7 or len(blocks[1]) != 32768:
        raise SaveError("spawn chunk Blocks array is invalid")
    values = [blocks[1][y + 11 * 128 + 7 * 2048] for y in (65, 66, 67)]
    if values != [0, 0, 0]:
        raise SaveError(f"corpus spawn column (-9,-5) is not standable air at feet y=65: {values}")
    return {"chunk_x": -1, "chunk_z": -1, "x": -9, "z": -5, "feet_y": 65, "ids": values}


def capture(root, directory, timeout=180, side="java", keep=False):
    """Run the native oracle once in a fresh run directory and canonicalize it."""
    root = Path(root)
    jar = pinned_jar(root / configuration(root)["client_jar"])
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    pristine, copy_evidence = make_pristine(root, directory / "input-pristine", side)
    column = spawn_column(pristine)
    corpus_bytes = (root / LIVE).read_bytes()
    cases = parse_corpus(corpus_bytes)
    work_root = directory / "work"
    work_root.mkdir()
    make_case_copies(pristine, work_root, side, cases)
    retained = directory / "retained"
    retained.mkdir()
    classes = directory / "classes"
    compile_command = compile_oracle(root, jar, classes)
    audit_path = directory / "native-audit.json"
    start_ms = int(time.time() * 1000)
    command, stdout, stderr = run_oracle(root, jar, classes, pristine, work_root, retained,
                                        audit_path, corpus_bytes, timeout)
    end_ms = int(time.time() * 1000)
    (directory / "oracle.stdout").write_bytes(stdout)
    (directory / "oracle.stderr").write_bytes(stderr)
    audit = json.loads(audit_path.read_text())
    rows = parse_oracle_rows(stdout, cases, work_root, retained)
    canonical, details = [], {}
    for case, row in zip(cases, rows):
        audit_case = audit["cases"][case["id"]]
        if audit_case.get("reload_native") != "ok":
            raise SaveError(f"{case['id']}: native audit did not confirm reload")
        if not audit_case.get("working_copy_mutated"):
            raise SaveError(f"{case['id']}: native save did not mutate the disposable copy")
        allowed = {REGION} | ({"level.dat"} if case["player"] else set())
        for name in INPUT_FILES:
            changed = audit_case["input_hashes_after"][name] != audit_case["input_hashes_before"][name]
            if changed and name not in allowed:
                raise SaveError(f"{case['id']}: native save touched a non-target input: {name}")
            if name == "level.dat" and not case["player"] and changed:
                raise SaveError(f"{case['id']}: block-only case rewrote level.dat")
        canonical_values, extra = canonical_row(root, case, row, audit_case, start_ms, end_ms, side)
        canonical.append(canonical_values)
        details[case["id"]] = {"row": row, "audit": audit_case, **extra}
    _, after_manifest = source_manifest(root)
    if after_manifest != copy_evidence["source_manifest"]:
        raise SaveError("source world manifest changed during native capture")
    if input_copy_hashes(pristine) != copy_evidence["hashes"]:
        raise SaveError("pristine input copy changed during native capture")
    return {
        "directory": str(directory),
        "jar_sha256": JAR_SHA,
        "class_sha256": class_hashes(jar),
        "code_sources": audit["code_sources"],
        "compile_command": compile_command,
        "command": command,
        "corpus_sha256": sha256(corpus_bytes),
        "oracle_source_sha256": sha256_file(root / ORACLE),
        "verify_source_sha256": sha256_file(root / VERIFY),
        "audit": audit,
        "rows": rows,
        "canonical": canonical,
        "details": details,
        "source_manifest": copy_evidence["source_manifest"],
        "pristine_hashes": copy_evidence["hashes"],
        "spawn_column": column,
        "start_ms": start_ms,
        "end_ms": end_ms,
    }


def rows_text(canonical):
    return "".join("\t".join(row) + "\n" for row in canonical).encode("utf-8")


def expected_audit(capture_result):
    """Deterministic pins only: no timestamps, sizes of compressed output or paths."""
    cases = {}
    for row in capture_result["canonical"]:
        case_id = row[0]
        detail = capture_result["details"][case_id]
        audit = detail["audit"]
        region = detail["region"]
        cases[case_id] = {
            "canonical": row,
            "target_slot": 0,
            "target_offset_sectors": audit["region_before"]["target_offset_sectors"],
            "target_sector_count": audit["region_before"]["target_sector_count"],
            "region_other_slots_unchanged": (audit["region_before"]["other_header_entries"]
                                             == audit["region_after_first"]["other_header_entries"]),
            "target_timestamp_changed": (audit["region_before"]["target_timestamp"]
                                         != audit["region_after_first"]["target_timestamp"]),
            "region_file_length_before": audit["region_before"]["file_length"],
            "region_file_length_after": audit["region_after_first"]["file_length"],
            "target_compressed_length": region["target"]["compressed_length"],
            "target_decompressed_length": region["target_decompressed_length"],
            "chunk_level_nbt_length": audit["chunk_level_nbt_length"],
            "native_dropped_player_fields": audit.get("native_dropped_player_fields"),
            "source_last_played": audit["source_last_played"],
            "source_size_on_disk": audit["source_size_on_disk"],
            "first_chunk_allocation_delta": audit["first_chunk_allocation_delta"],
            "second_edit": audit["second_edit"],
        }
    return {
        "jar_sha256": capture_result["jar_sha256"],
        "class_sha256": capture_result["class_sha256"],
        "oracle_source_sha256": capture_result["oracle_source_sha256"],
        "verify_source_sha256": capture_result["verify_source_sha256"],
        "corpus_sha256": capture_result["corpus_sha256"],
        "native_rows_sha256": sha256(rows_text(capture_result["canonical"])),
        "source_manifest": capture_result["source_manifest"],
        "spawn_column": capture_result["spawn_column"],
        "cases": cases,
    }


def load_audit(root=ROOT):
    path = root / AUDIT
    if not path.is_file():
        raise SaveError("committed SAVE-001 audit.json is missing")
    return json.loads(path.read_text())


def check_pins(root, capture_result):
    audit = load_audit(root)
    actual = expected_audit(capture_result)
    if audit != actual:
        for key in sorted(set(audit) | set(actual)):
            if audit.get(key) != actual.get(key):
                raise SaveError(f"live SAVE-001 audit differs from committed pin: {key}")
        raise SaveError("live SAVE-001 audit differs from committed pin")
    native = (root / NATIVE).read_bytes()
    if native != rows_text(capture_result["canonical"]):
        raise SaveError("native canonical rows differ from committed native.tsv")
    return audit


def verify_only(root=ROOT):
    """Static checks without running native code."""
    audit = load_audit(root)
    jar = pinned_jar(root / configuration(root)["client_jar"])
    if audit["class_sha256"] != class_hashes(jar):
        raise SaveError("pinned class hashes differ from the configured JAR")
    if audit["jar_sha256"] != JAR_SHA:
        raise SaveError("pinned JAR hash differs")
    if audit["oracle_source_sha256"] != sha256_file(root / ORACLE):
        raise SaveError("SaveOracle.java changed; re-pin the fixture explicitly")
    if audit["verify_source_sha256"] != sha256_file(root / VERIFY):
        raise SaveError("SaveVerify.java changed; re-pin the fixture explicitly")
    if audit["corpus_sha256"] != sha256_file(root / LIVE):
        raise SaveError("live.tsv changed; re-pin the fixture explicitly")
    native = (root / NATIVE).read_bytes()
    if audit["native_rows_sha256"] != sha256(native):
        raise SaveError("native.tsv hash differs from audit pin")
    cases = parse_corpus((root / LIVE).read_bytes())
    lines = native.decode("utf-8").splitlines()
    if len(lines) != len(cases):
        raise SaveError("native.tsv row count differs from corpus cases")
    for line, case in zip(lines, cases):
        fields = line.split("\t")
        if len(fields) != len(CANON_FIELDS) or fields[0] != case["id"]:
            raise SaveError("native.tsv row schema/order mismatch")
    return audit, native


def run(live=False, write=False, timeout=180, root=ROOT):
    root = Path(root)
    audit = None
    if live:
        artifacts = artifacts_root(root)
        parent = artifacts / "parity/save"
        parent.mkdir(parents=True, exist_ok=True)
        runs = []
        for index in (1, 2):
            directory = Path(tempfile.mkdtemp(prefix=f"corpus-{index}-", dir=parent))
            runs.append(capture(root, directory, timeout=timeout))
        if rows_text(runs[0]["canonical"]) != rows_text(runs[1]["canonical"]):
            raise SaveError("two independent native runs are not canonically identical")
        if runs[0]["class_sha256"] != runs[1]["class_sha256"] or runs[0]["audit"]["jar_sha256"] != runs[1]["audit"]["jar_sha256"]:
            raise SaveError("native runs disagree about the pinned classes")
        audit = expected_audit(runs[0])
        if write:
            (root / NATIVE).write_bytes(rows_text(runs[0]["canonical"]))
            (root / AUDIT).write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    else:
        audit, _ = verify_only(root)
    print(f"PASS: SAVE-001 native corpus; cases={len(audit['cases'])} "
          f"rows_sha256={audit['native_rows_sha256']} classes={len(audit['class_sha256'])}")
    return audit


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="run the pinned native oracle twice")
    parser.add_argument("--write", action="store_true", help="replace native.tsv/audit.json with a live capture")
    parser.add_argument("--timeout", type=float, default=180)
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
