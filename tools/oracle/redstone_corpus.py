#!/usr/bin/env python3
"""Capture/audit bounded Beta 1.7.3 redstone circuits from the pinned client.

Protocol (frozen for REDSTONE-001-C01; Rust probes in A01/A02 must emit the
native stream byte-for-byte):

input.tsv rows: ``case`` (name, seed), ``place`` (x,y,z,id,meta setup),
``tileinv`` (az slots ``slot,id,count,dmg`` or uk tile
``uk,blockId,blockMeta,dir,extending,sticky``), ``step`` (label,time),
``act`` (activate|setblock|setmeta|entity x y z token|tickblock|pump|
pump_force), ``#case_end``.

native.tsv: ``#REDSTONE_NATIVE`` header pinning the client JAR and the 16
class hashes, three provenance lines, then per case the setup rows above,
and per step the act rows, ordered ``event`` rows, ``power`` (s:r per state
cell), ``state`` (id:meta per watched/non-air cell), ``tiles`` (uk/az),
``queue`` (x:y:z:id:due:seq), ``identities``, ``summary``, ``#case_end``
and a ``#totals`` trailer.  State cells are the cumulative watched set
(input place/tileinv/setblock cells plus setblock/tileset event cells)
union non-air cells in x,z=-7..7, y=60..68.
"""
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
ORACLE = ROOT / "tools/oracle/src/RedstoneOracle.java"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_HASHES = {
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "sm": "8aab533178604f8388735bbb00b74bf2afaf2eeb49c98edd6822293e2dc0e903",
    "db": "3b8f2276ad485fe183685621090a5fbe2e1faf23ac51655021fe7596d8acf417",
    "wo": "fb6b2b888537451419659e59f4db5b4c2f0dd7b63a9f7f3ceb78a28e7e69c30f",
    "jq": "3f7ab2c288ea884e9aab49119a85e630d4f7638d45d8a84f0db2d397a3ef3c61",
    "xr": "bcc892e1884051f86d4d53fd3448c74bb0ce286fae025eb379e94230d470ca28",
    "oi": "72ef2ce5d99dd36f5326c7177ba8b01dba585d34a84a978add8908d4890e72c1",
    "bv": "a74a0ec39d7dd2457dd0aac07474a81f9dc6bd216b91bc0b2545a71e1bc0903e",
    "le": "ccddbb67a75c041502940fd5b6ec6d470705b36822877824059c8d245f1da730",
    "xq": "8b01667ccb849354193a77967360d08df120f79fed979dc23efdce6a98fc03cf",
    "az": "9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5",
    "uk": "6a1223b99c74a75255f8569321d1ebcfe841b334bcee2c3f0c6c6e30f10c6269",
    "ut": "ac595f9c5f91e535adcd68dac164adcd0b9fad5b42c32135206580b0e92dcc6f",
    "h": "f2b289075389d12865e889f8ba07e6a929cbe5bca536617bc9c5b750926d268c",
}
CORE_CASES = [
    "wire-line-lever", "wire-weak-through-stone", "torch-inversion",
    "repeater-delay-2-4-8", "button-pulse", "plate-wood-player",
    "plate-stone-mob", "plate-stone-player-rejected", "lever-direct-power",
]
EXTENDED_CASES = [
    "x-torch-burnout", "x-repeater-locked", "x-door-iron-power",
    "x-door-wood-click", "x-piston-push", "x-piston-sticky-pull",
    "x-piston-limit13", "x-piston-obsidian", "x-dispenser-empty",
    "x-dispenser-arrow", "x-wire-slope", "x-wire-support-lost", "x-button-wall",
]
SUITES = {
    "core": (CORE_CASES, ROOT / "tests/fixtures/redstone"),
    "extended": (EXTENDED_CASES, ROOT / "tests/fixtures/redstone_extended"),
}
MAGIC = "#REDSTONE_NATIVE\t1\t"
SETUP = ("#setup\tUnsafe TrackedWorld extends fd; synthetic cl provider; lm(fd,cx,cz) chunks x,z=-1..1 "
         "init via lm.c()+fd.j() drain; watched cells from place/tileinv/setblock/tileset plus "
         "non-air in x,z=-7..7 y=60..68; db.b and sm.b cleared per case; az.b=world Random; no save/disk/gl")
