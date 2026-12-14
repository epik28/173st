#!/usr/bin/env python3
"""PRESENT-001-C01 native texture-animation frame oracle: strict TSV and pins.

The reference is the original Beta 1.7.3 client JAR driven by
TextureAnimationOracle: the six original aw subclasses (cg, if, hs, sd, vs, oh)
run their real aw.a()V frame math for three Math.random() replay seeds and 64
frames. Nothing here re-implements an animation formula; the fixtures are
native output and every consumer must reproduce them exactly.

The oracle never touches a world or a save. This checker only reads the pinned
JAR, the oracle source and tests/fixtures/texture_animation/; temporary
compilation output lives in a fresh temporary directory.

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
SOURCE = ROOT / "tools/oracle/src/TextureAnimationOracle.java"
FIXTURE = ROOT / "tests/fixtures/texture_animation"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

CLASS_HASHES = {
    "aw": "695f1e3fd4c330e301ea8033311c66996848b7d6276abf5227c2a56357d6ca84",
    "cg": "262fd80785fa6215833924be4c8026fd57d2b27e71453313d17071f5fb015e53",
    "hs": "3fb413cf0292fda5629a87d905febf94de807dbca6af1bd69b724e571159ced1",
    "if": "b8aafc7fda23eebc659cde0555aa1affcaf5e9de6986b1ae6ef83da38400f193",
    "oh": "4a1bb3476c9c5b35ea123938bbaf3df78df22ecb1a87a1fefb2ea668900d5efc",
    "sd": "6fe0556978168ab5c5a17269177cdec6dd8d13c527bdaf630e87eb7b47a32f22",
    "vs": "6c4a7bdd32bac90ebb0d0a2d6934258ef3e54ca2fd162986d79d98ee03c71343",
    "ji": "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
}
CLASS_NAMES = tuple(CLASS_HASHES)
SOURCE_FILE = "SourceFile"

TYPES = ("cg", "if", "hs", "sd", "vs", "oh")
SEEDS = (0, 1, 1234)
FRAME_COUNT = 64
SD_ICON_ARGUMENT = 0
HS_RANDOM_SEED = 100
PINNED_ICONS = {"cg": 237, "if": 238, "hs": 14, "sd": 31, "vs": 205, "oh": 206}
# Native row order: type order above, seed order above, frame ascending.
PINNED_FRAMES = (
    ("cg", 1234, 0),
    ("cg", 1234, 63),
    ("if", 1234, 0),
    ("hs", 1234, 0),
    ("hs", 1234, 31),
    ("sd", 1234, 0),
    ("sd", 1234, 63),
    ("vs", 1234, 0),
    ("vs", 1234, 63),
    ("oh", 1234, 0),
)
NATIVE_KEYS = tuple((kind, seed, frame) for kind in TYPES for seed in SEEDS for frame in range(FRAME_COUNT))

NATIVE_HEADER = "#TEXTURE_ANIMATION_NATIVE 1 " + JAR_SHA256
NATIVE_ROW_HEADER = "#row type seed frame icon image_sha256"
FRAMES_HEADER = "#TEXTURE_ANIMATION_FRAMES 1 " + JAR_SHA256
FRAMES_ROW_HEADER = "#row type seed frame image_hex"

ADD_OPENS = ("java.base/java.lang=ALL-UNNAMED", "java.base/java.util=ALL-UNNAMED")
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 180
MAX_BYTES = 8 * 1024 * 1024
RANDOM_MULTIPLIER = 0x5DEECE66D
RANDOM_MASK = (1 << 48) - 1
METHOD_DESCRIPTORS = (
    "aw.<init>(int)V;aw.a()V;aw.a(ji)V;ji.a()V;ji.a(aw)V;in.a(F)F;in.b(F)F;"
    "hs.<init>()V;sd.<init>(int)V"
)
DRIVER_FACTS = {
    "ji_a_call_site": "net/minecraft/client/Minecraft.k()V calls ji.a()V once per rendered frame",
    "aw_c_assignment": "ji.a()V sets aw.c = kv.g before aw.a()V",
    "aw_frame_math": "aw.a()V",
    "aw_upload": "aw.a(Lji)V (not executed: needs LWJGL/OpenGL)",
}
SEEDING_RECIPE = {
    "holder": "java.lang.Math$RandomNumberGeneratorHolder.randomNumberGenerator",
    "steps": [
        "read the static java.util.Random behind Math.random() (--add-opens java.base/java.lang)",
        "call Random.setSeed(seed) with the scenario seed",
        "read java.util.Random.seed and haveNextNextGaussian (--add-opens java.base/java.util)",
        "compare both with a fresh new Random(seed) and reject a mismatch",
    ],
    "verified_state": "(seed ^ 0x5DEECE66D) & ((1 << 48) - 1)",
    "seed_states": {
        str(seed): "%012x" % ((seed ^ RANDOM_MULTIPLIER) & RANDOM_MASK) for seed in SEEDS
    },
    "hs_note": "hs creates its own new java.util.Random(100L) in its constructor and ignores the Math.random() seed",
    "scope": "replay control only; not a claim about the game's unseeded random order",
}

SHA = re.compile(r"[0-9a-f]{64}")
FULL_IMAGE_HEX = re.compile(r"[0-9a-f]{2048}")
CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
SEED_STATE = re.compile(r"[0-9a-f]{12}")

Capture = namedtuple("Capture", ("native", "frames", "rows", "images"))


class TextureAnimationError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# ------------------------------------------------------------------ JAR / classes / source

def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise TextureAnimationError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise TextureAnimationError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise TextureAnimationError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise TextureAnimationError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise TextureAnimationError("pinned class SHA-256 mismatch: %s" % ",".join(wrong))
    return found


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise TextureAnimationError("class file magic mismatch")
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
            raise TextureAnimationError("unsupported class constant pool tag %d" % tag)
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
        raise TextureAnimationError("missing oracle source: " + str(SOURCE))
    return SOURCE.read_bytes()


# ------------------------------------------------------------------ strict TSV parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise TextureAnimationError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise TextureAnimationError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise TextureAnimationError(label + " requires final LF")
    if "\r" in text:
        raise TextureAnimationError(label + " must use LF endings")
    return text[:-1].split("\n")


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise TextureAnimationError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise TextureAnimationError(context + ": integer outside domain")
    return value


def _type(text, context):
    if text not in TYPES:
        raise TextureAnimationError(context + ": unknown texture type %r" % text[:40])
    return text


def split_output(data):
    """Split oracle stdout into the native and full-frame documents, byte exactly."""
    marker = FRAMES_HEADER.encode("ascii")
    first = data.find(marker)
    if first < 0 or data.find(marker, first + 1) >= 0:
        raise TextureAnimationError("output must contain exactly one frames header")
    return data[:first], data[first:]


def parse_native(data):
    rows = _lines(data, "native TSV")
    if len(rows) < 2 or rows[0] != NATIVE_HEADER:
        raise TextureAnimationError("native TSV header mismatch")
    if rows[1] != NATIVE_ROW_HEADER:
        raise TextureAnimationError("native TSV row header mismatch")
    body = rows[2:]
    parsed = {}
    order = []
    for number, row in enumerate(body, 3):
        context = "native row %d" % number
        parts = row.split("\t")
        if len(parts) != 5:
            raise TextureAnimationError(context + ": wrong column count")
        kind = _type(parts[0], context)
        seed = _int(parts[1], context, 0, (1 << 31) - 1)
        frame = _int(parts[2], context, 0, (1 << 31) - 1)
        icon = _int(parts[3], context, 0, 255)
        digest = parts[4]
        if not SHA.fullmatch(digest):
            raise TextureAnimationError(context + ": expected 64 lowercase hex SHA-256")
        key = (kind, seed, frame)
        if key in parsed:
            raise TextureAnimationError(context + ": duplicate type/seed/frame row")
        if seed not in SEEDS:
            raise TextureAnimationError(context + ": seed outside the audit scenario")
        if frame >= FRAME_COUNT:
            raise TextureAnimationError(context + ": frame outside the audit scenario")
        if icon != PINNED_ICONS[kind]:
            raise TextureAnimationError(context + ": icon mismatch for " + kind)
        parsed[key] = (icon, digest)
        order.append(key)
    expected = list(NATIVE_KEYS)
    if order != expected:
        missing = len(set(expected) - set(order))
        extra = len(set(order) - set(expected))
        raise TextureAnimationError(
            "native rows are not the exact ordered scenario set (missing=%d extra=%d)" % (missing, extra))
    return parsed


def parse_frames(data, native_rows):
    rows = _lines(data, "frames TSV")
    if len(rows) < 2 or rows[0] != FRAMES_HEADER:
        raise TextureAnimationError("frames TSV header mismatch")
    if rows[1] != FRAMES_ROW_HEADER:
        raise TextureAnimationError("frames TSV row header mismatch")
    parsed = {}
    order = []
    for number, row in enumerate(rows[2:], 3):
        context = "frames row %d" % number
        parts = row.split("\t")
        if len(parts) != 4:
            raise TextureAnimationError(context + ": wrong column count")
        kind = _type(parts[0], context)
        seed = _int(parts[1], context, 0, (1 << 31) - 1)
        frame = _int(parts[2], context, 0, (1 << 31) - 1)
        key = (kind, seed, frame)
        if key in parsed:
            raise TextureAnimationError(context + ": duplicate type/seed/frame row")
        if key not in PINNED_FRAMES:
            raise TextureAnimationError(context + ": frame is not pinned by the audit scenario")
        if not FULL_IMAGE_HEX.fullmatch(parts[3]):
            raise TextureAnimationError(context + ": expected 2048 lowercase hex image digits")
        image = bytes.fromhex(parts[3])
        if len(image) != 1024:
            raise TextureAnimationError(context + ": image is not 1024 bytes")
        if sha256(image) != native_rows[key][1]:
            raise TextureAnimationError(context + ": full image does not match the native frame SHA")
        parsed[key] = image
        order.append(key)
    if tuple(order) != PINNED_FRAMES:
        raise TextureAnimationError("frames rows are not the exact ordered pinned set")
    return parsed


def parse_output(data):
    native_bytes, frames_bytes = split_output(data)
    rows = parse_native(native_bytes)
    images = parse_frames(frames_bytes, rows)
    return Capture(native_bytes, frames_bytes, rows, images)


def validate_semantics(capture):
    """hs owns a fixed Random(100L); all three seeds must replay identical frames."""
    for frame in range(FRAME_COUNT):
        digests = {capture.rows[("hs", seed, frame)][1] for seed in SEEDS}
        icons = {capture.rows[("hs", seed, frame)][0] for seed in SEEDS}
        if len(digests) != 1 or len(icons) != 1:
            raise TextureAnimationError("hs is not seed-independent at frame %d" % frame)


# ------------------------------------------------------------------ audit line

AUDIT_FIELDS = (
    "jar", "jar_size", "classes", "method_descriptors", "guard_classes", "bootstrap_bytes",
    "bootstrap_sha", "bootstrap_base64", "types", "seeds", "frames_per_instance", "instances",
    "ticks", "sd_icon_argument", "hs_random_seed", "icons", "seed_states", "seed_state_verified",
    "output_sha256", "java_runtime", "java_vendor", "java_vm", "platform",
)


def _printable(value, context):
    if not value or len(value) > 300 or any(ord(ch) < 32 or ord(ch) > 126 for ch in value):
        raise TextureAnimationError(context + ": malformed text")
    return value


def parse_audit(stderr):
    try:
        text = stderr.decode("ascii")
    except UnicodeDecodeError as error:
        raise TextureAnimationError("audit line must be ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise TextureAnimationError("audit line must be one LF-terminated line")
    rows = text[:-1].split("\n")
    if len(rows) != 1:
        raise TextureAnimationError("unexpected stderr from the oracle")
    fields = rows[0].split("\t")
    if fields[:2] != ["TEXTURE_ANIMATION_AUDIT", "1"]:
        raise TextureAnimationError("audit line header mismatch")
    audit = {}
    for part in fields[2:]:
        if "=" not in part:
            raise TextureAnimationError("malformed audit field")
        key, value = part.split("=", 1)
        if not key or key in audit:
            raise TextureAnimationError("duplicate audit field " + key)
        audit[key] = value
    if set(audit) != set(AUDIT_FIELDS):
        raise TextureAnimationError("audit field set differs")
    return audit


def validate_audit(audit, stdout, jar):
    if audit["jar"] != JAR_SHA256 or audit["jar_size"] != str(JAR_SIZE):
        raise TextureAnimationError("audit JAR identity differs")
    expected_classes = "".join(name + ":" + CLASS_HASHES[name] + "," for name in CLASS_NAMES)
    if audit["classes"] != expected_classes:
        raise TextureAnimationError("audit class hashes differ")
    if audit["method_descriptors"] != METHOD_DESCRIPTORS:
        raise TextureAnimationError("audit method descriptors differ")
    if audit["guard_classes"] != str(len(CLASS_NAMES)):
        raise TextureAnimationError("audit guarded class count differs")
    if audit["types"] != ",".join(TYPES) or audit["seeds"] != "0,1,1234":
        raise TextureAnimationError("audit scenario lists differ")
    if audit["frames_per_instance"] != str(FRAME_COUNT):
        raise TextureAnimationError("audit frame count differs")
    if audit["instances"] != str(len(TYPES) * len(SEEDS)) or audit["ticks"] != str(len(NATIVE_KEYS)):
        raise TextureAnimationError("audit instance/tick counts differ")
    if audit["sd_icon_argument"] != str(SD_ICON_ARGUMENT) or audit["hs_random_seed"] != str(HS_RANDOM_SEED):
        raise TextureAnimationError("audit sd/hs arguments differ")
    icons = ",".join(kind + ":" + str(PINNED_ICONS[kind]) for kind in TYPES)
    if audit["icons"] != icons:
        raise TextureAnimationError("audit icons differ from the pinned registry")
    states = {}
    for item in audit["seed_states"].split(","):
        seed, _, state = item.partition(":")
        if not seed or not SEED_STATE.fullmatch(state) or seed in states:
            raise TextureAnimationError("malformed seed state")
        states[seed] = state
    expected_states = SEEDING_RECIPE["seed_states"]
    if states != expected_states:
        raise TextureAnimationError("audit seed states differ from the documented recipe")
    if audit["seed_state_verified"] != str(len(TYPES) * len(states)):
        raise TextureAnimationError("audit seed verification count differs")
    if audit["output_sha256"] != sha256(stdout):
        raise TextureAnimationError("audit output hash differs from stdout")
    for name in ("java_runtime", "java_vendor", "java_vm", "platform"):
        _printable(audit[name], "audit " + name)
    bootstrap_bytes = _int(audit["bootstrap_bytes"], "audit bootstrap", 0, (1 << 31) - 1)
    try:
        bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    except ValueError as error:
        raise TextureAnimationError("audit bootstrap is not base64") from error
    if len(bootstrap) != bootstrap_bytes or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise TextureAnimationError("audit bootstrap capture differs")
    if not SHA.fullmatch(audit["bootstrap_sha"]):
        raise TextureAnimationError("audit bootstrap SHA is malformed")
    if not Path(jar).is_file():
        raise TextureAnimationError("pinned client JAR vanished")
    return audit


# ------------------------------------------------------------------ live capture

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise TextureAnimationError("javac unavailable")
    source = source_bytes()
    if not source:
        raise TextureAnimationError("empty oracle source")
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise TextureAnimationError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, timeout=JVM_TIMEOUT, add_opens=ADD_OPENS):
    java = shutil.which("java")
    if java is None:
        raise TextureAnimationError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx512m"]
    for flag in add_opens:
        command += ["--add-opens", flag]
    command += ["-cp", os.pathsep.join((str(classes), str(jar))), "TextureAnimationOracle", str(jar)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise TextureAnimationError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if b"Traceback" in result.stderr:
        raise TextureAnimationError(label + " printed a traceback")
    if not result.stdout:
        raise TextureAnimationError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="texture-animation-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, timeout)
        second = _run_jvm(jar, classes, timeout)
        _require_clean(first, "texture animation oracle")
        _require_clean(second, "texture animation oracle")
        if first.stdout != second.stdout:
            raise TextureAnimationError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise TextureAnimationError("two JVM runs produced different audit lines")
        return first.stdout, first.stderr


# ------------------------------------------------------------------ manifest / fixtures

def jar_source(jar):
    if Path(jar).resolve() == DEFAULT_JAR.resolve():
        return JAR_SOURCE
    return str(Path(jar).resolve())


def build_manifest(jar, stdout, stderr):
    capture = parse_output(stdout)
    validate_semantics(capture)
    audit = validate_audit(parse_audit(stderr), stdout, jar)
    return {
        "schema_version": 1,
        "suite": "texture_animation",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": jar_source(jar),
        "class_sha256": dict(CLASS_HASHES),
        "source_file": SOURCE_FILE,
        "driver_facts": dict(DRIVER_FACTS),
        "scenario": {
            "types": list(TYPES),
            "seeds": list(SEEDS),
            "frames": [0, FRAME_COUNT - 1],
            "frames_per_instance": FRAME_COUNT,
            "instances": len(TYPES) * len(SEEDS),
            "ticks": len(NATIVE_KEYS),
            "sd_icon_argument": SD_ICON_ARGUMENT,
            "hs_random_seed": HS_RANDOM_SEED,
        },
        "pinned_icons": {kind: PINNED_ICONS[kind] for kind in TYPES},
        "pinned_full_frames": [list(row) for row in PINNED_FRAMES],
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
        "bootstrap": {
            "bytes": len(base64.b64decode(audit["bootstrap_base64"])),
            "sha256": audit["bootstrap_sha"],
            "base64": audit["bootstrap_base64"],
        },
        "row_counts": {
            "native": len(capture.rows),
            "frames": len(capture.images),
            "types": len(TYPES),
            "seeds": len(SEEDS),
            "frames_per_instance": FRAME_COUNT,
        },
        "output_sha256": sha256(stdout),
        "audit_line_sha256": sha256(stderr),
        "native_tsv_sha256": sha256(capture.native),
        "frames_tsv_sha256": sha256(capture.frames),
        "oracle_source_sha256": sha256(source_bytes()),
        "capture_command": "python3 tools/oracle/texture_animation_audit.py --jar %s --write" % JAR_SOURCE,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance_text(manifest):
    lines = [
        "# Texture-animation native frame fixture (PRESENT-001-C01)",
        "",
        "Native capture of the original Beta 1.7.3 client classes `aw` (TextureFX base)",
        "and its six subclasses `cg`, `if`, `hs`, `sd`, `vs`, `oh`, driven by",
        "`tools/oracle/src/TextureAnimationOracle.java`. The oracle calls the real",
        "`aw.a()V` frame math through reflection; no animation formula is re-implemented.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)." % (manifest["jar_sha256"], manifest["jar_size"]),
        "",
        "## Capture protocol",
        "",
        "- One fresh instance per (type, seed), `sd(0)` for the flame.",
        "- 64 `aw.a()` calls per instance; SHA-256 of the 1024-byte `aw.a` image after each call.",
        "- Seeds for the `java.util.Random` behind `Math.random()`: 0, 1, 1234.",
        "- `hs` owns `new java.util.Random(100L)` in its constructor and is seed-independent.",
        "- `--add-opens java.base/java.lang=ALL-UNNAMED` and",
        "  `--add-opens java.base/java.util=ALL-UNNAMED` are required for the seeding protocol.",
        "",
        "## Row order",
        "",
        "`native.tsv`: type order %s, then seed order %s, then frame 0..63."
        % (", ".join(manifest["scenario"]["types"]), ", ".join(map(str, manifest["scenario"]["seeds"]))),
        "",
        "`frames.tsv`: full 1024-byte images for these (type, seed, frame) rows, in native row order:",
        "",
    ]
    lines += ["- `%s\t%d\t%d`" % tuple(row) for row in manifest["pinned_full_frames"]]
    lines += [
        "",
        "## Pinned icons",
        "",
        "```text",
    ]
    lines += ["%s %d" % (kind, manifest["pinned_icons"][kind]) for kind in manifest["scenario"]["types"]]
    lines += [
        "```",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "jar                 %s" % manifest["jar_sha256"],
        "oracle source       %s" % manifest["oracle_source_sha256"],
        "native.tsv          %s" % manifest["native_tsv_sha256"],
        "frames.tsv          %s" % manifest["frames_tsv_sha256"],
        "oracle stdout       %s" % manifest["output_sha256"],
        "audit line          %s" % manifest["audit_line_sha256"],
        "```",
        "",
        "## Limits",
        "",
        "- Only the six pinned animated-texture classes are covered; no renderer, atlas",
        "  upload, visual or audio parity is claimed.",
        "- The seeded replay is an oracle protocol, not the game's unseeded random order.",
        "- The client JAR is read-only; no world or save is read or written.",
        "",
    ]
    return "\n".join(lines)


def check_fixtures(manifest, capture):
    native_path = FIXTURE / "native.tsv"
    frames_path = FIXTURE / "frames.tsv"
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (native_path, frames_path, audit_path, provenance_path):
        if not path.is_file():
            raise TextureAnimationError("missing fixture " + str(path))
    if native_path.read_bytes() != capture.native:
        raise TextureAnimationError("native.tsv differs from the live capture")
    if frames_path.read_bytes() != capture.frames:
        raise TextureAnimationError("frames.tsv differs from the live capture")
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise TextureAnimationError("audit.json field set differs")
    for key in manifest:
        if key == "java_runtime":
            if set(stored[key]) != set(manifest[key]):
                raise TextureAnimationError("audit.json java_runtime fields differ")
            for name, value in stored[key].items():
                _printable(value, "audit.json java_runtime." + name)
        elif stored[key] != manifest[key]:
            raise TextureAnimationError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise TextureAnimationError("provenance.md differs from the manifest")
    return capture


def check_live(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise TextureAnimationError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    return manifest, check_fixtures(manifest, parse_output(stdout))


def write_fixtures(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise TextureAnimationError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    # live_capture returns only after two byte-identical JVM runs.
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    capture = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "native.tsv").write_bytes(capture.native)
    (FIXTURE / "frames.tsv").write_bytes(capture.frames)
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
        print("PASS: %d native rows (%d types x %d seeds x %d frames), %d full frames"
              % (len(capture.rows), len(TYPES), len(SEEDS), FRAME_COUNT, len(capture.images)))
        print("native.tsv  " + manifest["native_tsv_sha256"])
        print("frames.tsv  " + manifest["frames_tsv_sha256"])
        print("audit.json  " + sha256(manifest_bytes(manifest)))
        return 0
    except (TextureAnimationError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
