#!/usr/bin/env python3
"""PRESENT-002-C01 native particle oracle: strict TSV and pins.

The reference is the original Beta 1.7.3 client JAR driven by
ParticleOracle: the real ``xw`` (EntityFX base), ``xn``, ``qu``, ``gy`` and
``qm`` constructors run for pinned scenarios, 100 real ``xw.w_()`` ticks per
instance (even after death), the real ``dn.a(IIIII)`` block-destroy spawn and
the real ``xw.a(nw,...)`` billboard geometry into the real tessellator buffer.
Nothing here re-implements a particle formula; the fixtures are native output
and every consumer must reproduce them exactly.

The oracle never touches a world or a save: ``StubWorld`` is an all-air
``fd`` allocated with ``Unsafe`` and the only world data is eight overridden
methods. This checker only reads the pinned JAR, the oracle source and
tests/fixtures/particles/; temporary compilation output lives in a fresh
temporary directory.

--write captures only after two byte-identical JVM runs (stdout and the
deterministic audit line on stderr) and then re-checks the written pins.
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
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src/ParticleOracle.java"
FIXTURE = ROOT / "tests/fixtures/particles"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

CLASS_HASHES = {
    "xw": "7e9afa52cea67da5e456e68e36df4a1ad674ab2da53e9208accb921c7df9bf44",
    "dn": "a4992db8f7765066458ef19fd471933a0ac5af61257bd1dbe08f67a5be69b57d",
    "qm": "eb4efb99661c8dc4aa057b80ca2115c209298233d71f67b934d37f84c6d4a4c3",
    "xn": "e6cd80511288e1c0273075c17eb90d034476ef671c0118ce9d101097853c586e",
    "qu": "4f576bb3060bf81a93f372cd8322edad1b4a6c4f77f8a699de3807f19868baad",
    "gy": "6b6ce8d23dcd625b3fa604a1ac8ff8b086e627f71192960bbc910438c42bd570",
    "sn": "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "nw": "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    "ji": "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a",
    "pm": "5447b004c64a52011e825ef19046a149b543c95d53984b864dbb12abb09785a1",
    "n": "d3f85a1136da30d4590b16f7bd5db44d0db3e73f6d42e1f0b018426542da0c16",
    "ae": "76bccc9d8b1c2d197c3871410b12f9f4a7e5275b86b962b201c3e989ae1c3f4e",
    "cr": "5cfe32eed7b1ffe5d021a0701c18c6a5405a68f5eaf27ea317bc852136d37a6b",
    "em": "8d371ce4895cd4ac78246dc35292abc00e660a4293afa5115956af72320a82bb",
    "fg": "78bd263ec9e975d472a207dd248764afe041deed96fd43f5835a0663ab0b7f26",
    "gl": "caca6e6898d3f4b0f503ca50ba63e3661457f934aea3c9f3416f652648c4d8d7",
    "im": "4f1463ce1390b1f73718b6d5a4624b6bde1135ba6d91c1cba45faa41c721da96",
    "kc": "569f7d8594f5d96e1b18cc45a5e9cb58faaa5d0cc91bf2cf3272a5df7fb0c9aa",
    "mu": "71b70b3229d0e7f88159e9d1b14f5be5737e23f98f3d761d6b8edab3e41729fd",
    "op": "56f2f796a3c4349d49a96d21e4093a166ccbbcf7dc277f41e8e127bdbc2d3217",
    "pb": "93e109f5f58b65d1484f9490502bf5428a2b46f852df95a28e2c3e53e6202e86",
    "xd": "f37eb5b4e26694efdf33235b68578a0da8040afdb56870888875e5f1e47dc2af",
    "sy": "a4a35a5a0674bb9d3b5840dea96414f6a73b217d832735bff26fd2baf0dae464",
}
CLASS_NAMES = tuple(CLASS_HASHES)
SOURCE_FILE = "SourceFile"

#: Direct subclasses of xw and their constructor descriptors (javap -p).
DIRECT_SUBCLASSES = {
    "ae": ["(Lfd;DDDDDD)V", "(Lfd;DDDDDDF)V"],
    "cr": ["(Lfd;DDDDDD)V"],
    "em": ["(Lfd;Lsn;Lsn;F)V"],
    "fg": ["(Lfd;DDD)V"],
    "gl": ["(Lji;Lfd;DDD)V"],
    "gy": ["(Lfd;DDDDDD)V"],
    "im": ["(Lfd;DDDFFF)V", "(Lfd;DDDFFFF)V"],
    "kc": ["(Lfd;DDDDDD)V", "(Lfd;DDDDDDF)V"],
    "mu": ["(Lfd;DDDDDD)V", "(Lfd;DDDDDDF)V"],
    "op": ["(Lfd;DDDDDD)V"],
    "pb": ["(Lfd;DDDLgm;)V"],
    "qm": ["(Lfd;DDDDDDLuu;II)V"],
    "qu": ["(Lfd;DDDDDD)V"],
    "xd": ["(Lfd;DDD)V"],
    "xn": ["(Lfd;DDDDDD)V", "(Lfd;DDDDDDF)V"],
}
INDIRECT_SUBCLASSES = {
    "sy": {"extends": "xd", "constructors": ["(Lfd;DDDDDD)V"]},
}

TYPES = ("xn", "qu", "gy", "qm")
SEEDS = (0, 1234)
TICKS = 100
SPAWN_BLOCKS = (1, 4, 79)
SPAWN_ORIGIN = (4, 64, 4)
SPAWN_PER_BLOCK = 64
SPAWN_LAYER = 1
SPAWN_EXCLUSIONS = ("max_age", "c", "d", "g")
RENDER_TYPES = TYPES
RENDER_TICKS = (0, 5)
RENDER_INT_COUNT = 48
RENDER_VERTS = 6
VERTEX_WORDS = 8
PIN_X = 0.5
PIN_Y = 64.5
PIN_Z = 0.5
PIN_VX = 0.1
PIN_VY = 0.2
PIN_VZ = 0.3
QM_TEXTURE = 0
QM_META = 0
QM_BLOCK_ID = 1
#: uu.m[1] (stone) gravity, captured as xw.h; a native constant, not a guess.
QM_GRAVITY = "3f800000"

ADD_OPENS = ("java.base/java.lang=ALL-UNNAMED", "java.base/java.util=ALL-UNNAMED")
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 180
MAX_BYTES = 16 * 1024 * 1024
RANDOM_MULTIPLIER = 0x5DEECE66D
RANDOM_MASK = (1 << 48) - 1
SEED_STATES = {str(seed): "%012x" % ((seed ^ RANDOM_MULTIPLIER) & RANDOM_MASK) for seed in SEEDS}

DRIVER_FACTS = {
    "sn_bs_descriptor": "Ljava/util/Random;",
    "sn_init_bs": "new java/util/Random at sn.<init> offset 123, Random.<init> at 127, putfield sn.bs at 130",
    "sn_init_b_call": "invokevirtual sn.b()V at sn.<init> offset 228, after sn.bs exists and before xw.<init> consumes it",
    "xw_b_hook": "xw.b()V is an empty native method (return at offset 0); the probe overrides it only to assign sn.bs",
    "dn_layer_mapping": "dn.a(sn,F) renders layers 0..2: 0=/particles.png, 1=/terrain.png, 2=/gui/items.png; dn.b(sn,F) renders layer 3 with no texture bind",
    "dn_spawn_loop": "dn.a(IIIII): 4x4x4 nested loop (loop bound 4), position = block + (i+0.5)/4, motion = position - block - 0.5",
    "dn_spawn_texture_variation": "dn.d.nextInt(6) stored into qm.o; qm.a(III) multiplies rgb by uu.b(world,x,y,z)",
    "qm_layer": "qm.c_() returns 1",
    "tick_semantics": "xw.w_(): aJ/aK/aL = aM/aN/aO; e++; if e>=f then K() sets be=true and execution continues; aQ -= 0.04*h; b(aP,aQ,aR); motion *= 0.98; if aX then motion.x *= 0.7 and motion.z *= 0.7. dn.a() ticks every layer then removes particles whose be is true.",
}

SEEDING_RECIPE = {
    "math_random": {
        "holder": "java.lang.Math$RandomNumberGeneratorHolder.randomNumberGenerator",
        "steps": [
            "read the static java.util.Random behind Math.random() (--add-opens java.base/java.lang)",
            "call Random.setSeed(seed) with the scenario seed",
            "read java.util.Random.seed and haveNextNextGaussian (--add-opens java.base/java.util)",
            "compare both with a fresh new Random(seed) and reject a mismatch",
        ],
        "verified_state": "(seed ^ 0x5DEECE66D) & ((1 << 48) - 1)",
        "seed_states": SEED_STATES,
        "scope": "replay control only; not a claim about the game's unseeded random order",
    },
    "particle_random": {
        "field": "sn.bs",
        "descriptor": "Ljava/util/Random;",
        "hook": "the probe subclass overrides the native empty xw.b()V, called by sn.<init> right after bs exists, and assigns bs = new java.util.Random(seed)",
        "why_not_reflection": "sn.<init> consumes bs inside xw.<init> before the constructor returns; post-construction canonicalisation is rejected",
        "seed_states": SEED_STATES,
    },
    "dn_random": {
        "field": "dn.d",
        "seeding": "reflection with new java.util.Random(0) for every block-destroy scenario",
    },
}

STUB_OVERRIDES = (
    "java.util.List a(sn, eq) -> empty list",
    "int a(int, int, int) -> 0",
    "ln f(int, int, int) -> ln.a",
    "int e(int, int, int) -> 0",
    "boolean a(int, int, int, int, int, int) -> true",
    "boolean i(int, int, int) -> true",
    "float c(int, int, int) -> 1.0",
    "float a(int, int, int, int) -> 1.0",
)

NATIVE_HEADER = "#PARTICLES_NATIVE 1 " + JAR_SHA256
NATIVE_SCENARIO_HEADER = "#scenario type seed posx posy posz velx vely velz block_texture block_gravity"
NATIVE_ROW_HEADER = ("#row type seed tick posx posy posz velx vely velz prevx prevy prevz "
                     "on_ground dead tex age max_age c d g h i j k")
SPAWN_HEADER = "#PARTICLES_SPAWN 1 " + JAR_SHA256
SPAWN_EXCLUDED = "#excluded max_age,c,d,g (sn.bs-derived; covered by the direct qm replay)"
SPAWN_ROW_HEADER = ("#row block meta index layer posx posy posz velx vely velz "
                    "tex gravity red green blue age")
RENDER_HEADER = "#PARTICLES_RENDER 1 " + JAR_SHA256
RENDER_SETUP = ("#setup partial=0.5 rotations=0.25,0.5,0.75,0.5,0.25 "
                "l=12.5 m=65.25 n=-3.75 brightness=1.0")
RENDER_ROW_HEADER = "#row type tick int_count ints_hex"

HEX64 = re.compile(r"[0-9a-f]{16}")
HEX32 = re.compile(r"[0-9a-f]{8}")
CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
BOOLEAN = re.compile(r"[01]")
INT_WORD = re.compile(r"[0-9a-f]{8}")

#: Native row order: type order, seed order, tick 0..100 (initial state + 100 ticks).
NATIVE_KEYS = tuple((kind, seed, tick) for kind in TYPES for seed in SEEDS for tick in range(TICKS + 1))
RENDER_KEYS = tuple((kind, tick) for kind in RENDER_TYPES for tick in RENDER_TICKS)

Capture = namedtuple("Capture", ("native", "spawn", "render", "native_rows", "spawn_rows", "render_rows"))


class ParticleError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def f64(value):
    return struct.pack(">d", value).hex()


def f32(value):
    return struct.pack(">f", value).hex()


# ------------------------------------------------------------------ JAR / classes / source

def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise ParticleError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise ParticleError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise ParticleError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise ParticleError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise ParticleError("pinned class SHA-256 mismatch: %s" % ",".join(wrong))
    return found


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise ParticleError("class file magic mismatch")
    count = struct.unpack(">H", data[8:10])[0]
    pool = {}
    position = 10
    index = 1
    while index < count:
        tag = data[position]
        position += 1
        if tag == 1:
            length = struct.unpack(">H", data[position:position + 2])[0]
            position += 2
            pool[index] = data[position:position + length]
            position += length
        elif tag in (7, 8, 16, 19, 20):
            position += 2
        elif tag == 15:
            position += 3
        elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
            position += 4
        elif tag in (5, 6):
            position += 8
            index += 1
        else:
            raise ParticleError("unsupported class constant pool tag %d" % tag)
        index += 1
    return pool, position


def source_file_attribute(data):
    """Extract the SourceFile attribute of one class file (u2 name index -> UTF-8)."""
    pool, position = _constant_pool(data)
    position += 6  # access_flags, this_class, super_class
    interfaces = struct.unpack(">H", data[position:position + 2])[0]
    position += 2 + 2 * interfaces
    for _ in range(2):  # fields, methods
        members = struct.unpack(">H", data[position:position + 2])[0]
        position += 2
        for _ in range(members):
            position += 6
            attributes = struct.unpack(">H", data[position:position + 2])[0]
            position += 2
            for _ in range(attributes):
                length = struct.unpack(">I", data[position + 2:position + 6])[0]
                position += 6 + length
    attributes = struct.unpack(">H", data[position:position + 2])[0]
    position += 2
    for _ in range(attributes):
        name = struct.unpack(">H", data[position:position + 2])[0]
        length = struct.unpack(">I", data[position + 2:position + 6])[0]
        if pool.get(name) == b"SourceFile":
            index = struct.unpack(">H", data[position + 6:position + 8])[0]
            return pool[index].decode("ascii")
        position += 6 + length
    return None


def source_files(jar):
    with zipfile.ZipFile(jar) as archive:
        return {name: source_file_attribute(archive.read(name + ".class")) for name in CLASS_NAMES}


def source_bytes():
    if not SOURCE.is_file():
        raise ParticleError("missing oracle source: " + str(SOURCE))
    return SOURCE.read_bytes()


# ------------------------------------------------------------------ strict TSV parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise ParticleError(label + " must be nonempty and <=16MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise ParticleError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise ParticleError(label + " requires final LF")
    if "\r" in text:
        raise ParticleError(label + " must use LF endings")
    return text[:-1].split("\n")


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise ParticleError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise ParticleError(context + ": integer outside domain")
    return value


def _hex(text, pattern, context):
    if not pattern.fullmatch(text):
        raise ParticleError(context + ": expected lowercase hex raw bits")
    return text


def _type(text, context):
    if text not in TYPES:
        raise ParticleError(context + ": unknown particle type %r" % text[:40])
    return text


def _columns(row, count, context):
    parts = row.split("\t")
    if len(parts) != count:
        raise ParticleError(context + ": wrong column count")
    return parts


def split_output(data):
    """Split oracle stdout into the native, spawn and render documents, byte exactly."""
    spawn = SPAWN_HEADER.encode("ascii")
    render = RENDER_HEADER.encode("ascii")
    first = data.find(spawn)
    second = data.find(render)
    if first < 0 or data.find(spawn, first + 1) >= 0:
        raise ParticleError("output must contain exactly one spawn header")
    if second < 0 or data.find(render, second + 1) >= 0 or second < first:
        raise ParticleError("output must contain exactly one render header after spawn")
    return data[:first], data[first:second], data[second:]


def parse_native(data):
    rows = _lines(data, "native TSV")
    if len(rows) < 2 or rows[0] != NATIVE_HEADER:
        raise ParticleError("native TSV header mismatch")
    if rows[1] != NATIVE_SCENARIO_HEADER:
        raise ParticleError("native scenario header mismatch")
    expected_scenarios = [(kind, seed) for kind in TYPES for seed in SEEDS]
    for number, expected in enumerate(expected_scenarios, 3):
        context = "scenario row %d" % number
        parts = _columns(rows[number - 1], 10, context)
        kind = _type(parts[0], context)
        seed = _int(parts[1], context, 0, (1 << 31) - 1)
        if (kind, seed) != expected:
            raise ParticleError(context + ": scenario outside the pinned order")
        for index, value in zip((2, 3, 4), (PIN_X, PIN_Y, PIN_Z)):
            if parts[index] != f64(value):
                raise ParticleError(context + ": position differs from the pin")
        for index, value in zip((5, 6, 7), (PIN_VX, PIN_VY, PIN_VZ)):
            if parts[index] != f64(value):
                raise ParticleError(context + ": motion differs from the pin")
        if _int(parts[8], context, 0, (1 << 31) - 1) != QM_TEXTURE:
            raise ParticleError(context + ": block texture differs from the pin")
        _hex(parts[9], HEX32, context)
        expected_gravity = QM_GRAVITY if kind == "qm" else "00000000"
        if parts[9] != expected_gravity:
            raise ParticleError(context + ": block gravity differs from the pin")
    position = 2 + len(expected_scenarios)
    if rows[position] != NATIVE_ROW_HEADER:
        raise ParticleError("native row header mismatch")
    body = rows[position + 1:]
    parsed = {}
    order = []
    for number, row in enumerate(body, position + 2):
        context = "native row %d" % number
        parts = _columns(row, 24, context)
        kind = _type(parts[0], context)
        seed = _int(parts[1], context, 0, (1 << 31) - 1)
        tick = _int(parts[2], context, 0, TICKS)
        for index in range(3, 12):
            _hex(parts[index], HEX64, context)
        for index in (12, 13):
            if not BOOLEAN.fullmatch(parts[index]):
                raise ParticleError(context + ": boolean is not 0/1")
        # xn.w_ derives b = 7 - age*8/max_age, which can be negative.
        _int(parts[14], context, -(1 << 31), (1 << 31) - 1)
        for index in (15, 16):
            _int(parts[index], context, 0, (1 << 31) - 1)
        for index in range(17, 24):
            _hex(parts[index], HEX32, context)
        key = (kind, seed, tick)
        if key in parsed:
            raise ParticleError(context + ": duplicate type/seed/tick row")
        if seed not in SEEDS:
            raise ParticleError(context + ": seed outside the audit scenario")
        parsed[key] = tuple(parts)
        order.append(key)
    expected = list(NATIVE_KEYS)
    if order != expected:
        missing = len(set(expected) - set(order))
        extra = len(set(order) - set(expected))
        raise ParticleError("native rows are not the exact ordered scenario set (missing=%d extra=%d)"
                            % (missing, extra))
    # Tick semantics: death is sticky and at least one row is still captured after it.
    for kind in TYPES:
        for seed in SEEDS:
            dead = [int(parsed[(kind, seed, tick)][13]) for tick in range(TICKS + 1)]
            if any(later < earlier for earlier, later in zip(dead, dead[1:])):
                raise ParticleError("dead flag is not sticky for %s/%d" % (kind, seed))
            if 1 not in dead:
                raise ParticleError("scenario never dies: %s/%d" % (kind, seed))
            if dead.index(1) >= TICKS:
                raise ParticleError("scenario dies only at the last tick: %s/%d" % (kind, seed))
    return parsed


def parse_spawn(data):
    rows = _lines(data, "spawn TSV")
    if len(rows) < 3 or rows[0] != SPAWN_HEADER:
        raise ParticleError("spawn TSV header mismatch")
    if rows[1] != SPAWN_EXCLUDED:
        raise ParticleError("spawn exclusion header mismatch")
    if rows[2] != SPAWN_ROW_HEADER:
        raise ParticleError("spawn row header mismatch")
    for name in SPAWN_EXCLUSIONS:
        if name in rows[2].split("\t"):
            raise ParticleError("spawn TSV contains an excluded sn.bs-derived column: " + name)
    body = rows[3:]
    expected_rows = len(SPAWN_BLOCKS) * SPAWN_PER_BLOCK
    if len(body) != expected_rows:
        raise ParticleError("spawn TSV must have exactly %d rows" % expected_rows)
    parsed = {}
    position = 0
    for block in SPAWN_BLOCKS:
        for index in range(SPAWN_PER_BLOCK):
            context = "spawn row %d" % (position + 4)
            parts = _columns(body[position], 16, context)
            actual_block = _int(parts[0], context, 0, 255)
            if actual_block != block:
                raise ParticleError(context + ": block order differs from the pin")
            if _int(parts[1], context, 0, 15) != QM_META:
                raise ParticleError(context + ": metadata differs from the pin")
            if _int(parts[2], context, 0, SPAWN_PER_BLOCK - 1) != index:
                raise ParticleError(context + ": spawn index is not 0..63 in order")
            if _int(parts[3], context, 0, 3) != SPAWN_LAYER:
                raise ParticleError(context + ": qm is not in layer 1")
            for column in range(4, 10):
                _hex(parts[column], HEX64, context)
            _int(parts[10], context, -(1 << 31), (1 << 31) - 1)
            _hex(parts[11], HEX32, context)
            for column in (12, 13, 14):
                _hex(parts[column], HEX32, context)
            _int(parts[15], context, 0, (1 << 31) - 1)
            x = struct.unpack(">d", bytes.fromhex(parts[4]))[0]
            y = struct.unpack(">d", bytes.fromhex(parts[5]))[0]
            z = struct.unpack(">d", bytes.fromhex(parts[6]))[0]
            if not (4.0 <= x < 5.0 and 64.0 <= y < 65.0 and 4.0 <= z < 5.0):
                raise ParticleError(context + ": particle is outside the spawned block")
            key = (block, index)
            if key in parsed:
                raise ParticleError(context + ": duplicate block/index row")
            parsed[key] = tuple(parts)
            position += 1
    return parsed


def parse_render(data):
    rows = _lines(data, "render TSV")
    if len(rows) < 3 or rows[0] != RENDER_HEADER:
        raise ParticleError("render TSV header mismatch")
    if rows[1] != RENDER_SETUP:
        raise ParticleError("render setup line mismatch")
    if rows[2] != RENDER_ROW_HEADER:
        raise ParticleError("render row header mismatch")
    parsed = {}
    order = []
    for number, row in enumerate(rows[3:], 4):
        context = "render row %d" % number
        parts = _columns(row, 4, context)
        kind = _type(parts[0], context)
        tick = _int(parts[1], context, 0, (1 << 31) - 1)
        count = _int(parts[2], context, 0, (1 << 20))
        if count != RENDER_INT_COUNT:
            raise ParticleError(context + ": render int count differs from the pin")
        if len(parts[3]) != count * 8 or any(not INT_WORD.fullmatch(parts[3][i:i + 8])
                                            for i in range(0, len(parts[3]), 8)):
            raise ParticleError(context + ": ints_hex is not exactly int_count lowercase hex words")
        key = (kind, tick)
        if key in parsed:
            raise ParticleError(context + ": duplicate type/tick row")
        if tick not in RENDER_TICKS:
            raise ParticleError(context + ": tick outside the audit scenario")
        parsed[key] = tuple(parts)
        order.append(key)
    if tuple(order) != RENDER_KEYS:
        raise ParticleError("render rows are not the exact ordered scenario set")
    return parsed


def parse_output(data):
    native_bytes, spawn_bytes, render_bytes = split_output(data)
    return Capture(native_bytes, spawn_bytes, render_bytes,
                   parse_native(native_bytes), parse_spawn(spawn_bytes), parse_render(render_bytes))


# ------------------------------------------------------------------ audit line

AUDIT_FIELDS = (
    "jar", "jar_size", "classes", "guard_classes", "bootstrap_bytes", "bootstrap_sha",
    "bootstrap_base64", "types", "seeds", "ticks_per_instance", "seeded_particles",
    "native_ticks", "render_ticks_executed", "stub_declared_methods",
    "spawn_blocks", "spawn_per_block", "render_ticks", "math_states",
    "bs_states", "stub_overrides", "output_sha256", "java_runtime", "java_vendor",
    "java_vm", "platform",
)


def _printable(value, context):
    if not value or len(value) > 300 or any(ord(ch) < 32 or ord(ch) > 126 for ch in value):
        raise ParticleError(context + ": malformed text")
    return value


def parse_audit(stderr):
    try:
        text = stderr.decode("ascii")
    except UnicodeDecodeError as error:
        raise ParticleError("audit line must be ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise ParticleError("audit line must be one LF-terminated line")
    rows = text[:-1].split("\n")
    if len(rows) != 1:
        raise ParticleError("unexpected stderr from the oracle")
    fields = rows[0].split("\t")
    if fields[:2] != ["PARTICLES_AUDIT", "1"]:
        raise ParticleError("audit line header mismatch")
    audit = {}
    for part in fields[2:]:
        if "=" not in part:
            raise ParticleError("malformed audit field")
        key, value = part.split("=", 1)
        if not key or key in audit:
            raise ParticleError("duplicate audit field " + key)
        audit[key] = value
    if set(audit) != set(AUDIT_FIELDS):
        raise ParticleError("audit field set differs")
    return audit


def _state_map(text, context):
    states = {}
    for item in text.split(","):
        key, _, state = item.partition(":")
        if not key or not re.fullmatch(r"[0-9a-f]{12}", state) or key in states:
            raise ParticleError(context + ": malformed seed state")
        states[key] = state
    return states


def validate_audit(audit, stdout, jar):
    if audit["jar"] != JAR_SHA256 or audit["jar_size"] != str(JAR_SIZE):
        raise ParticleError("audit JAR identity differs")
    expected_classes = "".join(name + ":" + CLASS_HASHES[name] + "," for name in CLASS_NAMES)
    if audit["classes"] != expected_classes:
        raise ParticleError("audit class hashes differ")
    if audit["guard_classes"] != str(len(CLASS_NAMES)):
        raise ParticleError("audit guarded class count differs")
    if audit["types"] != ",".join(TYPES) or audit["seeds"] != "0,1234":
        raise ParticleError("audit scenario lists differ")
    if audit["ticks_per_instance"] != str(TICKS):
        raise ParticleError("audit tick count differs")
    if audit["seeded_particles"] != str(len(TYPES) * len(SEEDS) * 2):
        raise ParticleError("audit seeded particle count differs")
    if audit["native_ticks"] != str(len(TYPES) * len(SEEDS) * TICKS):
        raise ParticleError("audit native tick count differs")
    if audit["render_ticks_executed"] != str(len(RENDER_TYPES) * sum(RENDER_TICKS)):
        raise ParticleError("audit render tick count differs")
    if audit["stub_declared_methods"] != "8":
        raise ParticleError("audit stub override count differs")
    if audit["spawn_blocks"] != ",".join(map(str, SPAWN_BLOCKS)):
        raise ParticleError("audit spawn blocks differ")
    if audit["spawn_per_block"] != str(SPAWN_PER_BLOCK):
        raise ParticleError("audit spawn count differs")
    if audit["render_ticks"] != ",".join(map(str, RENDER_TICKS)):
        raise ParticleError("audit render ticks differ")
    if _state_map(audit["math_states"], "audit math states") != SEED_STATES:
        raise ParticleError("audit Math.random states differ from the documented recipe")
    if _state_map(audit["bs_states"], "audit bs states") != SEED_STATES:
        raise ParticleError("audit sn.bs states differ from the documented recipe")
    if audit["stub_overrides"] != ("a(sn,eq):List;a(III)I;f(III):ln;e(III)I;a(IIIIII):Z;"
                                   "i(III):Z;c(III):F;a(IIII):F"):
        raise ParticleError("audit stub override list differs")
    if audit["output_sha256"] != sha256(stdout):
        raise ParticleError("audit output hash differs from stdout")
    for name in ("java_runtime", "java_vendor", "java_vm", "platform"):
        _printable(audit[name], "audit " + name)
    bootstrap_bytes = _int(audit["bootstrap_bytes"], "audit bootstrap", 0, (1 << 31) - 1)
    try:
        bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    except ValueError as error:
        raise ParticleError("audit bootstrap is not base64") from error
    if len(bootstrap) != bootstrap_bytes or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise ParticleError("audit bootstrap capture differs")
    if not re.fullmatch(r"[0-9a-f]{64}", audit["bootstrap_sha"]):
        raise ParticleError("audit bootstrap SHA is malformed")
    if not Path(jar).is_file():
        raise ParticleError("pinned client JAR vanished")
    return audit


# ------------------------------------------------------------------ live capture

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise ParticleError("javac unavailable")
    source = source_bytes()
    if not source:
        raise ParticleError("empty oracle source")
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise ParticleError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, timeout=JVM_TIMEOUT, add_opens=ADD_OPENS):
    java = shutil.which("java")
    if java is None:
        raise ParticleError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx512m"]
    for flag in add_opens:
        command += ["--add-opens", flag]
    command += ["-cp", os.pathsep.join((str(classes), str(jar))), "ParticleOracle", str(jar)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise ParticleError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if b"Traceback" in result.stderr:
        raise ParticleError(label + " printed a traceback")
    if not result.stdout:
        raise ParticleError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="particles-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, timeout)
        second = _run_jvm(jar, classes, timeout)
        _require_clean(first, "particle oracle")
        _require_clean(second, "particle oracle")
        if first.stdout != second.stdout:
            raise ParticleError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise ParticleError("two JVM runs produced different audit lines")
        return first.stdout, first.stderr


# ------------------------------------------------------------------ manifest / fixtures

def jar_source(jar):
    if Path(jar).resolve() == DEFAULT_JAR.resolve():
        return JAR_SOURCE
    return str(Path(jar).resolve())


def build_manifest(jar, stdout, stderr):
    capture = parse_output(stdout)
    audit = validate_audit(parse_audit(stderr), stdout, jar)
    return {
        "schema_version": 1,
        "suite": "particles",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": jar_source(jar),
        "class_sha256": dict(CLASS_HASHES),
        "subclass_inventory": {
            "direct": {name: list(DIRECT_SUBCLASSES[name]) for name in DIRECT_SUBCLASSES},
            "indirect": {name: {"extends": value["extends"],
                               "constructors": list(value["constructors"])}
                         for name, value in INDIRECT_SUBCLASSES.items()},
        },
        "source_file": SOURCE_FILE,
        "driver_facts": dict(DRIVER_FACTS),
        "scenario": {
            "types": list(TYPES),
            "seeds": list(SEEDS),
            "ticks_per_instance": TICKS,
            "position_hex": [f64(PIN_X), f64(PIN_Y), f64(PIN_Z)],
            "motion_hex": [f64(PIN_VX), f64(PIN_VY), f64(PIN_VZ)],
            "qm_block_id": QM_BLOCK_ID,
            "qm_texture": QM_TEXTURE,
            "qm_meta": QM_META,
            "qm_gravity_hex": QM_GRAVITY,
            "spawn_origin": list(SPAWN_ORIGIN),
            "spawn_blocks": list(SPAWN_BLOCKS),
            "spawn_per_block": SPAWN_PER_BLOCK,
            "spawn_layer": SPAWN_LAYER,
            "render_types": list(RENDER_TYPES),
            "render_ticks": list(RENDER_TICKS),
            "render_partial_hex": f32(0.5),
            "render_rotations_hex": [f32(value) for value in (0.25, 0.5, 0.75, 0.5, 0.25)],
            "render_lmn_hex": [f64(12.5), f64(65.25), f64(-3.75)],
            "render_int_count": RENDER_INT_COUNT,
            "render_vertices": RENDER_VERTS,
            "vertex_words": VERTEX_WORDS,
        },
        "jvm": {
            "runs": 2,
            "outputs_identical": True,
            "timeout_seconds": JVM_TIMEOUT,
            "add_opens": list(ADD_OPENS),
        },
        "java_runtime": {
            "version": audit["java_runtime"],
            "vendor": audit["java_vendor"],
            "vm": audit["java_vm"],
            "platform": audit["platform"],
        },
        "seeding_recipe": json.loads(json.dumps(SEEDING_RECIPE)),
        "stub_overrides": list(STUB_OVERRIDES),
        "exclusions": {"spawn": list(SPAWN_EXCLUSIONS)},
        "bootstrap": {
            "bytes": len(base64.b64decode(audit["bootstrap_base64"])),
            "sha256": audit["bootstrap_sha"],
            "base64": audit["bootstrap_base64"],
        },
        "row_counts": {
            "native": len(capture.native_rows),
            "spawn": len(capture.spawn_rows),
            "render": len(capture.render_rows),
            "scenarios": len(TYPES) * len(SEEDS),
            "ticks_per_instance": TICKS,
        },
        "output_sha256": sha256(stdout),
        "audit_line_sha256": sha256(stderr),
        "native_tsv_sha256": sha256(capture.native),
        "spawn_tsv_sha256": sha256(capture.spawn),
        "render_tsv_sha256": sha256(capture.render),
        "oracle_source_sha256": sha256(source_bytes()),
        "capture_command": "python3 tools/oracle/particles_audit.py --jar %s --write" % JAR_SOURCE,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance_text(manifest):
    scenario = manifest["scenario"]
    lines = [
        "# Particle native fixtures (PRESENT-002-C01)",
        "",
        "Native capture of the original Beta 1.7.3 client classes `xw` (EntityFX base)",
        "and the direct subclasses `xn`, `qu`, `gy`, `qm`, plus the `dn` EffectRenderer",
        "block-destroy spawn and the `nw` tessellator billboard buffers, driven by",
        "`tools/oracle/src/ParticleOracle.java`. The oracle calls the real constructors,",
        "`xw.w_()`, `dn.a(IIIII)` and `xw.a(nw,...)`; no particle formula is re-implemented.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)." % (manifest["jar_sha256"], manifest["jar_size"]),
        "",
        "## Capture protocol",
        "",
        "- `StubWorld extends fd` is allocated with `Unsafe.allocateInstance` and overrides",
        "  exactly eight world methods (all air, full brightness); no native world",
        "  constructor is called.",
        "- Two independent native RNG streams: the `java.util.Random` behind",
        "  `Math.random()` seeded by reflection, and `sn.bs` seeded by the probe override",
        "  of the already-empty native hook `xw.b()V`.",
        ("- Seeds for both streams: %s (per scenario). `dn.d` is `new Random(0)` per "
         "block-destroy scenario and `Math.random()` is seeded 0 there too.") % ", ".join(map(str, scenario["seeds"])),
        "- Requires `--add-opens java.base/java.lang=ALL-UNNAMED` and",
        "  `--add-opens java.base/java.util=ALL-UNNAMED`; replay control only.",
        "",
        "## Row order and pins",
        "",
        "`native.tsv`: type order %s, then seed order %s, then tick 0..%d"
        % (", ".join(scenario["types"]), ", ".join(map(str, scenario["seeds"])), scenario["ticks_per_instance"]),
        "(initial state plus %d `w_()` calls, always even after `be` turns true)."
        % scenario["ticks_per_instance"],
        "Constructor pin: position (0.5, 64.5, 0.5), motion (0.1, 0.2, 0.3); `qm` uses",
        "`uu.m[%d]`, texture %d, metadata %d."
        % (scenario["qm_block_id"], scenario["qm_texture"], scenario["qm_meta"]),
        "",
        "`spawn.tsv`: fresh `dn` per block id %s, `dn.d = new Random(0)`,"
        % ", ".join(map(str, scenario["spawn_blocks"])),
        "`dn.a(4, 64, 4, id, 0)`; %d `qm` rows per id, all in layer %d."
        % (scenario["spawn_per_block"], scenario["spawn_layer"]),
        "Excluded `sn.bs`-derived columns: %s (covered by the direct `qm` replay)."
        % ", ".join(manifest["exclusions"]["spawn"]),
        "",
        "`render.tsv`: `nw.a.b()` then `xw.a(nw.a, ...)` for types %s at ticks %s,"
        % (", ".join(scenario["render_types"]), ", ".join(map(str, scenario["render_ticks"]))),
        "partial 0.5, rotations (0.25, 0.5, 0.75, 0.5, 0.25), `xw.l/m/n` = 12.5/65.25/-3.75.",
        "Each row pins the vertex int count and the full int buffer as lowercase hex words",
        "(%d vertices x %d words). The private `nw.w` in-progress flag is cleared between"
        % (scenario["render_vertices"], scenario["vertex_words"]),
        "rows; `nw.a()` (the GL draw) is never called.",
        "",
        "All floating values are raw bits (f64 16 hex digits, f32 8 hex digits); ints are",
        "canonical decimal and booleans are `0`/`1`.",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "jar                 %s" % manifest["jar_sha256"],
        "oracle source       %s" % manifest["oracle_source_sha256"],
        "native.tsv          %s" % manifest["native_tsv_sha256"],
        "spawn.tsv           %s" % manifest["spawn_tsv_sha256"],
        "render.tsv          %s" % manifest["render_tsv_sha256"],
        "oracle stdout       %s" % manifest["output_sha256"],
        "audit line          %s" % manifest["audit_line_sha256"],
        "bootstrap stdout    %s" % manifest["bootstrap"]["sha256"],
        "```",
        "",
        "## Limits",
        "",
        "- Four `EntityFX` types and one constructor variant each; the other direct",
        "  subclasses and `sy` are audited by class hash only.",
        "- The world stub is all air: no collision, liquid, fire or light scenarios.",
        "- Block-destroy particles cannot have `sn.bs` seeded inside `dn`; `max_age`, `c`,",
        "  `d`, `g` are excluded there and covered only by the direct `qm` replay.",
        "- Geometry only, not pixel parity: no atlas sampling, blend order, fog, depth or",
        "  lighting; no audio claim of any kind.",
        "- The oracle protocol uses `Unsafe`, a subclass seeding hook and reflection; it is",
        "  not a claim about native gameplay randomness.",
        "",
    ]
    return "\n".join(lines)


def check_fixtures(manifest, capture):
    native_path = FIXTURE / "native.tsv"
    spawn_path = FIXTURE / "spawn.tsv"
    render_path = FIXTURE / "render.tsv"
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (native_path, spawn_path, render_path, audit_path, provenance_path):
        if not path.is_file():
            raise ParticleError("missing fixture " + str(path))
    if native_path.read_bytes() != capture.native:
        raise ParticleError("native.tsv differs from the live capture")
    if spawn_path.read_bytes() != capture.spawn:
        raise ParticleError("spawn.tsv differs from the live capture")
    if render_path.read_bytes() != capture.render:
        raise ParticleError("render.tsv differs from the live capture")
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise ParticleError("audit.json field set differs")
    for key in manifest:
        if key == "java_runtime":
            if set(stored[key]) != set(manifest[key]):
                raise ParticleError("audit.json java_runtime fields differ")
            for name, value in stored[key].items():
                _printable(value, "audit.json java_runtime." + name)
        elif stored[key] != manifest[key]:
            raise ParticleError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise ParticleError("provenance.md differs from the manifest")
    return capture


def check_live(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ParticleError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    return manifest, check_fixtures(manifest, parse_output(stdout))


def write_fixtures(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ParticleError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    # live_capture returns only after two byte-identical JVM runs.
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    capture = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "native.tsv").write_bytes(capture.native)
    (FIXTURE / "spawn.tsv").write_bytes(capture.spawn)
    (FIXTURE / "render.tsv").write_bytes(capture.render)
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    return manifest, check_fixtures(manifest, capture)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--write", action="store_true", help="capture fixtures once after two identical JVM runs")
    parser.add_argument("--timeout", type=float, default=JVM_TIMEOUT, help="per-JVM timeout in seconds")
    args = parser.parse_args(argv)
    try:
        manifest, capture = (write_fixtures if args.write else check_live)(jar=args.jar, timeout=args.timeout)
        print("PASS: %d native rows (%d types x %d seeds x %d ticks), %d spawn rows, %d render rows"
              % (len(capture.native_rows), len(TYPES), len(SEEDS), TICKS + 1,
                 len(capture.spawn_rows), len(capture.render_rows)))
        print("native.tsv  " + manifest["native_tsv_sha256"])
        print("spawn.tsv   " + manifest["spawn_tsv_sha256"])
        print("render.tsv  " + manifest["render_tsv_sha256"])
        print("audit.json  " + sha256(manifest_bytes(manifest)))
        return 0
    except (ParticleError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