METHODS = ("#methods\tfd.c(IIIII); fd.f/b setblock-on-change; fd.d(IIII) setmeta; fd.e(IIII) rawmeta; "
           "fd.i(IIII) notify; fd.d(IIIII) blockevent; fd.a(gs,IIIII) playevent; fd.e(IIIII) blockfx; "
           "fd.a(DDDStringFF) sound; fd.a(String,DDDDDD) fx; fd.b(sn) spawn-record; "
           "fd.a(III,ow)/fd.p(III) tileset/removetile; fd.b(sn,eq)/fd.a(Class,eq) entityquery; "
           "uu.a activate/tickblock; fd.a(Z) pump; TrackedRandom.next(bits)")
BOUNDS = "#bounds\tplace<=64 steps<=40 events/step<=512 queue<=1005 chunks=-1..1 cells x,z=-7..7 y=60..68"
EVENT_KINDS = ["schedule", "setblock", "setmeta", "rawmeta", "notify", "blockevent",
               "playevent", "blockfx", "sound", "fx", "spawn", "tileset",
               "removetile", "entityquery", "draw"]
CALL_KINDS = ["pump_calls", "activate_calls", "tickblock_calls", "entity_calls"]
TOKENS = {"none", "mob", "player", "any"}
DECIMAL = re.compile(r"-?(?:0|[1-9][0-9]*)\Z")
NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
TOKEN_NAME = re.compile(r"[A-Za-z0-9_.]+\Z")
HEX32 = re.compile(r"[0-9a-f]{8}\Z")
HEX64 = re.compile(r"[0-9a-f]{16}\Z")
MAX_PLACES = 64
MAX_STEPS = 40
MAX_EVENTS = 512
MAX_QUEUE = 1005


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
            continue
        name, value = field.split("=", 1)
        if name in result:
            raise ValueError("duplicate header field")
        result[name] = value
    return result


def _cell(value: str) -> tuple[int, int, int]:
    parts = value.split(",")
    if len(parts) != 3:
        raise ValueError("malformed cell coordinate")
    return (_i32(parts[0]), _i32(parts[1]), _i32(parts[2]))


def _domain(cell: tuple[int, int, int]) -> None:
    x, y, z = cell
    if not (-7 <= x <= 7 and 60 <= y <= 68 and -7 <= z <= 7):
        raise ValueError("cell outside x,z=-7..7 y=60..68 domain")


def _event_domain(x: int, y: int, z: int) -> None:
    if not (-8 <= x <= 8 and 59 <= y <= 69 and -8 <= z <= 8):
        raise ValueError("event cell outside neighbour domain")


def _bits32(value: str) -> None:
    if not HEX32.fullmatch(value):
        raise ValueError("malformed float-bits field")


def _bits64(value: str) -> None:
    if not HEX64.fullmatch(value):
        raise ValueError("malformed double-bits field")


def _slots(value: str) -> list:
    slots = value.split(",")
    if len(slots) != 9:
        raise ValueError("dispenser tile must have 9 slots")
    result = []
    for slot in slots:
        if slot == "-":
            result.append(None)
        else:
            pieces = slot.split(":")
            if len(pieces) != 3:
                raise ValueError("malformed dispenser slot")
            item, count, dmg = (_int(pieces[0]), _int(pieces[1]), _int(pieces[2]))
            if not (0 <= item <= 32000 and 0 <= count <= 64 and 0 <= dmg <= 32767):
                raise ValueError("dispenser slot outside contract")
            result.append((item, count, dmg))
    return result


