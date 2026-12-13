#!/usr/bin/env python3
"""SURVIVAL-001-C02 native death/respawn corpus: strict TSV parsing and pinned fixtures.

The reference is the original Beta 1.7.3 client JAR observed through
DeathRespawnOracle. Nothing here re-implements a damage, death, drop or respawn
formula; the fixture is the native output and every consumer must reproduce it
exactly.
"""

import argparse
import base64
from collections import namedtuple
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src/DeathRespawnOracle.java"
STUB = ROOT / "tools/oracle/game_over_stub/org/lwjgl/LWJGLException.java"
FIXTURE = ROOT / "tests/fixtures/death_respawn"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
INPUT_SHA256 = "b3fdfe3ce02cd00bb4d3556712b08c626509d5e87e0686ad03aaed4caf54fd50"

# Same order and identity as DeathRespawnOracle.CLASSES.
CLASS_NAMES = (
    "ls", "gs", "dc", "ch", "ke", "net.minecraft.client.Minecraft", "fd", "sn", "ix",
    "iz", "gm", "uu", "jl", "hl", "dw", "br", "ud", "qq", "du", "xa", "cl", "eq", "ob",
)

INPUT_HEADER = (
    "case\tscenario\thealth\tmax_health\thurt_resistant\tlast_damage\thurt_time"
    "\tattack_time\tdeath_time\tamount\tarmor\tmain\tcursor\tticks\tkeep_bed"
    "\tdimension\tbed\tbed_block"
)
OUTPUT_PREFIX = "#DEATH_RESPAWN_NATIVE 1 " + JAR_SHA
OUTPUT_HEADER = "case\tseq\tkind\tpayload"

MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
IDENT = re.compile(r"[A-Za-z0-9_$]+")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
STACK = re.compile(r"[0-9]+,[0-9]+,[0-9]+")
HEX8 = re.compile(r"[0-9a-f]{8}")
HEX16 = re.compile(r"[0-9a-f]{16}")
SHA = re.compile(r"[0-9a-f]{64}")
SCENARIOS = ("damage", "timers", "drop", "equipment", "respawn", "screen", "screen_arg", "button")
MAX_TICKS = 200
# The real Minecraft.a(ZI) private loading loop is 17x17 cells.
RESPAWN_LOAD_CELLS = 17 * 17

Case = namedtuple("Case", (
    "id", "scenario", "health", "max_health", "hurt_resistant", "last_damage",
    "hurt_time", "attack_time", "death_time", "amount", "armor", "main", "cursor",
    "ticks", "keep_bed", "dimension", "bed", "bed_block",
))

