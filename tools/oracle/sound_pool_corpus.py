#!/usr/bin/env python3
"""PRESENT-003-C01 native SoundPool oracle: strict TSV, pins and live capture.

The reference is the original Beta 1.7.3 client JAR driven by
SoundPoolOracle: the real ``hr`` (SoundPool) normalizes registered file names
through ``hr.a(String,File)`` and picks entries through ``hr.a(String)`` and
``hr.a()`` with its own ``java.util.Random`` seeded by reflection. Nothing here
re-implements a normalization or selection formula; the fixtures are native
output and every consumer must reproduce them exactly.

Modes:
  (default)  strict offline check of tests/fixtures/sound_pool/;
  --live     compile and run the oracle twice, require byte-identical stdout
             and audit line, then compare with the pinned fixtures;
  --write    same capture protocol, then write the fixtures (never on a
             mismatch between the two JVM runs).

The oracle never touches a world or a save. This checker only reads the pinned
JAR, the oracle source and tests/fixtures/sound_pool/; the oracle writes dummy
.ogg files into the git-ignored artifacts/sound_pool/files directory.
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
SOURCE = ROOT / "tools/oracle/src/SoundPoolOracle.java"
FIXTURE = ROOT / "tests/fixtures/sound_pool"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"
WORK_DIR = ROOT / "artifacts/sound_pool/files"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

CLASS_HASHES = {
    "hr": "f87b416b2b4455bcf7afe3e8246ea73c3d51cc01a7fe4ce9f309ffe41b393f3d",
    "bh": "6e34bbd27375393016cd279f3ebc399d3465bc9778588f50a816e4cb614dfe2a",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
}
CLASS_NAMES = tuple(CLASS_HASHES)
SOURCE_FILE = "SourceFile"
METHOD_DESCRIPTORS = (
    "hr.<init>()V;hr.a(Ljava/lang/String;Ljava/io/File;)Lbh;;hr.a(Ljava/lang/String;)Lbh;;"
    "hr.a()Lbh;;bh.<init>(Ljava/lang/String;Ljava/net/URL;)V"
)

# Registered in this exact order by the oracle (real dummy files under WORK_DIR).
FILES = (
    "sound/mob/pig/say1.ogg",
    "sound/mob/pig/say2.ogg",
    "sound/mob/pig/say3.ogg",
    "sound/mob/pig/death.ogg",
    "sound/random/click.ogg",
    "sound/ambient/cave/cave1.ogg",
    "sound/step/grass1.ogg",
    "sound/mob/pig/say1x.ogg",
    "sound/mob/pig/say12.ogg",
    "Sound/Mob/Pig/Say1.OGG",
    "foo.bar.ogg",
    "a/b/c/d/e.ogg",
    "sound//double.ogg",
    "sound/music/calm1.ogg",
)
REJECTS = ("sound/mob/pig/noext", "123.ogg", ".ogg")
NO_STRIP_FILE = "sound/mob/pig/say9.ogg"
REGISTRATION_ORDER = FILES + (NO_STRIP_FILE,)
SELECT_KEY = "sound.mob.pig.say"
ABSENT_KEY = "sound.mob.pig.absent"
SEEDS = (0, 1, 1234)
CALLS = 8
REJECT_EXCEPTION = "java.lang.StringIndexOutOfBoundsException"

# Native normalization pins (observed hr map keys, not a Python reimplementation).
EXPECTED_NORMALIZED = {
    "sound/mob/pig/say1.ogg": SELECT_KEY,
    "sound/mob/pig/say2.ogg": SELECT_KEY,
    "sound/mob/pig/say3.ogg": SELECT_KEY,
    "sound/mob/pig/death.ogg": "sound.mob.pig.death",
    "sound/random/click.ogg": "sound.random.click",
    "sound/ambient/cave/cave1.ogg": "sound.ambient.cave.cave",
    "sound/step/grass1.ogg": "sound.step.grass",
    "sound/mob/pig/say1x.ogg": "sound.mob.pig.say1x",
    "sound/mob/pig/say12.ogg": SELECT_KEY,
    "Sound/Mob/Pig/Say1.OGG": "Sound.Mob.Pig.Say",
    "foo.bar.ogg": "foo",
    "a/b/c/d/e.ogg": "a.b.c.d.e",
    "sound//double.ogg": "sound..double",
    "sound/music/calm1.ogg": "sound.music.calm",
    NO_STRIP_FILE: "sound.mob.pig.say9",
}
EXPECTED_MAP_SIZES = {
    "Sound.Mob.Pig.Say": 1,
    "a.b.c.d.e": 1,
    "foo": 1,
    "sound..double": 1,
    "sound.ambient.cave.cave": 1,
    "sound.mob.pig.death": 1,
    "sound.mob.pig.say": 4,
    "sound.mob.pig.say1x": 1,
    "sound.mob.pig.say9": 1,
    "sound.music.calm": 1,
    "sound.random.click": 1,
    "sound.step.grass": 1,
}

NATIVE_HEADER = "#SOUND_POOL_NATIVE 1 " + JAR_SHA256
ROW_HEADER = "#row kind input seed call output normalized ordinal"
KINDS = (
    "probe_empty_global", "probe_empty_select", "norm", "reject",
    "norm_no_strip", "probe_missing", "select", "global",
)

ADD_OPENS = ()
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 180
MAX_BYTES = 8 * 1024 * 1024

CANONICAL_INT = re.compile(r"0|[1-9][0-9]*")
SHA = re.compile(r"[0-9a-f]{64}")
KEY_TEXT = re.compile(r"[A-Za-z0-9._-]+")

Row = namedtuple("Row", ("kind", "input", "seed", "call", "output", "normalized", "ordinal"))
Capture = namedtuple("Capture", ("native", "rows"))


class SoundPoolError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# ------------------------------------------------------------------ JAR / classes / source

def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise SoundPoolError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise SoundPoolError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise SoundPoolError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise SoundPoolError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise SoundPoolError("pinned class SHA-256 mismatch: %s" % ",".join(wrong))
    return found


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise SoundPoolError("class file magic mismatch")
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
            raise SoundPoolError("unsupported class constant pool tag %d" % tag)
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
        raise SoundPoolError("missing oracle source: " + str(SOURCE))
    return SOURCE.read_bytes()


# ------------------------------------------------------------------ strict TSV parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise SoundPoolError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise SoundPoolError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise SoundPoolError(label + " requires final LF")
    if "\r" in text:
        raise SoundPoolError(label + " must use LF endings")
    return text[:-1].split("\n")


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise SoundPoolError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise SoundPoolError(context + ": integer outside domain")
    return value


def _key(text, context):
    if not KEY_TEXT.fullmatch(text):
        raise SoundPoolError(context + ": malformed normalized key %r" % text[:40])
    return text


def _dash(parts, indexes, context):
    for index in indexes:
        if parts[index] != "-":
            raise SoundPoolError(context + ": expected '-' in column %d" % index)


def _expected_scaffold():
    """Exact ordered (kind, input, seed, call) scenario driven by the oracle."""
    items = [("probe_empty_global", "-", "-", "-"),
             ("probe_empty_select", SELECT_KEY, "-", "-")]
    items += [("norm", name, "-", "-") for name in FILES]
    items += [("reject", name, "-", "-") for name in REJECTS]
    items += [("norm_no_strip", NO_STRIP_FILE, "-", "-"),
              ("probe_missing", ABSENT_KEY, "-", "-")]
    for seed in SEEDS:
        for call in range(CALLS):
            items.append(("select", SELECT_KEY, str(seed), str(call)))
        for call in range(CALLS):
            items.append(("global", "-", str(seed), str(call)))
    return items


def _validate_row(parts, number):
    context = "native row %d" % number
    kind = parts[0]
    if kind not in KINDS:
        raise SoundPoolError(context + ": unknown row kind")
    seed, call = parts[2], parts[3]
    if kind == "norm":
        if parts[1] not in FILES:
            raise SoundPoolError(context + ": unknown registered file")
        _dash(parts, (2, 3, 6), context)
        if parts[4] != "ok" or parts[5] != EXPECTED_NORMALIZED[parts[1]]:
            raise SoundPoolError(context + ": normalization differs from the native pin")
    elif kind == "norm_no_strip":
        if parts[1] != NO_STRIP_FILE:
            raise SoundPoolError(context + ": wrong no-strip file")
        _dash(parts, (2, 3, 6), context)
        if parts[4] != "ok" or parts[5] != EXPECTED_NORMALIZED[NO_STRIP_FILE]:
            raise SoundPoolError(context + ": no-strip normalization differs from the native pin")
    elif kind == "reject":
        if parts[1] not in REJECTS:
            raise SoundPoolError(context + ": unknown rejected name")
        _dash(parts, (2, 3, 5, 6), context)
        if parts[4] != REJECT_EXCEPTION:
            raise SoundPoolError(context + ": rejected name did not throw the pinned exception")
    elif kind == "probe_empty_global":
        if (parts[1], parts[4]) != ("-", "null"):
            raise SoundPoolError(context + ": empty global probe differs")
        _dash(parts, (2, 3, 5, 6), context)
    elif kind == "probe_empty_select":
        if (parts[1], parts[4]) != (SELECT_KEY, "null"):
            raise SoundPoolError(context + ": empty map probe differs")
        _dash(parts, (2, 3, 5, 6), context)
    elif kind == "probe_missing":
        if (parts[1], parts[4]) != (ABSENT_KEY, "null"):
            raise SoundPoolError(context + ": absent-key probe differs")
        _dash(parts, (2, 3, 5, 6), context)
    elif kind == "select":
        if parts[1] != SELECT_KEY:
            raise SoundPoolError(context + ": select probe uses a different key")
        _int(seed, context, 0, (1 << 31) - 1)
        _int(call, context, 0, CALLS - 1)
        if parts[5] != "-":
            raise SoundPoolError(context + ": select row carries a normalized key")
        if parts[4] not in FILES:
            raise SoundPoolError(context + ": selected entry is not a registered file")
        ordinal = _int(parts[6], context, 0, len(FILES) - 1)
        if ordinal != FILES.index(parts[4]):
            raise SoundPoolError(context + ": selected entry ordinal differs from registration order")
        if EXPECTED_NORMALIZED[parts[4]] != SELECT_KEY:
            raise SoundPoolError(context + ": selected entry is outside the selected pool")
    elif kind == "global":
        if parts[1] != "-":
            raise SoundPoolError(context + ": global row carries a key")
        _int(seed, context, 0, (1 << 31) - 1)
        _int(call, context, 0, CALLS - 1)
        if parts[5] != "-":
            raise SoundPoolError(context + ": global row carries a normalized key")
        if parts[4] not in REGISTRATION_ORDER:
            raise SoundPoolError(context + ": global entry is not a registered file")
        ordinal = _int(parts[6], context, 0, len(REGISTRATION_ORDER) - 1)
        if ordinal != REGISTRATION_ORDER.index(parts[4]):
            raise SoundPoolError(context + ": global entry ordinal differs from registration order")


def parse_native(data):
    lines = _lines(data, "native TSV")
    if len(lines) < 2 or lines[0] != NATIVE_HEADER:
        raise SoundPoolError("native TSV header mismatch")
    if lines[1] != ROW_HEADER:
        raise SoundPoolError("native TSV row header mismatch")
    rows = []
    for number, line in enumerate(lines[2:], 3):
        parts = line.split("\t")
        if len(parts) != 7:
            raise SoundPoolError("native row %d: wrong column count" % number)
        _validate_row(parts, number)
        rows.append(Row(*parts))
    scaffold = _expected_scaffold()
    observed = [(row.kind, row.input, row.seed, row.call) for row in rows]
    if observed != scaffold:
        missing = len(set(scaffold) - set(observed))
        extra = len(set(observed) - set(scaffold))
        raise SoundPoolError(
            "native rows are not the exact ordered scenario (missing=%d extra=%d)" % (missing, extra))
    _validate_sequences(rows)
    return rows


def _validate_sequences(rows):
    """Seeded blocks must differ across seeds, otherwise the seed never reached hr.c."""
    by_kind = {"select": {}, "global": {}}
    for row in rows:
        if row.kind in by_kind:
            by_kind[row.kind].setdefault(int(row.seed), []).append(row.output)
    for kind, sequences in by_kind.items():
        for seed in SEEDS:
            if len(sequences.get(seed, [])) != CALLS:
                raise SoundPoolError("%s sequence for seed %d is incomplete" % (kind, seed))
        distinct = {tuple(sequences[seed]) for seed in SEEDS}
        if len(distinct) != len(SEEDS):
            raise SoundPoolError("%s sequences do not depend on the seed" % kind)


def validate_map_sizes(rows):
    sizes = {}
    for row in rows:
        if row.kind in ("norm", "norm_no_strip"):
            sizes[row.normalized] = sizes.get(row.normalized, 0) + 1
    if sizes != EXPECTED_MAP_SIZES:
        raise SoundPoolError("normalized map sizes differ from the native pin")
    return sizes


def parse_output(data):
    return Capture(data, parse_native(data))


def row_counts(rows):
    counts = {"total": len(rows), "norm": 0, "reject": 0, "no_strip": 0,
              "probe": 0, "select": 0, "global": 0}
    for row in rows:
        if row.kind == "norm":
            counts["norm"] += 1
        elif row.kind == "reject":
            counts["reject"] += 1
        elif row.kind == "norm_no_strip":
            counts["no_strip"] += 1
        elif row.kind.startswith("probe"):
            counts["probe"] += 1
        elif row.kind in ("select", "global"):
            counts[row.kind] += 1
    return counts


# ------------------------------------------------------------------ audit line

AUDIT_FIELDS = (
    "jar", "jar_size", "classes", "method_descriptors", "guard_classes", "bootstrap_bytes",
    "bootstrap_sha", "bootstrap_base64", "files", "rejected_names", "registrations",
    "map_keys", "map_sizes", "seeds", "calls_per_block", "select_calls", "global_calls",
    "next_int_calls", "shadow_verified", "null_results", "probe_rows", "reject_rows",
    "no_strip_rows", "output_sha256", "java_runtime", "java_vendor", "java_vm", "platform",
)


def _printable(value, context):
    if not value or len(value) > 300 or any(ord(ch) < 32 or ord(ch) > 126 for ch in value):
        raise SoundPoolError(context + ": malformed text")
    return value


def parse_audit(stderr):
    try:
        text = stderr.decode("ascii")
    except UnicodeDecodeError as error:
        raise SoundPoolError("audit line must be ASCII") from error
    if not text.endswith("\n") or "\r" in text:
        raise SoundPoolError("audit line must be one LF-terminated line")
    rows = text[:-1].split("\n")
    if len(rows) != 1:
        raise SoundPoolError("unexpected stderr from the oracle")
    fields = rows[0].split("\t")
    if fields[:2] != ["SOUND_POOL_AUDIT", "1"]:
        raise SoundPoolError("audit line header mismatch")
    audit = {}
    for part in fields[2:]:
        if "=" not in part:
            raise SoundPoolError("malformed audit field")
        key, value = part.split("=", 1)
        if not key or key in audit:
            raise SoundPoolError("duplicate audit field " + key)
        audit[key] = value
    if set(audit) != set(AUDIT_FIELDS):
        raise SoundPoolError("audit field set differs")
    return audit


def map_sizes_text():
    return ",".join(key + ":" + str(value) for key, value in sorted(EXPECTED_MAP_SIZES.items()))


def validate_audit(audit, stdout):
    if audit["jar"] != JAR_SHA256 or audit["jar_size"] != str(JAR_SIZE):
        raise SoundPoolError("audit JAR identity differs")
    expected_classes = "".join(name + ":" + CLASS_HASHES[name] + "," for name in CLASS_NAMES)
    if audit["classes"] != expected_classes:
        raise SoundPoolError("audit class hashes differ")
    if audit["method_descriptors"] != METHOD_DESCRIPTORS:
        raise SoundPoolError("audit method descriptors differ")
    if audit["guard_classes"] != str(len(CLASS_NAMES)):
        raise SoundPoolError("audit guarded class count differs")
    if audit["files"] != str(len(FILES)) or audit["rejected_names"] != str(len(REJECTS)):
        raise SoundPoolError("audit file counts differ")
    if audit["registrations"] != str(len(FILES) + 1):
        raise SoundPoolError("audit registration count differs")
    if audit["map_keys"] != str(len(EXPECTED_MAP_SIZES)) or audit["map_sizes"] != map_sizes_text():
        raise SoundPoolError("audit map sizes differ from the native pin")
    if audit["seeds"] != ",".join(str(seed) for seed in SEEDS) or audit["calls_per_block"] != str(CALLS):
        raise SoundPoolError("audit scenario differs")
    if audit["select_calls"] != str(len(SEEDS) * CALLS) or audit["global_calls"] != str(len(SEEDS) * CALLS):
        raise SoundPoolError("audit selection counts differ")
    if audit["next_int_calls"] != str(2 * len(SEEDS) * CALLS) or audit["shadow_verified"] != audit["next_int_calls"]:
        raise SoundPoolError("audit shadow verification differs")
    if audit["null_results"] != "3" or audit["probe_rows"] != "3":
        raise SoundPoolError("audit null/probe counts differ")
    if audit["reject_rows"] != str(len(REJECTS)) or audit["no_strip_rows"] != "1":
        raise SoundPoolError("audit reject/no-strip counts differ")
    if audit["output_sha256"] != sha256(stdout):
        raise SoundPoolError("audit output hash differs from stdout")
    for name in ("java_runtime", "java_vendor", "java_vm", "platform"):
        _printable(audit[name], "audit " + name)
    bootstrap_bytes = _int(audit["bootstrap_bytes"], "audit bootstrap", 0, (1 << 31) - 1)
    try:
        bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    except ValueError as error:
        raise SoundPoolError("audit bootstrap is not base64") from error
    if len(bootstrap) != bootstrap_bytes or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise SoundPoolError("audit bootstrap capture differs")
    if not SHA.fullmatch(audit["bootstrap_sha"]):
        raise SoundPoolError("audit bootstrap SHA is malformed")
    return audit


# ------------------------------------------------------------------ live capture

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise SoundPoolError("javac unavailable")
    source = source_bytes()
    if not source:
        raise SoundPoolError("empty oracle source")
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise SoundPoolError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, work, timeout=JVM_TIMEOUT):
    java = shutil.which("java")
    if java is None:
        raise SoundPoolError("java unavailable")
    Path(work).mkdir(parents=True, exist_ok=True)
    command = [java, "-XX:-UsePerfData", "-Xmx512m"]
    command += ["-cp", os.pathsep.join((str(classes), str(jar))), "SoundPoolOracle", str(jar), str(work)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise SoundPoolError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if b"Traceback" in result.stderr:
        raise SoundPoolError(label + " printed a traceback")
    if not result.stdout:
        raise SoundPoolError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT, work=WORK_DIR):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="sound-pool-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, work, timeout)
        second = _run_jvm(jar, classes, work, timeout)
        _require_clean(first, "sound pool oracle")
        _require_clean(second, "sound pool oracle")
        if first.stdout != second.stdout:
            raise SoundPoolError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise SoundPoolError("two JVM runs produced different audit lines")
        return first.stdout, first.stderr


# ------------------------------------------------------------------ manifest / fixtures

def jar_source(jar):
    if Path(jar).resolve() == DEFAULT_JAR.resolve():
        return JAR_SOURCE
    return str(Path(jar).resolve())


def build_manifest(jar, stdout, stderr):
    capture = parse_output(stdout)
    sizes = validate_map_sizes(capture.rows)
    if sizes != EXPECTED_MAP_SIZES:
        raise SoundPoolError("map sizes differ from the native pin")
    audit = validate_audit(parse_audit(stderr), stdout)
    counts = row_counts(capture.rows)
    return {
        "schema_version": 1,
        "suite": "sound_pool",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": jar_source(jar),
        "class_sha256": dict(CLASS_HASHES),
        "source_file": SOURCE_FILE,
        "method_descriptors": METHOD_DESCRIPTORS,
        "registration_order": list(FILES),
        "rejected_names": list(REJECTS),
        "no_strip_file": NO_STRIP_FILE,
        "select_key": SELECT_KEY,
        "absent_key": ABSENT_KEY,
        "map_sizes": dict(EXPECTED_MAP_SIZES),
        "scenario": {
            "seeds": list(SEEDS),
            "calls_per_block": CALLS,
            "select_calls": len(SEEDS) * CALLS,
            "global_calls": len(SEEDS) * CALLS,
            "next_int_calls": 2 * len(SEEDS) * CALLS,
        },
        "row_counts": counts,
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
        "bootstrap": {
            "bytes": len(base64.b64decode(audit["bootstrap_base64"])),
            "sha256": audit["bootstrap_sha"],
            "base64": audit["bootstrap_base64"],
        },
        "output_sha256": sha256(stdout),
        "native_tsv_sha256": sha256(stdout),
        "audit_line_sha256": sha256(stderr),
        "oracle_source_sha256": sha256(source_bytes()),
        "capture_command": "python3 tools/oracle/sound_pool_corpus.py --jar %s --live --write" % JAR_SOURCE,
    }


MANIFEST_FIELDS = (
    "schema_version", "suite", "jar_sha256", "jar_size", "jar_source", "class_sha256",
    "source_file", "method_descriptors", "registration_order", "rejected_names",
    "no_strip_file", "select_key", "absent_key", "map_sizes", "scenario", "row_counts",
    "jvm", "java_runtime", "bootstrap", "output_sha256", "native_tsv_sha256",
    "audit_line_sha256", "oracle_source_sha256", "capture_command",
)


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def parse_manifest(data):
    try:
        manifest = json.loads(data.decode("ascii"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise SoundPoolError("audit.json is not ASCII JSON") from error
    if not isinstance(manifest, dict) or set(manifest) != set(MANIFEST_FIELDS):
        raise SoundPoolError("audit.json field set differs")
    return manifest


def validate_manifest(manifest, native_bytes):
    if manifest["schema_version"] != 1 or manifest["suite"] != "sound_pool":
        raise SoundPoolError("audit.json schema/suite differs")
    if manifest["jar_sha256"] != JAR_SHA256 or manifest["jar_size"] != JAR_SIZE:
        raise SoundPoolError("audit.json JAR identity differs")
    if manifest["class_sha256"] != CLASS_HASHES:
        raise SoundPoolError("audit.json class hashes differ")
    if manifest["source_file"] != SOURCE_FILE or manifest["method_descriptors"] != METHOD_DESCRIPTORS:
        raise SoundPoolError("audit.json source/descriptors differ")
    if manifest["registration_order"] != list(FILES) or manifest["rejected_names"] != list(REJECTS):
        raise SoundPoolError("audit.json registration order differs")
    if manifest["no_strip_file"] != NO_STRIP_FILE or manifest["select_key"] != SELECT_KEY:
        raise SoundPoolError("audit.json scenario keys differ")
    if manifest["absent_key"] != ABSENT_KEY or manifest["map_sizes"] != EXPECTED_MAP_SIZES:
        raise SoundPoolError("audit.json map sizes differ")
    scenario = {"seeds": list(SEEDS), "calls_per_block": CALLS,
                "select_calls": len(SEEDS) * CALLS, "global_calls": len(SEEDS) * CALLS,
                "next_int_calls": 2 * len(SEEDS) * CALLS}
    if manifest["scenario"] != scenario:
        raise SoundPoolError("audit.json scenario differs")
    capture = parse_output(native_bytes)
    if manifest["row_counts"] != row_counts(capture.rows):
        raise SoundPoolError("audit.json row counts differ")
    if manifest["jvm"]["runs"] != 2 or manifest["jvm"]["outputs_identical"] is not True:
        raise SoundPoolError("audit.json JVM protocol differs")
    if manifest["jvm"]["add_opens"] != list(ADD_OPENS):
        raise SoundPoolError("audit.json add-opens differs")
    if set(manifest["java_runtime"]) != {"version", "vendor", "vm", "platform"}:
        raise SoundPoolError("audit.json java_runtime fields differ")
    for name, value in manifest["java_runtime"].items():
        _printable(value, "audit.json java_runtime." + name)
    bootstrap = manifest["bootstrap"]
    try:
        raw = base64.b64decode(bootstrap["base64"], validate=True)
    except ValueError as error:
        raise SoundPoolError("audit.json bootstrap is not base64") from error
    if len(raw) != bootstrap["bytes"] or sha256(raw) != bootstrap["sha256"]:
        raise SoundPoolError("audit.json bootstrap capture differs")
    if manifest["native_tsv_sha256"] != sha256(native_bytes):
        raise SoundPoolError("audit.json native TSV hash differs")
    if manifest["output_sha256"] != sha256(native_bytes):
        raise SoundPoolError("audit.json output hash differs from native TSV")
    if not SHA.fullmatch(manifest["audit_line_sha256"]) or not SHA.fullmatch(manifest["oracle_source_sha256"]):
        raise SoundPoolError("audit.json provenance hashes are malformed")
    if not manifest["capture_command"].startswith("python3 tools/oracle/sound_pool_corpus.py"):
        raise SoundPoolError("audit.json capture command differs")
    return manifest


def provenance_text(manifest):
    lines = [
        "# Sound-pool native fixture (PRESENT-003-C01)",
        "",
        "Native capture of the original Beta 1.7.3 client `hr` (SoundPool), `bh`",
        "(SoundPoolEntry) and `kv` (GameSettings) classes, driven by",
        "`tools/oracle/src/SoundPoolOracle.java`. The oracle constructs a real `hr`",
        "and calls its real `a(String,File)`, `a(String)` and `a()` methods; no",
        "normalization or selection formula is re-implemented in Python.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)." % (manifest["jar_sha256"], manifest["jar_size"]),
        "",
        "## Capture protocol",
        "",
        "- A real `hr` is fed dummy `.ogg` files in this registration order:",
        "",
    ]
    lines += ["  - `%s` -> `%s`" % (name, EXPECTED_NORMALIZED[name]) for name in FILES]
    lines += [
        "",
        "- Rejected names (the original `hr` throws before registering): %s."
        % ", ".join("`%s`" % name for name in REJECTS),
        "- One file is registered with the public `hr.b` digit-stripping flag set to false:",
        "  `%s` -> `%s`." % (NO_STRIP_FILE, EXPECTED_NORMALIZED[NO_STRIP_FILE]),
        "- The private `hr.c` `java.util.Random` is seeded by reflection with 0, 1, 1234.",
        "- Per seed: 8 `hr.a(String)` calls on `%s`, then a fresh seed and 8 `hr.a()` calls."
        % SELECT_KEY,
        "- Every choice is cross-checked against a fresh `new Random(seed)` advanced with the",
        "  same bounds read from the real native lists; no `--add-opens` is needed because",
        "  `setSeed` is public and the class is in the unnamed module.",
        "",
        "## Row order",
        "",
        "`native.tsv` is one 7-column table (`kind input seed call output normalized ordinal`):",
        "empty-pool probes, normalization rows in registration order, reject rows, the no-strip",
        "row, the absent-key probe, then per seed 8 select and 8 global rows.",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "jar                 %s" % manifest["jar_sha256"],
        "oracle source       %s" % manifest["oracle_source_sha256"],
        "native.tsv          %s" % manifest["native_tsv_sha256"],
        "oracle stdout       %s" % manifest["output_sha256"],
        "audit line          %s" % manifest["audit_line_sha256"],
        "```",
        "",
        "## Limits",
        "",
        "- Only `hr`, `bh` and `kv` are guarded; `kv` is pinned but not instantiated",
        "  (its constructor needs a Minecraft instance).",
        "- Seeded replay is an oracle protocol, not the game's unseeded random order.",
        "- No audio output, mixing, streaming, distance attenuation or music is claimed;",
        "  the pinned JAR contains no sound files.",
        "- The client JAR is read-only; no world or save is read or written.",
        "",
    ]
    return "\n".join(lines)


def check_fixtures(manifest, capture):
    native_path = FIXTURE / "native.tsv"
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (native_path, audit_path, provenance_path):
        if not path.is_file():
            raise SoundPoolError("missing fixture " + str(path))
    if native_path.read_bytes() != capture.native:
        raise SoundPoolError("native.tsv differs from the live capture")
    stored = parse_manifest(audit_path.read_bytes())
    validate_manifest(stored, capture.native)
    if set(stored) != set(manifest):
        raise SoundPoolError("audit.json field set differs")
    for key in manifest:
        if key == "java_runtime":
            if set(stored[key]) != set(manifest[key]):
                raise SoundPoolError("audit.json java_runtime fields differ")
            for name, value in stored[key].items():
                _printable(value, "audit.json java_runtime." + name)
        elif stored[key] != manifest[key]:
            raise SoundPoolError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise SoundPoolError("provenance.md differs from the manifest")
    return capture


def check_pinned():
    native_path = FIXTURE / "native.tsv"
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (native_path, audit_path, provenance_path):
        if not path.is_file():
            raise SoundPoolError("missing fixture " + str(path))
    capture = parse_output(native_path.read_bytes())
    validate_map_sizes(capture.rows)
    manifest = validate_manifest(parse_manifest(audit_path.read_bytes()), capture.native)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise SoundPoolError("provenance.md differs from the manifest")
    return manifest, capture


def check_live(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise SoundPoolError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    return manifest, check_fixtures(manifest, parse_output(stdout))


def write_fixtures(root=ROOT, jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise SoundPoolError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    # live_capture returns only after two byte-identical JVM runs.
    stdout, stderr = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout, stderr)
    capture = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "native.tsv").write_bytes(capture.native)
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    return manifest, check_fixtures(manifest, capture)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--live", action="store_true", help="run the oracle twice and compare with fixtures")
    parser.add_argument("--write", action="store_true", help="capture fixtures once after two identical JVM runs")
    parser.add_argument("--timeout", type=float, default=JVM_TIMEOUT, help="per-JVM timeout in seconds")
    args = parser.parse_args(argv)
    try:
        if args.write:
            manifest, capture = write_fixtures(jar=args.jar, timeout=args.timeout)
        elif args.live:
            manifest, capture = check_live(jar=args.jar, timeout=args.timeout)
        else:
            manifest, capture = check_pinned()
        counts = row_counts(capture.rows)
        print("PASS: %d native rows (%d norm, %d reject, %d no-strip, %d probe, %d select, %d global)"
              % (counts["total"], counts["norm"], counts["reject"], counts["no_strip"],
                 counts["probe"], counts["select"], counts["global"]))
        print("native.tsv  " + manifest["native_tsv_sha256"])
        print("audit.json  " + sha256(manifest_bytes(manifest)))
        return 0
    except (SoundPoolError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