def _event(parts: list[str], counts: dict, watched: set, query_tokens: list) -> None:
    if len(parts) < 2 or parts[0] != "event":
        raise ValueError("malformed event row")
    kind = parts[1]
    if kind not in EVENT_KINDS:
        raise ValueError("unknown event kind: " + kind)

    def coords3(at: int):
        x, y, z = _i32(parts[at]), _i32(parts[at + 1]), _i32(parts[at + 2])
        _event_domain(x, y, z)
        return (x, y, z)

    if kind == "schedule" and len(parts) == 7:
        coords3(2)
        if not 0 <= _int(parts[5]) <= 255:
            raise ValueError("schedule id outside byte range")
        _i32(parts[6])
    elif kind == "setblock" and len(parts) == 7:
        cell = coords3(2)
        if not 0 <= _int(parts[5]) <= 255 or not 0 <= _int(parts[6]) <= 15:
            raise ValueError("setblock id/meta outside contract")
        watched.add(cell)
    elif kind in ("setmeta", "rawmeta") and len(parts) == 6:
        coords3(2)
        if not 0 <= _int(parts[5]) <= 15:
            raise ValueError("meta outside nibble range")
    elif kind == "notify" and len(parts) == 6:
        coords3(2)
        if not 0 <= _int(parts[5]) <= 255:
            raise ValueError("notify id outside byte range")
    elif kind == "blockevent" and len(parts) == 7:
        coords3(2)
        _i32(parts[5]); _i32(parts[6])
    elif kind == "playevent" and len(parts) == 8:
        if not TOKEN_NAME.fullmatch(parts[2]):
            raise ValueError("malformed playevent player")
        _i32(parts[3]); coords3(4); _i32(parts[7])
    elif kind == "blockfx" and len(parts) == 7:
        _i32(parts[2]); coords3(3); _i32(parts[6])
    elif kind == "sound" and len(parts) == 8:
        if not TOKEN_NAME.fullmatch(parts[2]):
            raise ValueError("malformed sound name")
        for value in parts[3:6]:
            _bits64(value)
        _bits32(parts[6]); _bits32(parts[7])
    elif kind == "fx" and len(parts) == 9:
        if not TOKEN_NAME.fullmatch(parts[2]):
            raise ValueError("malformed fx name")
        for value in parts[3:9]:
            _bits64(value)
    elif kind == "spawn":
        if not TOKEN_NAME.fullmatch(parts[2]):
            raise ValueError("malformed spawn class")
        if len(parts) not in (6, 9):
            raise ValueError("malformed spawn row")
        for value in parts[3:6]:
            _bits64(value)
        if parts[2] == "hl":
            if len(parts) != 9:
                raise ValueError("hl spawn must carry its item stack")
            if not (0 <= _int(parts[6]) <= 32000 and _int(parts[7]) >= 0 and _int(parts[8]) >= 0):
                raise ValueError("spawn item outside contract")
        elif len(parts) != 6:
            raise ValueError("non-item spawn row has extra fields")
    elif kind == "tileset":
        if parts[5] == "uk":
            if len(parts) != 13:
                raise ValueError("malformed uk tileset")
            cell = coords3(2)
            _domain(cell)
            if not 0 <= _int(parts[6]) <= 255 or not 0 <= _int(parts[7]) <= 15 or not 0 <= _int(parts[8]) <= 5:
                raise ValueError("uk tileset outside contract")
            if parts[9] not in {"0", "1"} or parts[10] not in {"0", "1"}:
                raise ValueError("uk flags outside contract")
            _bits32(parts[11]); _bits32(parts[12])
            watched.add(cell)
        elif parts[5] == "az":
            if len(parts) != 7:
                raise ValueError("malformed az tileset")
            cell = coords3(2)
            _domain(cell)
            _slots(parts[6])
            watched.add(cell)
        else:
            raise ValueError("unknown tileset class")
    elif kind == "removetile" and len(parts) == 6:
        cell = coords3(2)
        _domain(cell)
        if not TOKEN_NAME.fullmatch(parts[5]):
            raise ValueError("malformed removetile class")
    elif kind == "entityquery" and len(parts) == 12:
        if parts[2] not in {"b", "a"} or not TOKEN_NAME.fullmatch(parts[3]):
            raise ValueError("malformed entityquery")
        if parts[4] not in TOKENS:
            raise ValueError("entityquery token outside contract")
        if parts[5] not in {"0", "1"}:
            raise ValueError("entityquery count outside contract")
        for value in parts[6:12]:
            _bits64(value)
        tokens_match = parts[4]
        query_tokens.append(tokens_match)
    elif kind == "draw" and len(parts) == 4:
        bits, value = _int(parts[2]), _i32(parts[3])
        if not 1 <= bits <= 32:
            raise ValueError("draw bits outside contract")
    else:
        raise ValueError("unknown or malformed event kind: " + kind)
    counts[kind] += 1