CASES = (
    ("dmg_plain_1", "damage", 20, 20, 0, 0, 0, 0, 0, 1, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_health_1_amount_0", "damage", 1, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_zero_health", "damage", 0, 20, 0, 0, 0, 0, 0, 5, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_armor_full", "damage", 20, 20, 0, 0, 0, 0, 0, 10, "306,1,0;307,1,0;308,1,0;309,1,0", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_armor_break", "damage", 20, 20, 0, 0, 0, 0, 0, 5, "306,1,131;307,1,0;308,1,0;309,1,0", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_armor_absorb", "damage", 20, 20, 0, 0, 0, 0, 0, 1, "310,1,0;311,1,0;312,1,0;313,1,0", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_lethal", "damage", 1, 20, 0, 0, 0, 0, 0, 1, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_lethal_ticks", "damage", 1, 20, 0, 0, 0, 0, 0, 1, "-", "0:1:1:0;5:267:1:10", "263,5,0", 22, 0, 0, "-", 0),
    ("dmg_lethal_armored", "damage", 1, 20, 0, 0, 0, 0, 0, 25, "306,1,0;307,1,0;308,1,0;309,1,0", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_cooldown_reject", "damage", 20, 20, 11, 5, 0, 0, 0, 3, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_cooldown_apply", "damage", 20, 20, 11, 5, 0, 0, 0, 8, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_cooldown_boundary", "damage", 20, 20, 10, 5, 0, 0, 0, 8, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_negative", "damage", 10, 20, 0, 0, 0, 0, 0, -3, "-", "-", "-", 0, 0, 0, "-", 0),
    ("dmg_hurt_time", "damage", 20, 20, 0, 0, 5, 7, 0, 2, "-", "-", "-", 1, 0, 0, "-", 0),
    ("timers_alive_decay", "timers", 10, 20, 3, 0, 4, 5, 0, 0, "-", "-", "-", 3, 0, 0, "-", 0),
    ("timers_death_0_22", "timers", 0, 20, 5, 0, 5, 5, 0, 0, "-", "-", "-", 22, 0, 0, "-", 0),
    ("timers_death_resume", "timers", 0, 20, 0, 0, 0, 0, 19, 0, "-", "-", "-", 3, 0, 0, "-", 0),
    ("timers_death_drops", "timers", 0, 20, 0, 0, 0, 0, 20, 0, "306,1,131;-;-;-", "0:1:1:0;5:267:1:10", "263,5,0", 1, 0, 0, "-", 0),
    ("drop_inventory", "drop", 0, 20, 0, 0, 0, 0, 19, 0, "306,1,131;-;-;-", "0:1:1:0;5:267:1:10;35:4:64:0", "263,5,0", 0, 0, 0, "-", 0),
    ("equipment_cursor", "equipment", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "263,5,0", 0, 0, 0, "-", 0),
    ("respawn_nobed", "respawn", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
    ("respawn_bed_valid", "respawn", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "4,64,4", 1),
    ("respawn_bed_invalid", "respawn", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "4,64,4", 0),
    ("respawn_keep_bed", "respawn", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 1, 0, "4,64,4", 1),
    ("respawn_dimension", "respawn", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, -1, "-", 0),
    ("screen_dead", "screen", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
    ("screen_alive", "screen", 20, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
    ("screen_argument", "screen_arg", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
    ("button_respawn", "button", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "4,64,4", 1),
    ("button_respawn_nobed", "button", 0, 20, 0, 0, 0, 0, 0, 0, "-", "-", "-", 0, 0, 0, "-", 0),
)


class DeathRespawnError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def input_bytes():
    rows = [INPUT_HEADER]
    for case in CASES:
        rows.append("\t".join(str(value) for value in case))
    return ("\n".join(rows) + "\n").encode("ascii")


def pinned_jar(path):
    path = Path(path).resolve()
    if not path.is_file() or sha256(path.read_bytes()) != JAR_SHA:
        raise DeathRespawnError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name.replace(".", "/") + ".class"))
                    for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise DeathRespawnError("cannot verify pinned JAR class entries: %s" % exc) from exc


def decimal(text, lo, hi, context):
    if not DECIMAL.fullmatch(text):
        raise DeathRespawnError("%s: noncanonical decimal %r" % (context, text[:40]))
    value = int(text)
    if not lo <= value <= hi:
        raise DeathRespawnError("%s: decimal outside domain %r" % (context, text[:40]))
    return value


def lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise DeathRespawnError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise DeathRespawnError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise DeathRespawnError(label + " requires final LF")
    if "\r" in text:
        raise DeathRespawnError(label + " must use LF endings")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise DeathRespawnError(label + " exceeds 100000 rows")
    return rows


def parse_stack(text, context):
    if text == "-":
        return None
    if not STACK.fullmatch(text):
        raise DeathRespawnError(context + ": malformed stack")
    parts = [int(part) for part in text.split(",")]
    if not 0 <= parts[0] <= 31999 or not 1 <= parts[1] <= 64 or parts[2] < 0:
        raise DeathRespawnError(context + ": stack outside native domain")
    return tuple(parts)


def parse_armor(text, context):
    if text == "-":
        return (None, None, None, None)
    parts = text.split(";")
    if len(parts) != 4:
        raise DeathRespawnError(context + ": armor must be '-' or four slots")
    return tuple(parse_stack(part, context) for part in parts)


def parse_main(text, context):
    if text == "-":
        return ()
    rows = []
    seen = set()
    for part in text.split(";"):
        fields = part.split(":")
        if len(fields) != 4:
            raise DeathRespawnError(context + ": main entry must be slot:id:count:damage")
        slot = decimal(fields[0], 0, 35, context)
        if slot in seen:
            raise DeathRespawnError(context + ": duplicate main slot")
        seen.add(slot)
        item = parse_stack(",".join(fields[1:]), context)
        rows.append((slot,) + item)
    return tuple(rows)


def parse_input(data):
    rows = lines(data, "death/respawn input")
    if not rows or rows[0] != INPUT_HEADER:
        raise DeathRespawnError("death/respawn input header mismatch")
    cases = []
    seen = set()
    for number, row in enumerate(rows[1:], 2):
        parts = row.split("\t")
        context = "input row %d" % number
        if len(parts) != 18:
            raise DeathRespawnError(context + ": wrong column count")
        if not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise DeathRespawnError(context + ": invalid ID or duplicate")
        seen.add(parts[0])
        if parts[1] not in SCENARIOS:
            raise DeathRespawnError(context + ": unknown scenario")
        bed = None
        if parts[16] != "-":
            coordinates = parts[16].split(",")
            if len(coordinates) != 3:
                raise DeathRespawnError(context + ": bed must be '-' or x,y,z")
            bed = (decimal(coordinates[0], -30000000, 30000000, context),
                   decimal(coordinates[1], 0, 255, context),
                   decimal(coordinates[2], -30000000, 30000000, context))
        case = Case(
            parts[0], parts[1],
            decimal(parts[2], -100, 100, context),
            decimal(parts[3], 1, 100, context),
            decimal(parts[4], 0, 1000, context),
            decimal(parts[5], -100, 100, context),
            decimal(parts[6], 0, 1000, context),
            decimal(parts[7], 0, 1000, context),
            decimal(parts[8], 0, 10000, context),
            decimal(parts[9], -100, 100, context),
            parse_armor(parts[10], context),
            parse_main(parts[11], context),
            parse_stack(parts[12], context),
            decimal(parts[13], 0, MAX_TICKS, context),
            decimal(parts[14], 0, 1, context),
            decimal(parts[15], -1, 1, context),
            bed,
            decimal(parts[17], 0, 1, context),
        )
        if case.health > case.max_health:
            raise DeathRespawnError(context + ": health exceeds max_health")
        if case.scenario not in ("respawn", "button"):
            if (case.keep_bed, case.dimension, case.bed, case.bed_block) != (0, 0, None, 0):
                raise DeathRespawnError(context + ": bed respawn fields are only valid for respawn/button")
        if case.scenario == "button" and (case.keep_bed != 0 or case.dimension != 0):
            raise DeathRespawnError(context + ": button respawn is fixed at keep_bed=0, dimension=0")
        if case.scenario != "damage" and case.amount != 0:
            raise DeathRespawnError(context + ": amount is only valid for damage")
        if case.scenario not in ("damage", "timers") and case.ticks != 0:
            raise DeathRespawnError(context + ": ticks are only valid for damage/timers")
        cases.append(case)
    if not cases:
        raise DeathRespawnError("death/respawn input contains no cases")
    return cases


# --------------------------------------------------------------------- native TSV

def _fields(payload, context):
    if payload == "-":
        return []
    fields = []
    for part in payload.split(";"):
        if "=" not in part:
            raise DeathRespawnError(context + ": malformed payload field")
        key, value = part.split("=", 1)
        if not key or key in [name for name, _ in fields]:
            raise DeathRespawnError(context + ": duplicate/empty payload key")
        fields.append((key, value))
    return fields


def _int(value, context):
    return decimal(value, -(1 << 31), (1 << 31) - 1, context)


def _nonneg(value, context):
    return decimal(value, 0, (1 << 31) - 1, context)


def _coord(value, context):
    return decimal(value, -(1 << 31), (1 << 31) - 1, context)


def _bool(value, context):
    if value not in ("0", "1"):
        raise DeathRespawnError(context + ": expected 0/1")
    return int(value)


def _hex(value, size, context):
    pattern = HEX8 if size == 8 else HEX16
    if not pattern.fullmatch(value):
        raise DeathRespawnError(context + ": expected %d lowercase hex digits" % size)
    return value


def _stack(value, context):
    return parse_stack(value, context)


def _armor(value, context):
    parts = value.split("|")
    if len(parts) != 4:
        raise DeathRespawnError(context + ": armor must have four slots")
    for part in parts:
        if part == "-":
            continue
        fields = part.split(":")
        if len(fields) != 3:
            raise DeathRespawnError(context + ": malformed armor entry")
        parse_stack(",".join(fields), context)
    return value


def _inv(value, context):
    if value == "-":
        return value
    previous = -1
    for entry in value.split("|"):
        fields = entry.split(":")
        if len(fields) != 4:
            raise DeathRespawnError(context + ": malformed inventory entry")
        slot = decimal(fields[0], 0, 35, context)
        if slot <= previous:
            raise DeathRespawnError(context + ": inventory slots must ascend")
        previous = slot
        parse_stack(",".join(fields[1:]), context)
    return value


def _bed(value, context):
    if value == "-":
        return None
    return tuple(_int(part, context) for part in value.split(","))


def _class(value, context):
    if value != "null" and not IDENT.fullmatch(value):
        raise DeathRespawnError(context + ": malformed class name")
    return value


def _role(value, context):
    return _class(value, context)


def _text(value, context):
    if not value or len(value) > 200 or any(ord(ch) < 32 or ord(ch) > 126 or ch in "=;" for ch in value):
        raise DeathRespawnError(context + ": malformed text")
    return value


def _buttons(value, context):
    if value == "-":
        return value
    for entry in value.split("|"):
        parts = entry.split(":")
        if len(parts) != 3:
            raise DeathRespawnError(context + ": malformed button entry")
        _nonneg(parts[0], context)
        _text(parts[1], context)
        if parts[2] not in ("true", "false"):
            raise DeathRespawnError(context + ": malformed button enabled flag")
    return value


def _enum(*allowed):
    def check(value, context):
        if value not in allowed:
            raise DeathRespawnError(context + ": value outside " + ",".join(allowed))
        return value
    return check


SPECS = {
    "damage_begin": (("amount", _int), ("Y", _int), ("by", _int), ("au", _int), ("ad", _int), ("ah", _bool)),
    "damage_end": (("result", _bool), ("Y", _int), ("by", _int), ("au", _int), ("ad", _int), ("ah", _bool), ("be", _bool), ("Z", _int)),
    "armor_begin": (("amount", _int), ("Y", _int), ("bO", _int), ("points", _nonneg), ("armor", _armor)),
    "armor_end": (("Y", _int), ("bO", _int), ("armor", _armor)),
    "death_begin": (("Y", _int), ("ad", _int), ("ah", _bool), ("be", _bool), ("source", _role)),
    "death_end": (("Y", _int), ("ad", _int), ("ah", _bool), ("be", _bool), ("inv", _inv), ("armor", _armor), ("cursor", _stack)),
    "stat": (("index", _nonneg), ("amount", _int), ("role", _role)),
    "attacker_hurt": (("amount", _int), ("target", _role)),
    "attacker_see": (("target", _role),),
    "world_particles": (("type", _int),),
    "world_sound": (("name", _text), ("volume", lambda v, c: _hex(v, 8, c)), ("pitch", lambda v, c: _hex(v, 8, c))),
    "world_particle": (("name", _text), ("x", lambda v, c: _hex(v, 16, c)), ("y", lambda v, c: _hex(v, 16, c)),
                       ("z", lambda v, c: _hex(v, 16, c)), ("dx", lambda v, c: _hex(v, 16, c)),
                       ("dy", lambda v, c: _hex(v, 16, c)), ("dz", lambda v, c: _hex(v, 16, c))),
    "world_spawn": (("class", _class), ("item", _stack)),
    "world_add": (("class", _class), ("role", _role)),
    "world_add_player": (("role", _role),),
    "world_remove": (("class", _class), ("role", _role)),
    "world_call": (("name", _enum("d", "v", "p")),),
    "world_spawn_point": (("x", _coord), ("y", _coord), ("z", _coord)),
    "world_provider": (("class", _class),),
    "chunk_load": (("x", _coord), ("z", _coord)),
    "container_drop": (("name", _enum("d", "e")), ("cursor", _stack)),
    "equipment_begin": (("cursor", _stack), ("be", _bool)),
    "equipment_end": (("cursor", _stack), ("be", _bool)),
    "respawn_button_begin": (("screen", _class),),
    "respawn_button_end": (("screen", _class),),
    "respawn_request": (("keep_bed", _bool), ("dimension", _int)),
    "respawn_done": (("h_role", _role), ("Y", _int), ("screen", _class)),
    "player_tick": (("Y_before", _int), ("ad_before", _int), ("Y_after", _int), ("ad_after", _int)),
    "bed_query": (("bed", _bed),),
    "bed_set": (("bed", _bed),),
    "pos_set": (("x", lambda v, c: _hex(v, 16, c)), ("y", lambda v, c: _hex(v, 16, c)),
                ("z", lambda v, c: _hex(v, 16, c)), ("yaw", lambda v, c: _hex(v, 8, c)),
                ("pitch", lambda v, c: _hex(v, 8, c))),
    "player_v": (),
    "player_message": (("text", _text),),
    "loading_title": (("text", _text),),
    "loading_text": (("text", _text),),
    "stats": (("call", _enum("c", "b")),),
    "screen_before": (("arg", _class), ("current", _class)),
    "screen_after": (("current", _class), ("buttons", _buttons)),
    "screen_init": (("width", _nonneg), ("height", _nonneg)),
    "controller_create": (("world", _class),),
    "controller_player": (("method", _enum("a", "b")), ("role", _role)),
    "minecraft_focus": (),
    "timer": (("tick", _nonneg), ("Y", _int), ("ad", _int), ("ae", _int), ("aa", _int),
              ("by", _int), ("ah", _bool), ("be", _bool)),
}

STATE_SPEC = (
    ("result", _enum("-", "0", "1")), ("Y", _int), ("Z", _int), ("E", _int), ("by", _int),
    ("aa", _int), ("ab", _int), ("ad", _int), ("ae", _int), ("au", _int), ("ah", _bool),
    ("be", _bool), ("bO", _int), ("m", _int), ("x", lambda v, c: _hex(v, 16, c)),
    ("y", lambda v, c: _hex(v, 16, c)), ("z", lambda v, c: _hex(v, 16, c)), ("bed", _bed),
    ("screen", _class), ("h_role", _role), ("inv", _inv), ("armor", _armor), ("cursor", _stack),
)


def _validate_payload(kind, payload, context):
    fields = _fields(payload, context)
    if kind == "state":
        spec = STATE_SPEC
    else:
        if kind not in SPECS:
            raise DeathRespawnError(context + ": unknown event kind " + kind)
        spec = SPECS[kind]
    names = [name for name, _ in spec]
    if [name for name, _ in fields] != names:
        raise DeathRespawnError(context + ": payload fields differ from " + kind)
    values = {}
    for (name, value), (_, check) in zip(fields, spec):
        values[name] = check(value, context + " " + name)
    return values


def parse_native(data, cases):
    rows = lines(data, "death/respawn native")
    if len(rows) < 2 or rows[0] != OUTPUT_PREFIX:
        raise DeathRespawnError("death/respawn native prefix mismatch")
    if rows[1] != OUTPUT_HEADER:
        raise DeathRespawnError("death/respawn native header mismatch")
    body = rows[2:]
    position = 0
    parsed = {}
    for case in cases:
        entries = []
        expected_seq = 0
        while True:
            if position >= len(body):
                raise DeathRespawnError("native rows end before state of " + case.id)
            parts = body[position].split("\t")
            context = "native row %d" % (position + 3)
            if len(parts) != 4 or parts[0] != case.id:
                raise DeathRespawnError(context + ": case/arity order mismatch")
            if parts[1] != str(expected_seq):
                raise DeathRespawnError(context + ": sequence mismatch")
            values = _validate_payload(parts[2], parts[3], context)
            entries.append((parts[2], values))
            position += 1
            expected_seq += 1
            if parts[2] == "state":
                break
        parsed[case.id] = entries
        _semantics(case, entries)
    if position != len(body):
        raise DeathRespawnError("native rows contain extra records")
    return parsed


def _kinds(entries):
    return [kind for kind, _ in entries]


def _semantics(case, entries):
    kinds = _kinds(entries)
    if kinds[-1] != "state" or kinds.count("state") != 1:
        raise DeathRespawnError(case.id + ": state must be the single last row")
    state = entries[-1][1]
    if case.scenario == "damage":
        if not kinds or kinds[0] != "damage_begin" or kinds.count("damage_begin") != 1:
            raise DeathRespawnError(case.id + ": damage must begin exactly once")
        if kinds.count("damage_end") != 1:
            raise DeathRespawnError(case.id + ": damage must end exactly once")
        if kinds.count("armor_begin") > 1 or kinds.count("armor_end") > 1:
            raise DeathRespawnError(case.id + ": more than one armor reduction")
        if kinds.count("armor_begin") != kinds.count("armor_end"):
            raise DeathRespawnError(case.id + ": unbalanced armor reduction")
        if "armor_begin" in kinds and kinds.index("armor_begin") > kinds.index("armor_end"):
            raise DeathRespawnError(case.id + ": armor reduction reordered")
        if state["result"] == "0" and "armor_begin" in kinds:
            raise DeathRespawnError(case.id + ": rejected damage cannot reduce armor")
        if state["result"] == "1" and "armor_begin" not in kinds:
            raise DeathRespawnError(case.id + ": accepted damage must reach armor/health")
        if kinds.count("death_begin") > 1 or kinds.count("death_end") > 1:
            raise DeathRespawnError(case.id + ": more than one death")
        if kinds.count("death_begin") != kinds.count("death_end"):
            raise DeathRespawnError(case.id + ": unbalanced death")
        if "death_begin" in kinds and ("armor_end" not in kinds
                                       or kinds.index("death_begin") < kinds.index("armor_end")):
            raise DeathRespawnError(case.id + ": death must follow armor/health")
    elif case.scenario == "timers":
        if any(kind in kinds for kind in ("damage_begin", "armor_begin", "death_begin")):
            raise DeathRespawnError(case.id + ": timers case ran a damage path")
        timers = [values for kind, values in entries if kind == "timer"]
        if len(timers) != case.ticks:
            raise DeathRespawnError(case.id + ": timer row count differs from input")
        if [values["tick"] for values in timers] != list(range(1, case.ticks + 1)):
            raise DeathRespawnError(case.id + ": timer order differs")
    elif case.scenario == "drop":
        if kinds.count("death_begin") != 1 or kinds.count("death_end") != 1:
            raise DeathRespawnError(case.id + ": drop case must run one native death")
    elif case.scenario == "equipment":
        if kinds.count("equipment_begin") != 1 or kinds.count("equipment_end") != 1:
            raise DeathRespawnError(case.id + ": equipment case must run one native drop")
        if "death_begin" in kinds:
            raise DeathRespawnError(case.id + ": equipment case ran a death")
    elif case.scenario in ("respawn", "button"):
        if kinds.count("respawn_request") != 1 or kinds.count("respawn_done") != 1:
            raise DeathRespawnError(case.id + ": respawn case must request and complete once")
        if case.scenario == "button":
            if kinds[0] != "respawn_button_begin" or kinds.count("respawn_button_end") != 1:
                raise DeathRespawnError(case.id + ": button path must begin and end once")
        elif "respawn_button_begin" in kinds:
            raise DeathRespawnError(case.id + ": direct respawn entered the button path")
    elif case.scenario in ("screen", "screen_arg"):
        if "respawn_request" in kinds:
            raise DeathRespawnError(case.id + ": screen case respawned")
        if kinds.count("screen_before") != kinds.count("screen_after") or kinds.count("screen_before") < 1:
            raise DeathRespawnError(case.id + ": unbalanced screen transitions")
    if kinds.count("screen_before") != kinds.count("screen_after"):
        raise DeathRespawnError(case.id + ": unbalanced screen transitions")
    if sum(1 for kind in kinds if kind == "world_spawn_point") < kinds.count("respawn_request"):
        raise DeathRespawnError(case.id + ": respawn did not query a spawn point")
    if sum(1 for kind in kinds if kind == "world_provider") < kinds.count("respawn_request"):
        raise DeathRespawnError(case.id + ": respawn did not query a world provider")


def event_counts(parsed):
    counts = {}
    for entries in parsed.values():
        for kind, _ in entries:
            counts[kind] = counts.get(kind, 0) + 1
    return counts


# --------------------------------------------------------------------- audit

AUDIT_HEADER = "DEATH_RESPAWN_NATIVE_AUDIT\t1"
REQUIRED_AUDIT = (
    "jar", "jar_size", "code_source", "java_runtime", "java_vendor", "platform", "classes",
    "method_descriptors", "native_world_constructors", "synthetic_fd_allocations",
    "synthetic_fd_ctor_calls", "synthetic_players", "synthetic_minecrafts",
    "synthetic_controllers", "save_access", "save_api_calls", "damage_calls", "armor_calls",
    "death_calls", "tick_calls", "equipment_calls", "respawn_calls", "screen_calls",
    "stat_calls", "progress_calls", "world_particles", "world_sounds", "world_particle_calls",
    "world_spawns", "world_adds", "world_removes", "world_player_adds", "world_calls_d",
    "world_calls_v", "world_calls_p", "world_calls_j", "block_queries", "meta_queries",
    "solid_queries", "air_queries", "spawn_point_calls", "provider_calls", "chunk_loads",
    "collision_queries", "entity_queries", "class_queries", "material_queries", "containers",
    "bootstrap_bytes", "bootstrap_sha", "bootstrap_base64", "output_sha256",
)
COUNTER_KEYS = (
    "native_world_constructors", "synthetic_fd_allocations", "synthetic_fd_ctor_calls",
    "synthetic_players", "synthetic_minecrafts", "synthetic_controllers", "save_api_calls",
    "damage_calls", "armor_calls", "death_calls", "tick_calls", "equipment_calls",
    "respawn_calls", "screen_calls", "stat_calls", "progress_calls", "world_particles",
    "world_sounds", "world_particle_calls", "world_spawns", "world_adds", "world_removes",
    "world_player_adds", "world_calls_d", "world_calls_v", "world_calls_p", "world_calls_j",
    "block_queries", "meta_queries", "solid_queries", "air_queries", "spawn_point_calls",
    "provider_calls", "chunk_loads", "collision_queries", "entity_queries", "class_queries",
    "material_queries", "containers",
)
TRACE_COUNTERS = {
    "damage_calls": "damage_begin", "armor_calls": "armor_begin", "death_calls": "death_begin",
    "tick_calls": "timer", "equipment_calls": "equipment_begin", "respawn_calls": "respawn_request",
    "screen_calls": "screen_before", "stat_calls": "stat", "world_spawns": "world_spawn",
    "world_particles": "world_particles", "world_sounds": "world_sound",
    "world_particle_calls": "world_particle", "chunk_loads": "chunk_load",
    "spawn_point_calls": "world_spawn_point", "provider_calls": "world_provider",
    "world_player_adds": "world_add_player", "world_removes": "world_remove",
}


def audit_fields(raw):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise DeathRespawnError("native audit must be ASCII") from error
    if not text.endswith("\n"):
        raise DeathRespawnError("native audit requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) != 1 or not rows[0].startswith(AUDIT_HEADER + "\t"):
        raise DeathRespawnError("native audit header missing or malformed")
    fields = {}
    for item in rows[0].split("\t")[2:]:
        if "=" not in item:
            raise DeathRespawnError("malformed native audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in fields or not key:
            raise DeathRespawnError("duplicate/empty native audit field: " + key)
        fields[key] = value
    return fields


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t\n]+", b"code_source=<configured-original-jar>", raw)


def audit_bytes(text):
    return text.encode("ascii") + b"\n"


def _audit_classes(audit):
    classes = {}
    for item in audit["classes"].rstrip(",").split(","):
        name, value = item.split(":", 1)
        classes[name] = value
    return classes


def validate_audit(audit, jar, output, manifest=None):
    for key in REQUIRED_AUDIT:
        if key not in audit:
            raise DeathRespawnError("native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or audit["jar_size"] != str(Path(jar).stat().st_size):
        raise DeathRespawnError("native audit JAR identity differs")
    if audit["classes"] and _audit_classes(audit) != class_hashes(jar):
        raise DeathRespawnError("native class hashes differ from pinned JAR")
    if audit["native_world_constructors"] != "0" or audit["save_access"] != "false" \
            or audit["save_api_calls"] != "0" or audit["synthetic_fd_ctor_calls"] != "0":
        raise DeathRespawnError("forbidden native world constructor or save access")
    if audit["output_sha256"] != sha256(output):
        raise DeathRespawnError("native audit output hash differs from TSV")
    if not audit["bootstrap_base64"] or not SHA.fullmatch(audit["bootstrap_sha"]):
        raise DeathRespawnError("bootstrap evidence malformed")
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise DeathRespawnError("bootstrap capture differs")
    for key in COUNTER_KEYS:
        decimal(audit[key], -(1 << 31), (1 << 31) - 1, "audit " + key)
    if manifest is not None:
        if manifest.get("invocation_counts") != {key: int(audit[key]) for key in COUNTER_KEYS}:
            raise DeathRespawnError("manifest invocation counts differ from native audit")
        if manifest.get("bootstrap", {}) != {"bytes": int(audit["bootstrap_bytes"]),
                                              "sha": audit["bootstrap_sha"],
                                              "base64": audit["bootstrap_base64"]}:
            raise DeathRespawnError("manifest bootstrap differs from native audit")
    return audit


def verify_audit_against_trace(audit, parsed):
    counts = event_counts(parsed)
    for counter, kind in TRACE_COUNTERS.items():
        if int(audit[counter]) != counts.get(kind, 0):
            raise DeathRespawnError("audit %s differs from trace %s" % (counter, kind))
    for name in ("d", "v", "p"):
        if int(audit["world_calls_" + name]) != sum(
                1 for entries in parsed.values() for kind, values in entries
                if kind == "world_call" and values["name"] == name):
            raise DeathRespawnError("audit world_call count differs for " + name)
    respawns = int(audit["respawn_calls"])
    if int(audit["progress_calls"]) != RESPAWN_LOAD_CELLS * respawns:
        raise DeathRespawnError("audit progress calls do not prove the native loading loop")
    if int(audit["world_calls_j"]) != RESPAWN_LOAD_CELLS * respawns:
        raise DeathRespawnError("audit world j() calls do not prove the native loading loop")
    if int(audit["block_queries"]) < RESPAWN_LOAD_CELLS * respawns:
        raise DeathRespawnError("audit block queries do not prove the native loading loop")


# --------------------------------------------------------------------- manifest

def build_manifest(jar, source_bytes, captures, cases, parsed):
    native = captures[0].stdout
    raw_first = normalize_audit(captures[0].stderr)
    raw_second = normalize_audit(captures[1].stderr)
    if captures[0].stdout != captures[1].stdout or raw_first != raw_second:
        raise DeathRespawnError("two independent JVM captures are not byte-identical")
    audit_text = raw_first.decode("ascii").rstrip("\n")
    audit = audit_fields(audit_bytes(audit_text))
    validate_audit(audit, jar, native)
    verify_audit_against_trace(audit, parsed)
    manifest = {
        "schema_version": 1,
        "suite": "death-respawn",
        "jar_sha256": JAR_SHA,
        "jar_size": Path(jar).stat().st_size,
        "java_runtime": audit["java_runtime"],
        "java_vendor": audit["java_vendor"],
        "platform": audit["platform"],
        "class_sha256": class_hashes(jar),
        "method_descriptors": audit["method_descriptors"],
        "invocation_counts": {key: int(audit[key]) for key in COUNTER_KEYS},
        "native_world_constructors": 0,
        "save_access": False,
        "input_sha256": sha256(input_bytes()),
        "native_tsv_sha256": sha256(native),
        "oracle_source_sha256": sha256(source_bytes),
        "jvm_runs": 2,
        "outputs_identical": True,
        "capture_sha256": [sha256(captures[0].stdout), sha256(captures[1].stdout)],
        "audit_sha256": [sha256(raw_first), sha256(raw_second)],
        "native_audit": audit_text,
        "bootstrap": {"bytes": int(audit["bootstrap_bytes"]), "sha": audit["bootstrap_sha"],
                      "base64": audit["bootstrap_base64"]},
        "case_count": len(cases),
        "event_rows": sum(len(entries) - 1 for entries in parsed.values()),
        "state_rows": len(parsed),
        "tsv_schema": {
            "prefix": OUTPUT_PREFIX,
            "header": OUTPUT_HEADER,
            "separator": "tab",
            "line_ending": "LF",
            "payload": "ordered key=value fields joined by ';'",
            "floats": "raw IEEE bits as lowercase hex (8 float / 16 double)",
            "stacks": "id,count,damage or -",
        },
    }
    return manifest


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance(manifest):
    rows = [
        "# SURVIVAL-001-C02 native death/respawn corpus provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        "No damage, armor, death, drop, timer or respawn formula is reimplemented in",
        "this adapter; every row is native output.",
        "jar_sha256=" + manifest["jar_sha256"],
        "jar_size=%d" % manifest["jar_size"],
        "oracle_source_sha256=" + manifest["oracle_source_sha256"],
        "java_runtime=" + manifest["java_runtime"],
        "java_vendor=" + manifest["java_vendor"],
        "platform=" + manifest["platform"],
        "classes=" + ",".join("%s:%s" % item for item in sorted(manifest["class_sha256"].items())),
        "method_descriptors=" + manifest["method_descriptors"],
        "",
        "Commands (from the repository root):",
        "  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/DeathRespawnOracle.java",
        "  javac --release 8 -Xlint:-options -encoding UTF-8 -d <classes> tools/oracle/game_over_stub/org/lwjgl/LWJGLException.java",
        "  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> DeathRespawnOracle <client-jar> < tests/fixtures/death_respawn/input.tsv",
        "",
        "Synthetic environment: SpyWorld extends fd via Unsafe (the fd constructor never",
        "runs); SpyPlayer extends dc via Unsafe; SpyMinecraft extends Minecraft via Unsafe;",
        "SpyController extends ob; SpyContainer extends dw; SpyLoadingScreen extends mk;",
        "SpyStats extends xi; SpyChunkProvider implements cl; SpyWorldProvider extends xa.",
        "Overrides record calls and isolate side effects only: no window, no GUI render, no",
        "save/level access, no network, no chunk store. Minecraft.a(boolean,int) and",
        "Minecraft.a(da) are the real methods; the real private loading loop runs and is",
        "counted. org.lwjgl.LWJGLException is the accepted linkage-only stub from the",
        "game_over oracle; it has no behavior.",
        "",
        "Fixture hashes:",
        "  input.tsv=" + manifest["input_sha256"],
        "  native.tsv=" + manifest["native_tsv_sha256"],
        "  audit.json=" + sha256(manifest_bytes(manifest)),
        "",
        "Not verified: Rust A03/A04, rendering or pixel parity, a real window or GPU,",
        "multiplayer/server behavior, world storage, Nether provider dimension transfer",
        "(kx branch), enchantment/protection armor path, mob death loot, and any world",
        "or save file (none is loaded or written).",
        "",
    ]
    text = "\n".join(rows)
    if not text.isascii():
        raise DeathRespawnError("provenance must be ASCII")
    return text.encode("ascii")


def validate_manifest(manifest, jar, native, source_bytes):
    required = (
        "schema_version", "suite", "jar_sha256", "jar_size", "java_runtime", "java_vendor",
        "platform", "class_sha256", "method_descriptors", "invocation_counts",
        "native_world_constructors", "save_access", "input_sha256", "native_tsv_sha256",
        "oracle_source_sha256", "jvm_runs", "outputs_identical", "capture_sha256",
        "audit_sha256", "native_audit", "bootstrap", "case_count", "event_rows",
        "state_rows", "tsv_schema",
    )
    missing = [key for key in required if key not in manifest]
    if missing:
        raise DeathRespawnError("audit manifest is missing fields: " + ", ".join(missing))
    if manifest["schema_version"] != 1 or manifest["suite"] != "death-respawn":
        raise DeathRespawnError("unsupported audit manifest schema")
    if manifest["jar_sha256"] != JAR_SHA or sha256(Path(jar).read_bytes()) != JAR_SHA \
            or manifest["jar_size"] != Path(jar).stat().st_size:
        raise DeathRespawnError("audit manifest JAR identity differs")
    if manifest["class_sha256"] != class_hashes(jar):
        raise DeathRespawnError("audit manifest class hashes differ from pinned JAR")
    if manifest["input_sha256"] != sha256(input_bytes()) or sha256(input_bytes()) != INPUT_SHA256:
        raise DeathRespawnError("audit manifest input hash differs from canonical corpus")
    if manifest["native_tsv_sha256"] != sha256(native):
        raise DeathRespawnError("audit manifest native hash differs from fixture")
    if manifest["oracle_source_sha256"] != sha256(source_bytes):
        raise DeathRespawnError("audit manifest oracle source hash differs")
    if manifest["jvm_runs"] != 2 or manifest["outputs_identical"] is not True:
        raise DeathRespawnError("audit manifest does not prove two identical JVM runs")
    if manifest["capture_sha256"] != [manifest["native_tsv_sha256"]] * 2:
        raise DeathRespawnError("capture hashes differ from fixture")
    cases = parse_input(input_bytes())
    parsed = parse_native(native, cases)
    if manifest["case_count"] != len(cases) or manifest["state_rows"] != len(parsed):
        raise DeathRespawnError("audit manifest case/state counts differ")
    if manifest["event_rows"] != sum(len(entries) - 1 for entries in parsed.values()):
        raise DeathRespawnError("audit manifest event row count differs")
    raw = audit_bytes(manifest["native_audit"])
    if manifest["audit_sha256"] != [sha256(raw)] * 2:
        raise DeathRespawnError("audit text hash differs")
    audit = validate_audit(audit_fields(raw), jar, native, manifest)
    verify_audit_against_trace(audit, parsed)
    if audit["java_runtime"] != manifest["java_runtime"] or audit["platform"] != manifest["platform"]:
        raise DeathRespawnError("audit runtime differs from manifest")
    return cases, parsed


def check_fixtures(root=ROOT):
    path = root / FIXTURE
    for name in ("input.tsv", "native.tsv", "audit.json", "provenance.md"):
        if not (path / name).is_file():
            raise DeathRespawnError("fixture missing: " + name)
    jar = pinned_jar(JAR)
    input_data = (path / "input.tsv").read_bytes()
    if input_data != input_bytes():
        raise DeathRespawnError("input.tsv differs from canonical case corpus")
    native = (path / "native.tsv").read_bytes()
    manifest = json.loads((path / "audit.json").read_text(encoding="ascii"))
    source = (root / SOURCE).read_bytes()
    cases, parsed = validate_manifest(manifest, jar, native, source)
    document = (path / "provenance.md").read_bytes()
    if provenance(manifest) != document:
        raise DeathRespawnError("provenance.md differs from audit.json")
    check_mutations(input_data, native, manifest, cases)
    return cases, native, manifest


def check_mutations(input_data, native, manifest, cases):
    """Every single-field/shape mutation of the saved evidence must be rejected."""
    input_rows = input_data.decode("ascii").splitlines()
    first_case = input_rows[1].split("\t")
    changed_case = list(first_case)
    changed_case[2] = str(int(changed_case[2]) + 1)
    input_mutations = {
        "input-single-field": "\n".join([input_rows[0], "\t".join(changed_case)] + input_rows[2:]),
        "input-missing-case": "\n".join(input_rows[:-1]),
        "input-reordered": "\n".join([input_rows[0], input_rows[2], input_rows[1]] + input_rows[3:]),
    }
    for label, mutated in input_mutations.items():
        data = (mutated + "\n").encode("ascii")
        try:
            parse_input(data)
        except DeathRespawnError:
            continue
        if sha256(data) != manifest["input_sha256"]:
            continue
        raise DeathRespawnError("mutation was not rejected: " + label)

    native_rows = native.decode("ascii").splitlines()
    body = native_rows[2:]
    first = body[0].split("\t")
    changed = list(first)
    changed[3] = changed[3] + ";" if changed[3] != "-" else "type=0"
    if first[2] in ("damage_begin", "death_begin", "timer", "armor_begin", "player_tick", "stat"):
        field = changed[3].split("=")[0]
        changed[3] = field + "=0"
    native_mutations = {
        "native-single-field": "\n".join(native_rows[:2] + ["\t".join(changed)] + body[1:]),
        "native-missing-row": "\n".join(native_rows[:-1]),
        "native-extra-row": "\n".join(native_rows + [body[0]]),
        "native-reordered": "\n".join(native_rows[:2] + [body[1], body[0]] + body[2:]),
    }
    for label, mutated in native_mutations.items():
        data = (mutated + "\n").encode("ascii")
        try:
            parse_native(data, cases)
        except DeathRespawnError:
            continue
        if sha256(data) != manifest["native_tsv_sha256"]:
            continue
        raise DeathRespawnError("mutation was not rejected: " + label)
    return True


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise DeathRespawnError("javac unavailable")
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(SOURCE)]
    result = subprocess.run(command, capture_output=True, check=False, timeout=120)
    if result.returncode:
        raise DeathRespawnError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])
    stub = subprocess.run([javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                           "-d", str(classes), str(STUB)], capture_output=True, check=False, timeout=120)
    if stub.returncode:
        raise DeathRespawnError("stub javac failed: " + stub.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, data, timeout=120):
    java = shutil.which("java")
    if java is None:
        raise DeathRespawnError("java unavailable")
    return subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", os.pathsep.join((str(classes), str(jar))),
         "DeathRespawnOracle", str(jar)],
        input=data, capture_output=True, check=False, timeout=timeout)