def _parse_power(value: str) -> dict:
    result = {}
    if not value:
        return result
    for entry in value.split(";"):
        cell_text, sep, flags = entry.partition("=")
        if not sep or cell_text in result:
            raise ValueError("malformed or duplicate power cell")
        cell = _cell(cell_text)
        _domain(cell)
        pair = flags.split(":")
        if len(pair) != 2 or pair[0] not in {"0", "1"} or pair[1] not in {"0", "1"}:
            raise ValueError("malformed power flags")
        result[cell] = (int(pair[0]), int(pair[1]))
    if list(result) != sorted(result):
        raise ValueError("power cells are not sorted")
    return result


def _parse_state(value: str) -> dict:
    result = {}
    if not value:
        return result
    for entry in value.split(";"):
        cell_text, sep, block = entry.partition("=")
        if not sep or cell_text in result:
            raise ValueError("malformed or duplicate state cell")
        cell = _cell(cell_text)
        _domain(cell)
        pieces = block.split(":")
        if len(pieces) != 2:
            raise ValueError("malformed state block")
        block_id, meta = _int(pieces[0]), _int(pieces[1])
        if not 0 <= block_id <= 255 or not 0 <= meta <= 15:
            raise ValueError("state id/meta outside contract")
        result[cell] = (block_id, meta)
    if list(result) != sorted(result):
        raise ValueError("state cells are not sorted")
    return result


def _parse_tiles(value: str) -> dict:
    result = {}
    if not value:
        return result
    for entry in value.split(";"):
        head, sep, rest = entry.partition(":")
        if not sep or head in result:
            raise ValueError("malformed or duplicate tile entry")
        cell = _cell(head)
        _domain(cell)
        if rest.startswith("uk:"):
            pieces = rest[3:].split(":")
            if len(pieces) != 7:
                raise ValueError("malformed uk tile entry")
            block_id, meta, direction = _int(pieces[0]), _int(pieces[1]), _int(pieces[2])
            if not 0 <= block_id <= 255 or not 0 <= meta <= 15 or not 0 <= direction <= 5:
                raise ValueError("uk tile outside contract")
            if pieces[3] not in {"0", "1"} or pieces[4] not in {"0", "1"}:
                raise ValueError("uk tile flags outside contract")
            _bits32(pieces[5]); _bits32(pieces[6])
            result[cell] = ("uk", (block_id, meta, direction, int(pieces[3]), int(pieces[4]), pieces[5], pieces[6]))
        elif rest.startswith("az:"):
            result[cell] = ("az", _slots(rest[3:]))
        else:
            raise ValueError("unknown tile class in tiles row")
    if list(result) != sorted(result):
        raise ValueError("tile entries are not sorted")
    return result


def _parse_queue(value: str) -> list:
    if not value:
        return []
    entries = []
    for piece in value.split(","):
        parts = tuple(_i64(item) for item in piece.split(":"))
        if len(parts) != 6:
            raise ValueError("malformed queue entry")
        _domain((parts[0], parts[1], parts[2]))
        if not 0 <= parts[3] <= 255 or parts[5] < 0:
            raise ValueError("queue entry outside contract")
        entries.append(parts)
    if len(entries) > MAX_QUEUE:
        raise ValueError("pending queue exceeds 1005 entries")
    if entries != sorted(entries, key=lambda entry: (entry[4], entry[5])):
        raise ValueError("queue is not ordered by (due, sequence)")
    return entries


def _parse_identities(value: str) -> list:
    if not value:
        return []
    rows = []
    for piece in value.split(";"):
        parts = tuple(_i64(item) for item in piece.split(":"))
        if len(parts) != 4:
            raise ValueError("malformed identity entry")
        rows.append(parts)
    if rows != sorted(set(rows)):
        raise ValueError("identity set is not strictly sorted/unique")
    return rows