def live_capture(jar, data, timeout=120):
    with tempfile.TemporaryDirectory(prefix="death-respawn-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_oracle(jar, classes)
        return (run_oracle(jar, classes, data, timeout),
                run_oracle(jar, classes, data, timeout))


def _require_clean(result, label):
    if result.returncode != 0:
        raise DeathRespawnError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:2000])
    if b"Traceback" in result.stderr:
        raise DeathRespawnError(label + " printed a traceback")


def write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = pinned_jar(jar or JAR)
    data = input_bytes()
    captures = live_capture(jar, data, timeout)
    for result in captures:
        _require_clean(result, "native")
    manifest = build_manifest(jar, (root / SOURCE).read_bytes(), captures,
                              parse_input(data), parse_native(captures[0].stdout, parse_input(data)))
    native = captures[0].stdout
    validate_manifest(manifest, jar, native, (root / SOURCE).read_bytes())
    path = root / FIXTURE
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(data)
    (path / "native.tsv").write_bytes(native)
    (path / "audit.json").write_bytes(manifest_bytes(manifest))
    (path / "provenance.md").write_bytes(provenance(manifest))
    return check_fixtures(root)


def compare_live(root=ROOT, jar=None, timeout=120):
    cases, native, manifest = check_fixtures(root)
    jar = pinned_jar(jar or JAR)
    captures = live_capture(jar, (root / FIXTURE / "input.tsv").read_bytes(), timeout)
    for result in captures:
        _require_clean(result, "native")
    first, second = captures
    if first.stdout != native or second.stdout != native:
        raise DeathRespawnError("live native capture differs from fixture")
    if normalize_audit(first.stderr) != normalize_audit(second.stderr):
        raise DeathRespawnError("live native audits differ")
    if normalize_audit(first.stderr).decode("ascii").rstrip("\n") != manifest["native_audit"]:
        raise DeathRespawnError("live native audit differs from audit.json")
    return cases, native


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="capture fixtures once with two fresh JVMs")
    parser.add_argument("--live", action="store_true", help="compare a fresh native capture with committed fixtures")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args(argv)
    try:
        if args.write:
            cases, native, _ = write_fixtures(jar=args.jar, timeout=args.timeout)
            print("PASS: wrote/verified SURVIVAL-001 death/respawn fixtures; cases=%d; rows=%d; "
                  "native_sha256=%s" % (len(cases), len(native.splitlines()) - 2, sha256(native)))
            if not args.live:
                return 0
        cases, native, _ = check_fixtures()
        if args.live:
            compare_live(jar=args.jar, timeout=args.timeout)
        print("PASS: SURVIVAL-001 death/respawn fixtures; cases=%d; rows=%d; native_sha256=%s"
              % (len(cases), len(native.splitlines()) - 2, sha256(native)))
        return 0
    except (DeathRespawnError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile,
            json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