def parse_native(raw: bytes, expected_cases: list[str] | None = None) -> dict:
    expected = CORE_CASES if expected_cases is None else expected_cases
    try:
        lines = raw.decode("ascii", errors="strict").splitlines()
    except UnicodeDecodeError as error:
        raise ValueError("native redstone capture is not ASCII") from error
    if len(lines) < 5 or not lines[0].startswith(MAGIC):
        raise ValueError("native redstone header missing")
    header = _fields(lines[0], MAGIC)
    if header != {"jar": JAR_SHA, **CLASS_HASHES}:
        raise ValueError("pinned Beta client or redstone classes changed")
    if lines[1:4] != [SETUP, METHODS, BOUNDS]:
        raise ValueError("synthetic setup, method provenance or bounds changed")

    cursor = 4
    cases, input_rows = [], []
    counts = {kind: 0 for kind in EVENT_KINDS}
    call_counts = {kind: 0 for kind in CALL_KINDS}
    step_total = 0
    while cursor < len(lines):
        line = lines[cursor]
        if line.startswith("#totals\t"):
            break
        if not line.startswith("case\t"):
            raise ValueError("expected case at line %d" % (cursor + 1))
        parts = line.split("\t")
        if len(parts) != 3 or not NAME.fullmatch(parts[1]):
            raise ValueError("malformed case header")
        name = parts[1]
        attrs = _fields("\t" + parts[2], "\t")
        if set(attrs) != {"seed"}:
            raise ValueError("case metadata fields changed")
        seed = _i64(attrs["seed"])
        if name in {case["name"] for case in cases}:
            raise ValueError("duplicate redstone case")
        input_rows.append(line)
        cursor += 1

        places = []
        watched = set()
        while cursor < len(lines) and lines[cursor].startswith("place\t"):
            fields = lines[cursor].split("\t")
            if len(fields) != 6:
                raise ValueError("malformed place row")
            cell = (_i32(fields[1]), _i32(fields[2]), _i32(fields[3]))
            _domain(cell)
            block_id, meta = _int(fields[4]), _int(fields[5])
            if not 0 <= block_id <= 255 or not 0 <= meta <= 15:
                raise ValueError("place id/meta outside contract")
            places.append((cell, block_id, meta))
            watched.add(cell)
            input_rows.append(lines[cursor])
            cursor += 1
        if len(places) > MAX_PLACES:
            raise ValueError("case exceeds 64 places")
        if not places:
            raise ValueError("case without places")

        tileinvs = []
        while cursor < len(lines) and lines[cursor].startswith("tileinv\t"):
            fields = lines[cursor].split("\t")
            cell = (_i32(fields[1]), _i32(fields[2]), _i32(fields[3]))
            _domain(cell)
            if len(fields) == 8 and fields[4] != "uk":
                slot, item, count, dmg = (_int(fields[4]), _int(fields[5]),
                                          _int(fields[6]), _int(fields[7]))
                if not 0 <= slot <= 8 or not 0 <= item <= 32000 or not 1 <= count <= 64 or not 0 <= dmg <= 32767:
                    raise ValueError("tileinv az slot outside contract")
                tileinvs.append(("az", cell, (slot, item, count, dmg)))
            elif len(fields) == 10 and fields[4] == "uk":
                block_id, meta, direction = _int(fields[5]), _int(fields[6]), _int(fields[7])
                if (not 0 <= block_id <= 255 or not 0 <= meta <= 15 or not 0 <= direction <= 5
                        or fields[8] not in {"0", "1"} or fields[9] not in {"0", "1"}):
                    raise ValueError("tileinv uk outside contract")
                tileinvs.append(("uk", cell, (block_id, meta, direction,
                                              int(fields[8]), int(fields[9]))))
            else:
                raise ValueError("malformed tileinv row")
            watched.add(cell)
            input_rows.append(lines[cursor])
            cursor += 1

        token = "none"
        prev_time = None
        case_steps = []
        labels = set()
        while cursor < len(lines) and lines[cursor].startswith("step\t"):
            step_parts = lines[cursor].split("\t")
            if len(step_parts) != 3 or not NAME.fullmatch(step_parts[1]):
                raise ValueError("malformed step header")
            label = step_parts[1]
            if label in labels:
                raise ValueError("duplicate step label")
            labels.add(label)
            time_attrs = _fields("\t" + step_parts[2], "\t")
            if set(time_attrs) != {"time"}:
                raise ValueError("step metadata fields changed")
            time = _i64(time_attrs["time"])
            if prev_time is not None and time < prev_time:
                raise ValueError("step time goes backwards")
            prev_time = time
            input_rows.append(lines[cursor])
            cursor += 1

            acts = []
            step_counts = {kind: 0 for kind in EVENT_KINDS}
            query_tokens = []
            while cursor < len(lines) and lines[cursor].startswith("act\t"):
                fields = lines[cursor].split("\t")
                kind = fields[1] if len(fields) > 1 else ""
                if kind in ("activate", "tickblock") and len(fields) == 5:
                    cell = (_i32(fields[2]), _i32(fields[3]), _i32(fields[4]))
                    _domain(cell)
                    call_counts[kind + "_calls"] += 1
                    acts.append(tuple(fields))
                elif kind == "setblock" and len(fields) == 7:
                    cell = (_i32(fields[2]), _i32(fields[3]), _i32(fields[4]))
                    _domain(cell)
                    if not 0 <= _int(fields[5]) <= 255 or not 0 <= _int(fields[6]) <= 15:
                        raise ValueError("setblock act id/meta outside contract")
                    watched.add(cell)
                    acts.append(tuple(fields))
                elif kind == "setmeta" and len(fields) == 6:
                    cell = (_i32(fields[2]), _i32(fields[3]), _i32(fields[4]))
                    _domain(cell)
                    if not 0 <= _int(fields[5]) <= 15:
                        raise ValueError("setmeta act meta outside contract")
                    acts.append(tuple(fields))
                elif kind == "entity" and len(fields) == 6:
                    cell = (_i32(fields[2]), _i32(fields[3]), _i32(fields[4]))
                    _domain(cell)
                    if fields[5] not in TOKENS:
                        raise ValueError("entity act token outside contract")
                    token = fields[5]
                    call_counts["entity_calls"] += 1
                    acts.append(tuple(fields))
                elif kind in ("pump", "pump_force") and len(fields) == 2:
                    call_counts["pump_calls"] += 1
                    acts.append(tuple(fields))
                else:
                    raise ValueError("malformed or unknown act row")
                input_rows.append(lines[cursor])
                cursor += 1

            event_total_step = 0
            while cursor < len(lines) and lines[cursor].startswith("event\t"):
                _event(lines[cursor].split("\t"), step_counts, watched, query_tokens)
                event_total_step += 1
                cursor += 1
            if event_total_step > MAX_EVENTS:
                raise ValueError("step exceeds 512 events")
            for kind, value in step_counts.items():
                counts[kind] += value

            def take(prefix: str) -> str:
                nonlocal cursor
                if cursor >= len(lines) or not lines[cursor].startswith(prefix):
                    raise ValueError(prefix.strip() + " snapshot missing in %s/%s near line %d"
                                     % (name, label, cursor + 1))
                value = lines[cursor].split("\t", 1)[1] if "\t" in lines[cursor] else ""
                cursor += 1
                return value

            power = _parse_power(take("power\t"))
            state = _parse_state(take("state\t"))
            tiles = _parse_tiles(take("tiles\t"))
            queue = _parse_queue(take("queue\t"))
            identities = _parse_identities(take("identities\t"))
            if list(power) != list(state):
                raise ValueError("power/state cell sets disagree")
            missing = watched - set(state)
            if missing:
                raise ValueError("watched cells missing from state: %r" % (sorted(missing)[:2],))
            for cell in set(state) - watched:
                if state[cell][0] == 0:
                    raise ValueError("unwatched air cell in state")
            if not set(tiles) <= set(state):
                raise ValueError("tile cell outside state snapshot")
            if {(e[0], e[1], e[2], e[3]) for e in queue} != set(identities):
                raise ValueError("queue/identity sets disagree")

            if cursor >= len(lines) or not lines[cursor].startswith("summary\t"):
                raise ValueError("summary missing")
            summary = _fields("\t" + "\t".join(lines[cursor].split("\t")[1:]), "\t")
            if set(summary) != {"time", "remaining", "qy_f", "e_size", "f_size", "draws", "token"}:
                raise ValueError("summary fields changed")
            qy_f = _i64(summary["qy_f"])
            e_size = _int(summary["e_size"])
            f_size = _int(summary["f_size"])
            draws = _int(summary["draws"])
            if _i64(summary["time"]) != time:
                raise ValueError("summary time does not match step time")
            if summary["remaining"] not in {"0", "1"} or (summary["remaining"] == "1") != (e_size > 0):
                raise ValueError("remaining does not match queue size")
            if e_size != len(queue) or f_size != len(identities):
                raise ValueError("summary sizes do not match snapshots")
            if draws != step_counts["draw"]:
                raise ValueError("summary draw count does not match draw events")
            if summary["token"] != token:
                raise ValueError("summary token does not match entity acts")
            if any(entry[5] >= qy_f for entry in queue):
                raise ValueError("queue sequence not below qy.f")
            if any(tok != token for tok in query_tokens):
                raise ValueError("entityquery token does not match step token")
            cursor += 1
            step_total += 1
            case_steps.append({
                "label": label, "time": time, "acts": acts,
                "events": dict(step_counts), "event_rows": event_total_step,
                "power": power, "state": state, "tiles": tiles,
                "queue": queue, "identities": identities,
                "summary": {**summary, "time": time, "qy_f": qy_f,
                            "e_size": e_size, "f_size": f_size, "draws": draws},
            })
        if not case_steps:
            raise ValueError("case without steps")
        if len(case_steps) > MAX_STEPS:
            raise ValueError("case exceeds 40 steps")
        if cursor >= len(lines) or lines[cursor] != "#case_end\t" + name:
            raise ValueError("case terminator missing or mismatched for " + name)
        input_rows.append(lines[cursor])
        cursor += 1

        initial = {}
        for cell, block_id, meta in places:
            initial[cell] = (block_id, meta)
        nonzero = False
        for step in case_steps:
            if any(step["power"][cell] != (0, 0) for cell in step["power"]):
                nonzero = True
            if any(cell in step["state"] and step["state"][cell] != value
                   for cell, value in initial.items()):
                nonzero = True
        if not nonzero:
            raise ValueError("case %s shows no nonzero power/state effect" % name)
        cases.append({"name": name, "seed": seed, "places": places,
                      "tileinvs": tileinvs, "steps": case_steps})

    if cursor >= len(lines) or not lines[cursor].startswith("#totals\t"):
        raise ValueError("totals trailer missing")
    total_fields = {}
    for token in lines[cursor].split("\t", 1)[1].split(";"):
        key, sep, value = token.partition("=")
        if not sep or key in total_fields:
            raise ValueError("malformed totals token")
        total_fields[key] = _int(value)
    cursor += 1
    if cursor != len(lines):
        raise ValueError("trailing native redstone rows")
    if [case["name"] for case in cases] != expected:
        raise ValueError("native redstone matrix is incomplete or out of order")
    allowed = set(EVENT_KINDS) | set(CALL_KINDS)
    if set(total_fields) - allowed:
        raise ValueError("unknown totals keys")
    for kind in EVENT_KINDS:
        if total_fields.get(kind, 0) != counts[kind]:
            raise ValueError("totals event count does not match events: " + kind)
    for kind in CALL_KINDS:
        if total_fields.get(kind, 0) != call_counts[kind]:
            raise ValueError("totals call count does not match acts: " + kind)
    return {
        "cases": cases,
        "case_count": len(cases),
        "step_count": step_total,
        "event_count": sum(counts.values()),
        "counts_by_kind": counts,
        "call_counts": call_counts,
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


def one_live(jar: Path, suite: str, run_dir: Path) -> bytes:
    classes = run_dir / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
         "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, timeout=120)
    if compiled.returncode:
        raise RuntimeError(compiled.stderr.decode(errors="replace")[-3000:])
    command = ["java", "-XX:-UsePerfData", "-Xmx512m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "RedstoneOracle", str(jar), suite]
    result = subprocess.run(command, capture_output=True, timeout=300)
    if result.returncode or result.stderr:
        raise RuntimeError("native redstone oracle failed/noisy: "
                           + result.stderr.decode(errors="replace")[-3000:])
    parse_native(result.stdout, SUITES[suite][0])
    return result.stdout


def fixture_check(suite: str = "core", raw_override: bytes | None = None,
                   input_override: bytes | None = None) -> dict:
    cases, fixtures = SUITES[suite]
    raw = (fixtures / "native.tsv").read_bytes() if raw_override is None else raw_override
    result = parse_native(raw, cases)
    audit = json.loads((fixtures / "audit.json").read_text(encoding="utf-8"))
    if audit.get("suite") != suite:
        raise ValueError("redstone audit suite mismatch")
    if audit.get("native_sha256") != digest(raw) or audit.get("jar_sha256") != JAR_SHA:
        raise ValueError("redstone audit does not bind frozen native bytes and client JAR")
    if audit.get("class_sha256") != CLASS_HASHES:
        raise ValueError("redstone audit class hashes differ from pins")
    if audit.get("oracle_source_sha256") != digest(ORACLE.read_bytes()):
        raise ValueError("redstone audit does not bind the Java adapter source")
    input_bytes = (fixtures / "input.tsv").read_bytes() if input_override is None else input_override
    if input_bytes != ("\n".join(result["input_rows"]) + "\n").encode("ascii"):
        raise ValueError("redstone input file differs from the native setup matrix")
    if audit.get("input_sha256") != result["input_sha256"]:
        raise ValueError("redstone input hash does not match the native setup matrix")
    for key in ("case_count", "step_count", "event_count"):
        if audit.get(key) != result[key]:
            raise ValueError("redstone audit count differs: " + key)
    if audit.get("counts_by_kind") != result["counts_by_kind"]:
        raise ValueError("redstone audit event-kind counts differ")
    if audit.get("captures") != 2 or audit.get("repeat_identical") is not True:
        raise ValueError("redstone audit does not prove two identical captures")
    if audit.get("save_access") is not False:
        raise ValueError("redstone audit claims save access")
    result["suite"] = suite
    return result


def verify_live(suite: str, write: bool = False) -> dict:
    cases, fixtures = SUITES[suite]
    if not all(shutil.which(name) for name in ("javac", "java")):
        raise RuntimeError("live redstone capture requires javac and java")
    jar = configured_jar()
    if digest(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured original client JAR hash mismatch")
    with tempfile.TemporaryDirectory(prefix="redstone-native-") as temporary:
        temp = Path(temporary)
        first = one_live(jar, suite, temp / "first")
        second = one_live(jar, suite, temp / "second")
    if first != second:
        raise AssertionError("independent native redstone captures differ")
    if digest(jar.read_bytes()) != JAR_SHA:
        raise AssertionError("original client JAR changed during native capture")
    result = parse_native(first, cases)
    audit = {key: result[key] for key in ("case_count", "step_count", "event_count",
                                          "counts_by_kind", "input_sha256",
                                          "native_sha256", "repeatable")}
    audit.update({"schema_version": 1, "suite": suite, "jar_sha256": JAR_SHA,
                  "class_sha256": CLASS_HASHES,
                  "oracle_source_sha256": digest(ORACLE.read_bytes()),
                  "captures": 2, "repeat_identical": True, "save_access": False,
                  "totals": result["totals"]})
    if write:
        fixtures.mkdir(parents=True, exist_ok=True)
        (fixtures / "input.tsv").write_text("\n".join(result["input_rows"]) + "\n", encoding="ascii")
        (fixtures / "native.tsv").write_bytes(first)
        (fixtures / "audit.json").write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n",
                                              encoding="utf-8")
    elif first != (fixtures / "native.tsv").read_bytes():
        raise AssertionError("live redstone output differs from committed fixture")
    return audit


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true",
                        help="run the pinned original client in isolated memory worlds twice")
    parser.add_argument("--write", action="store_true",
                        help="freeze fixtures after two independent identical captures")
    parser.add_argument("--suite", choices=("core", "extended", "all"), default="all")
    args = parser.parse_args()
    if args.write and not args.live:
        parser.error("--write requires --live")
    suites = ("core", "extended") if args.suite == "all" else (args.suite,)
    output = {}
    for suite in suites:
        if args.live:
            output[suite] = verify_live(suite, write=args.write)
        else:
            result = fixture_check(suite)
            output[suite] = {key: value for key, value in result.items()
                             if key not in ("cases", "input_rows")}
    print(json.dumps(output, indent=2))
