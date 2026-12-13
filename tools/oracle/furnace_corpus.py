#!/usr/bin/env python3
"""SURVIVAL-001-C01 native furnace corpus: strict TSV parsing and pinned fixtures.

The reference is the original Beta 1.7.3 client JAR observed through
FurnaceOracle. Nothing here re-implements a furnace formula; the fixture is the
native output and every consumer must reproduce it exactly.
"""

import argparse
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
SOURCE = ROOT / "tools/oracle/src/FurnaceOracle.java"
FIXTURE = ROOT / "tests/fixtures/furnace"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
INPUT_SHA256 = "3f55cc589ffff2d96677f8e899a3970a50b2c983e2f21ee9a8ee04b8828960e6"

CLASS_NAMES = ("sk", "ow", "ey", "iz", "gm", "uu", "tc", "fd")
INPUT_HEADER = "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks"
NATIVE_HEADER = (
    "case\ttick\tburn_before\tburn_after\tcook_before\tcook_after\tcurrent_before\tcurrent_after"
    "\tslot0_before\tslot0_after\tslot1_before\tslot1_after\tslot2_before\tslot2_after"
    "\tcan_before\tcan_after\tevents"
)
REGISTRY_HEADER = "kind\tkey\tresult_id\tresult_count\tresult_damage\tticks"

MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
STACK = re.compile(r"[0-9]+,[0-9]+,[0-9]+")
SHA = re.compile(r"[0-9a-f]{64}")
EVENT = re.compile(r"set_block=-?[0-9]+|set_meta=-?[0-9]+|set_te|mark_dirty")

AUDIT_HEADER = "FURNACE_NATIVE_AUDIT\t1"
MODES = ("ticks", "registry")
REQUIRED_AUDIT = (
    "mode", "jar", "jar_size", "code_source", "java_runtime", "java_vendor", "platform",
    "classes", "method_descriptors", "sk_constructors", "native_world_constructors",
    "synthetic_fd_allocations", "synthetic_fd_ctor_calls", "save_access", "save_api_calls",
    "n_calls", "l_direct_calls", "k_calls", "fuel_ticks_calls", "ey_a_calls",
    "ey_a_int_calls", "recipe_map_entries", "fuel_probes", "fuel_rows", "recipe_rows",
    "get_meta_calls", "get_te_calls", "set_block_calls", "set_meta_calls", "set_te_calls",
    "mark_dirty_calls", "bootstrap_bytes", "bootstrap_sha", "bootstrap_base64",
    "output_sha256",
)
COUNTER_KEYS = (
    "sk_constructors", "n_calls", "l_direct_calls", "k_calls", "fuel_ticks_calls",
    "ey_a_calls", "ey_a_int_calls", "recipe_map_entries", "fuel_probes", "fuel_rows",
    "recipe_rows", "get_meta_calls", "get_te_calls", "set_block_calls", "set_meta_calls",
    "set_te_calls", "mark_dirty_calls",
)

# Canonical tick corpus: exactly the rows pinned by the SURVIVAL-001 card.
CASES = (
    ("empty_100", 0, 0, 0, None, None, None, 0, 100),
    ("fuel_only_coal", 0, 0, 0, None, (263, 1, 0), None, 0, 1605),
    ("iron_one_coal", 0, 0, 0, (15, 1, 0), (263, 1, 0), None, 0, 205),
    ("iron_three_coal", 0, 0, 0, (15, 3, 0), (263, 1, 0), None, 0, 605),
    ("partial_fuel_out", 1, 100, 1600, (15, 1, 0), None, None, 0, 1),
    ("partial_refuel", 0, 100, 0, (15, 1, 0), (263, 1, 0), None, 0, 1),
    ("cook_complete", 100, 199, 1600, (15, 1, 0), None, None, 0, 1),
    ("output_full", 0, 0, 0, (15, 1, 0), (263, 1, 0), (265, 64, 0), 0, 205),
    ("output_different", 0, 0, 0, (15, 1, 0), (263, 1, 0), (266, 1, 0), 0, 205),
    ("output_same_damage", 0, 0, 0, (15, 1, 0), (263, 1, 0), (265, 1, 1), 0, 205),
    ("input_stack_one", 0, 0, 0, (15, 1, 0), (263, 1, 0), None, 0, 200),
    ("input_stack_multi", 0, 0, 0, (15, 3, 0), (263, 1, 0), None, 0, 600),
    ("remote_world", 10, 199, 1600, (15, 1, 0), (263, 1, 0), None, 1, 1),
    ("lit_on", 0, 0, 0, (15, 1, 0), (263, 1, 0), None, 0, 1),
    ("lit_off", 1, 0, 0, None, None, None, 0, 1),
    ("lit_stays", 2, 0, 1600, (15, 1, 0), (263, 1, 0), None, 0, 1),
    ("refuel_while_burning", 1, 0, 100, (15, 1, 0), (263, 1, 0), None, 0, 1),
)

TICK_FIELDS = 17
NATIVE_FIELDS = 17
REGISTRY_FIELDS = 6


class FurnaceError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def stack_text(value):
    return "-" if value is None else "%d,%d,%d" % value


def input_bytes():
    rows = [INPUT_HEADER]
    for case in CASES:
        case_id, burn, cook, current, slot0, slot1, slot2, remote, ticks = case
        rows.append("\t".join((case_id, str(burn), str(cook), str(current),
                               stack_text(slot0), stack_text(slot1), stack_text(slot2),
                               str(remote), str(ticks))))
    return ("\n".join(rows) + "\n").encode("ascii")


def pinned_jar(path):
    path = Path(path).resolve()
    if not path.is_file() or sha256(path.read_bytes()) != JAR_SHA:
        raise FurnaceError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise FurnaceError("cannot verify pinned JAR class entries: %s" % exc) from exc


def decimal(text, lo, hi, context):
    if not DECIMAL.fullmatch(text):
        raise FurnaceError("%s: noncanonical decimal %r" % (context, text[:40]))
    value = int(text)
    if not lo <= value <= hi:
        raise FurnaceError("%s: decimal outside domain %r" % (context, text[:40]))
    return value


def lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise FurnaceError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise FurnaceError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise FurnaceError(label + " requires final LF")
    if "\r" in text:
        raise FurnaceError(label + " must use LF endings")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise FurnaceError(label + " exceeds 100000 rows")
    return rows


def parse_stack(text, context):
    if text == "-":
        return None
    if not STACK.fullmatch(text):
        raise FurnaceError(context + ": malformed stack")
    parts = [int(part) for part in text.split(",")]
    if not 0 <= parts[0] <= 31999 or not 1 <= parts[1] <= 64 or parts[2] < 0:
        raise FurnaceError(context + ": stack outside native domain")
    return tuple(parts)


def parse_input(data):
    rows = lines(data, "furnace input")
    if not rows or rows[0] != INPUT_HEADER:
        raise FurnaceError("furnace input header mismatch")
    cases = []
    seen = set()
    for number, row in enumerate(rows[1:], 2):
        parts = row.split("\t", -1)
        if len(parts) != 9 or not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise FurnaceError("input row %d: invalid ID/arity or duplicate" % number)
        seen.add(parts[0])
        context = "input row %d" % number
        cases.append((parts[0],
                      decimal(parts[1], -(1 << 31), (1 << 31) - 1, context),
                      decimal(parts[2], -(1 << 31), (1 << 31) - 1, context),
                      decimal(parts[3], -(1 << 31), (1 << 31) - 1, context),
                      parse_stack(parts[4], context), parse_stack(parts[5], context),
                      parse_stack(parts[6], context),
                      decimal(parts[7], 0, 1, context),
                      decimal(parts[8], 0, 20000, context)))
    if not cases:
        raise FurnaceError("furnace input contains no cases")
    return cases


def parse_native(data, cases):
    rows = lines(data, "furnace native")
    if not rows or rows[0] != NATIVE_HEADER:
        raise FurnaceError("furnace native header mismatch")
    body = rows[1:]
    expected = sum(case[8] for case in cases)
    if len(body) != expected:
        raise FurnaceError("furnace native row count must be %d, got %d" % (expected, len(body)))
    position = 0
    parsed = []
    for case in cases:
        case_id, ticks = case[0], case[8]
        for tick in range(1, ticks + 1):
            parts = body[position].split("\t")
            context = "native row %d" % (position + 2)
            if len(parts) != NATIVE_FIELDS:
                raise FurnaceError(context + ": wrong column count")
            if parts[0] != case_id or parts[1] != str(tick):
                raise FurnaceError(context + ": case/tick order mismatch")
            for index in (2, 3, 4, 5, 6, 7):
                decimal(parts[index], -(1 << 31), (1 << 31) - 1, context)
            for index in (8, 9, 10, 11, 12, 13):
                parse_stack(parts[index], context)
            if parts[14] not in ("0", "1") or parts[15] not in ("0", "1"):
                raise FurnaceError(context + ": canSmelt flag must be 0/1")
            events = parts[16]
            if events != "-":
                tokens = events.split(";")
                if any(not token or not EVENT.fullmatch(token) for token in tokens):
                    raise FurnaceError(context + ": malformed event list")
                for token in tokens:
                    if "=" in token:
                        value = token.split("=", 1)[1]
                        if not DECIMAL.fullmatch(value):
                            raise FurnaceError(context + ": noncanonical event value")
            parsed.append(tuple(parts))
            position += 1
    return parsed


def parse_registry(data):
    rows = lines(data, "furnace registry")
    if not rows or rows[0] != REGISTRY_HEADER:
        raise FurnaceError("furnace registry header mismatch")
    parsed = []
    kind = "recipe"
    seen = {"recipe": set(), "fuel": set()}
    previous = {"recipe": -1, "fuel": -1}
    for number, row in enumerate(rows[1:], 2):
        parts = row.split("\t")
        context = "registry row %d" % number
        if len(parts) != REGISTRY_FIELDS or parts[0] not in seen:
            raise FurnaceError(context + ": malformed row")
        if parts[0] == "fuel" and kind == "recipe":
            kind = "fuel"
        elif parts[0] == "recipe" and kind == "fuel":
            raise FurnaceError(context + ": recipe rows must precede fuel rows")
        key = decimal(parts[1], 0, 31999, context)
        if key in seen[parts[0]] or key <= previous[parts[0]]:
            raise FurnaceError(context + ": keys must be unique and ascending per kind")
        seen[parts[0]].add(key)
        previous[parts[0]] = key
        if parts[0] == "recipe":
            decimal(parts[2], 0, 31999, context)
            decimal(parts[3], 1, 64, context)
            decimal(parts[4], 0, (1 << 31) - 1, context)
            if parts[5] != "-":
                raise FurnaceError(context + ": recipe ticks must be '-'")
        else:
            if parts[2:5] != ["-", "-", "-"]:
                raise FurnaceError(context + ": fuel result fields must be '-'")
            decimal(parts[5], 1, (1 << 31) - 1, context)
        parsed.append(tuple(parts))
    return parsed


def audit_fields(raw):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise FurnaceError("native audit must be ASCII") from error
    if not text.endswith("\n"):
        raise FurnaceError("native audit requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) != 1 or not rows[0].startswith(AUDIT_HEADER + "\t"):
        raise FurnaceError("native audit header missing or malformed")
    fields = {}
    for item in rows[0].split("\t")[2:]:
        if "=" not in item:
            raise FurnaceError("malformed native audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in fields or not key:
            raise FurnaceError("duplicate/empty native audit field: " + key)
        fields[key] = value
    return fields


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t\n]+", b"code_source=<configured-original-jar>", raw)


def audit_bytes(text):
    return text.encode("ascii") + b"\n"


def _audit_of(audit):
    classes = {}
    for item in audit["classes"].rstrip(",").split(","):
        name, value = item.split(":", 1)
        classes[name] = value
    return classes


def validate_audit(audit, mode, jar, output, manifest=None):
    for key in REQUIRED_AUDIT:
        if key not in audit:
            raise FurnaceError("native audit field missing: " + key)
    if audit["mode"] != mode:
        raise FurnaceError("native audit mode differs")
    if audit["jar"] != JAR_SHA or audit["jar_size"] != str(Path(jar).stat().st_size):
        raise FurnaceError("native audit JAR identity differs")
    if audit["classes"] and _audit_of(audit) != class_hashes(jar):
        raise FurnaceError("native class hashes differ from pinned JAR")
    if audit["native_world_constructors"] != "0" or audit["save_access"] != "false" \
            or audit["save_api_calls"] != "0" or audit["synthetic_fd_ctor_calls"] != "0":
        raise FurnaceError("forbidden native world constructor or save access")
    if audit["output_sha256"] != sha256(output):
        raise FurnaceError("native audit output hash differs from TSV")
    if not audit["bootstrap_base64"] or not SHA.fullmatch(audit["bootstrap_sha"]):
        raise FurnaceError("bootstrap evidence malformed")
    import base64
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise FurnaceError("bootstrap capture differs")
    for key in COUNTER_KEYS:
        decimal(audit[key], -(1 << 31), (1 << 31) - 1, "audit " + key)
    if manifest is not None:
        if manifest.get("invocation_counts", {}).get(mode) != {key: int(audit[key]) for key in COUNTER_KEYS}:
            raise FurnaceError("manifest invocation counts differ from native audit")
        if manifest.get("bootstrap", {}) != {"bytes": int(audit["bootstrap_bytes"]),
                                              "sha": audit["bootstrap_sha"],
                                              "base64": audit["bootstrap_base64"]}:
            raise FurnaceError("manifest bootstrap differs from native audit")
    return audit


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise FurnaceError("javac unavailable")
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(SOURCE)]
    result = subprocess.run(command, capture_output=True, check=False, timeout=120)
    if result.returncode:
        raise FurnaceError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, mode, data, timeout=120):
    java = shutil.which("java")
    if java is None:
        raise FurnaceError("java unavailable")
    return subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", os.pathsep.join((str(classes), str(jar))),
         "FurnaceOracle", str(jar), mode],
        input=data, capture_output=True, check=False, timeout=timeout)


def live_capture(jar, data, timeout=120):
    with tempfile.TemporaryDirectory(prefix="furnace-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_oracle(jar, classes)
        captures = {}
        for mode in MODES:
            payload = data if mode == "ticks" else b""
            captures[mode] = (run_oracle(jar, classes, mode, payload, timeout),
                              run_oracle(jar, classes, mode, payload, timeout))
    return captures


def _require_clean(result, label):
    if result.returncode != 0:
        raise FurnaceError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:2000])
    if b"Traceback" in result.stderr:
        raise FurnaceError(label + " printed a traceback")


def build_manifest(jar, source_bytes, captures):
    native = captures["ticks"][0].stdout
    registry = captures["registry"][0].stdout
    audit_text = {}
    audit_sha = {}
    for mode in MODES:
        first, second = captures[mode]
        raw_first = normalize_audit(first.stderr)
        raw_second = normalize_audit(second.stderr)
        if first.stdout != second.stdout or raw_first != raw_second:
            raise FurnaceError("two independent JVM captures are not byte-identical")
        audit_text[mode] = raw_first.decode("ascii").rstrip("\n")
        audit_sha[mode] = [sha256(raw_first), sha256(raw_second)]
    manifest = {
        "schema_version": 1,
        "suite": "furnace",
        "jar_sha256": JAR_SHA,
        "jar_size": Path(jar).stat().st_size,
        "java_runtime": audit_fields(audit_bytes(audit_text["ticks"]))["java_runtime"],
        "java_vendor": audit_fields(audit_bytes(audit_text["ticks"]))["java_vendor"],
        "platform": audit_fields(audit_bytes(audit_text["ticks"]))["platform"],
        "class_sha256": class_hashes(jar),
        "method_descriptors": audit_fields(audit_bytes(audit_text["ticks"]))["method_descriptors"],
        "invocation_counts": {mode: {key: int(audit_fields(audit_bytes(audit_text[mode]))[key])
                                     for key in COUNTER_KEYS} for mode in MODES},
        "native_world_constructors": 0,
        "save_access": False,
        "input_sha256": sha256(input_bytes()),
        "native_tsv_sha256": sha256(native),
        "registry_tsv_sha256": sha256(registry),
        "oracle_source_sha256": sha256(source_bytes),
        "jvm_runs": 2,
        "outputs_identical": True,
        "capture_sha256": {mode: [sha256(captures[mode][0].stdout), sha256(captures[mode][1].stdout)]
                           for mode in MODES},
        "audit_sha256": audit_sha,
        "native_audit": audit_text,
        "bootstrap": {
            "bytes": int(audit_fields(audit_bytes(audit_text["ticks"]))["bootstrap_bytes"]),
            "sha": audit_fields(audit_bytes(audit_text["ticks"]))["bootstrap_sha"],
            "base64": audit_fields(audit_bytes(audit_text["ticks"]))["bootstrap_base64"],
        },
        "case_count": len(CASES),
        "tick_rows": len(native.splitlines()) - 1,
        "recipe_rows": sum(1 for row in registry.decode("ascii").splitlines()[1:] if row.startswith("recipe\t")),
        "fuel_rows": sum(1 for row in registry.decode("ascii").splitlines()[1:] if row.startswith("fuel\t")),
        "tsv_schema": {
            "input_header": INPUT_HEADER,
            "native_header": NATIVE_HEADER,
            "registry_header": REGISTRY_HEADER,
            "separator": "tab",
            "line_ending": "LF",
            "stack": "id,count,damage or -",
            "events": "ordered ; list of set_block=<id>, set_meta=<meta>, set_te, mark_dirty",
        },
    }
    return manifest


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance(manifest):
    lines = [
        "# SURVIVAL-001-C01 native furnace corpus provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        "No furnace formula is reimplemented in this adapter; all rows are native output.",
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
        "  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/FurnaceOracle.java",
        "  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> FurnaceOracle <client-jar> ticks < tests/fixtures/furnace/input.tsv",
        "  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> FurnaceOracle <client-jar> registry",
        "",
        "Tick world: Unsafe-allocated TrackedWorld extends fd; the fd constructor is never",
        "executed and no save handler is touched. It records only set_block, set_meta,",
        "set_te and mark_dirty writes; get_block_metadata returns 2.",
        "Slots are installed with the native sk.a(int, iz); every tick calls native sk.n_().",
        "canSmelt is the private native sk.l() called by reflection before and after each tick.",
        "k_calls is counted by a real sk subclass whose k() override calls super.k().",
        "Private native l()/a(iz) calls made inside n_() cannot be intercepted without",
        "bytecode instrumentation; l_direct_calls and fuel_ticks_calls count only calls the",
        "adapter makes itself, while slot/cook/burn transitions prove the internal execution.",
        "",
        "Fixture hashes:",
        "  input.tsv=" + manifest["input_sha256"],
        "  native.tsv=" + manifest["native_tsv_sha256"],
        "  registry.tsv=" + manifest["registry_tsv_sha256"],
        "  audit.json=" + sha256(manifest_bytes(manifest)),
        "",
        "Not verified: furnace GUI/container layout, NBT persistence, any Rust implementation,",
        "multiplayer/server behavior, and worlds or saves (no world is loaded or written).",
        "",
    ]
    text = "\n".join(lines)
    if not text.isascii():
        raise FurnaceError("provenance must be ASCII")
    return text.encode("ascii")


def validate_manifest(manifest, jar, input_data, native, registry, source_bytes):
    required = (
        "schema_version", "suite", "jar_sha256", "jar_size", "java_runtime", "java_vendor",
        "platform", "class_sha256", "method_descriptors", "invocation_counts",
        "native_world_constructors", "save_access", "input_sha256", "native_tsv_sha256",
        "registry_tsv_sha256", "oracle_source_sha256", "jvm_runs", "outputs_identical",
        "capture_sha256", "audit_sha256", "native_audit", "bootstrap", "case_count",
        "tick_rows", "recipe_rows", "fuel_rows", "tsv_schema",
    )
    missing = [key for key in required if key not in manifest]
    if missing:
        raise FurnaceError("audit manifest is missing fields: " + ", ".join(missing))
    if manifest["schema_version"] != 1 or manifest["suite"] != "furnace":
        raise FurnaceError("unsupported audit manifest schema")
    if manifest["jar_sha256"] != JAR_SHA or sha256(Path(jar).read_bytes()) != JAR_SHA \
            or manifest["jar_size"] != Path(jar).stat().st_size:
        raise FurnaceError("audit manifest JAR identity differs")
    if manifest["class_sha256"] != class_hashes(jar):
        raise FurnaceError("audit manifest class hashes differ from pinned JAR")
    if manifest["input_sha256"] != sha256(input_data) or input_data != input_bytes() \
            or sha256(input_bytes()) != INPUT_SHA256:
        raise FurnaceError("audit manifest input hash differs from canonical corpus")
    if manifest["native_tsv_sha256"] != sha256(native) or manifest["registry_tsv_sha256"] != sha256(registry):
        raise FurnaceError("audit manifest output hashes differ from fixture")
    if manifest["oracle_source_sha256"] != sha256(source_bytes):
        raise FurnaceError("audit manifest oracle source hash differs")
    if manifest["jvm_runs"] != 2 or manifest["outputs_identical"] is not True:
        raise FurnaceError("audit manifest does not prove two identical JVM runs")
    hash_keys = {"ticks": "native_tsv_sha256", "registry": "registry_tsv_sha256"}
    for mode in MODES:
        if manifest["capture_sha256"][mode] != [manifest[hash_keys[mode]]] * 2:
            raise FurnaceError("capture hashes differ from fixture: " + mode)
    cases = parse_input(input_data)
    native_rows = parse_native(native, cases)
    registry_rows = parse_registry(registry)
    if manifest["case_count"] != len(cases) or manifest["tick_rows"] != len(native_rows):
        raise FurnaceError("audit manifest case/tick counts differ")
    if manifest["recipe_rows"] != sum(1 for row in registry_rows if row[0] == "recipe") \
            or manifest["fuel_rows"] != sum(1 for row in registry_rows if row[0] == "fuel"):
        raise FurnaceError("audit manifest registry counts differ")
    for mode, output in (("ticks", native), ("registry", registry)):
        raw = audit_bytes(manifest["native_audit"][mode])
        if manifest["audit_sha256"][mode] != [sha256(raw)] * 2:
            raise FurnaceError("audit text hash differs: " + mode)
        audit = validate_audit(audit_fields(raw), mode, jar, output, manifest)
        if audit["java_runtime"] != manifest["java_runtime"] or audit["platform"] != manifest["platform"]:
            raise FurnaceError("audit runtime differs from manifest")
    if int(audit_fields(audit_bytes(manifest["native_audit"]["ticks"]))["n_calls"]) != len(native_rows):
        raise FurnaceError("n_ invocation count differs from tick rows")
    if int(audit_fields(audit_bytes(manifest["native_audit"]["ticks"]))["l_direct_calls"]) != 2 * len(native_rows):
        raise FurnaceError("direct l() count differs from two per tick")
    if int(audit_fields(audit_bytes(manifest["native_audit"]["registry"]))["fuel_probes"]) <= 0:
        raise FurnaceError("fuel probe count must be positive")
    return cases, native_rows, registry_rows


def check_fixtures(root=ROOT):
    path = root / FIXTURE
    for name in ("input.tsv", "native.tsv", "registry.tsv", "audit.json", "provenance.md"):
        if not (path / name).is_file():
            raise FurnaceError("fixture missing: " + name)
    jar = pinned_jar(JAR)
    input_data = (path / "input.tsv").read_bytes()
    native = (path / "native.tsv").read_bytes()
    registry = (path / "registry.tsv").read_bytes()
    manifest = json.loads((path / "audit.json").read_text(encoding="ascii"))
    source = (root / SOURCE).read_bytes()
    cases, native_rows, registry_rows = validate_manifest(
        manifest, jar, input_data, native, registry, source)
    document = (path / "provenance.md").read_bytes()
    if provenance(manifest) != document:
        raise FurnaceError("provenance.md differs from audit.json")
    check_mutations(native, registry, manifest, cases)
    return cases, native, registry, manifest


def check_mutations(native, registry, manifest, cases):
    """Every single-field/shape mutation of the saved evidence must be rejected."""
    native_rows = native.decode("ascii").splitlines()
    native_body = native_rows[1:]
    first = native_body[0].split("\t")
    changed = list(first)
    changed[3] = str(int(changed[3]) + 1)
    mutations = {
        "native-single-field": ("\n".join([native_rows[0]] + ["\t".join(changed)] + native_body[1:]) + "\n").encode("ascii"),
        "native-missing-row": ("\n".join(native_rows[:-1]) + "\n").encode("ascii"),
        "native-extra-row": (native.decode("ascii") + native_body[0] + "\n").encode("ascii"),
        "native-reordered": ("\n".join([native_rows[0], native_body[1], native_body[0]] + native_body[2:]) + "\n").encode("ascii"),
    }
    registry_rows = registry.decode("ascii").splitlines()
    reg_first = registry_rows[1].split("\t")
    reg_changed = list(reg_first)
    reg_changed[3] = str(int(reg_changed[3]) + 1) if reg_changed[3] != "-" else "1"
    mutations["registry-single-field"] = ("\n".join([registry_rows[0], "\t".join(reg_changed)] + registry_rows[2:]) + "\n").encode("ascii")
    mutations["registry-reordered"] = ("\n".join([registry_rows[0], registry_rows[2], registry_rows[1]] + registry_rows[3:]) + "\n").encode("ascii")
    for label, mutated in mutations.items():
        try:
            if label.startswith("native"):
                parse_native(mutated, cases)
                if sha256(mutated) != manifest["native_tsv_sha256"]:
                    continue
                raise FurnaceError("mutation was not rejected: " + label)
            parse_registry(mutated)
            if sha256(mutated) != manifest["registry_tsv_sha256"]:
                continue
            raise FurnaceError("mutation was not rejected: " + label)
        except FurnaceError as error:
            if "mutation was not rejected" in str(error):
                raise
            continue
    return True


def write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = pinned_jar(jar or JAR)
    data = input_bytes()
    captures = live_capture(jar, data, timeout)
    for mode in MODES:
        for result in captures[mode]:
            _require_clean(result, mode)
    manifest = build_manifest(jar, (root / SOURCE).read_bytes(), captures)
    native = captures["ticks"][0].stdout
    registry = captures["registry"][0].stdout
    cases = parse_input(data)
    parse_native(native, cases)
    parse_registry(registry)
    validate_manifest(manifest, jar, data, native, registry, (root / SOURCE).read_bytes())
    path = root / FIXTURE
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(data)
    (path / "native.tsv").write_bytes(captures["ticks"][0].stdout)
    (path / "registry.tsv").write_bytes(captures["registry"][0].stdout)
    (path / "audit.json").write_bytes(manifest_bytes(manifest))
    (path / "provenance.md").write_bytes(provenance(manifest))
    return check_fixtures(root)


def compare_live(root=ROOT, jar=None, timeout=120):
    cases, native, registry, manifest = check_fixtures(root)
    jar = pinned_jar(jar or JAR)
    captures = live_capture(jar, (root / FIXTURE / "input.tsv").read_bytes(), timeout)
    for mode, expected in (("ticks", native), ("registry", registry)):
        first, second = captures[mode]
        _require_clean(first, mode)
        _require_clean(second, mode)
        if first.stdout != expected or second.stdout != expected:
            raise FurnaceError("live native capture differs from fixture: " + mode)
        if normalize_audit(first.stderr) != normalize_audit(second.stderr):
            raise FurnaceError("live native audits differ: " + mode)
        if normalize_audit(first.stderr).decode("ascii").rstrip("\n") != manifest["native_audit"][mode]:
            raise FurnaceError("live native audit differs from audit.json: " + mode)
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
            cases, native, registry, _ = write_fixtures(jar=args.jar, timeout=args.timeout)
            print("PASS: wrote/verified SURVIVAL-001 furnace fixtures; cases=%d; ticks=%d; "
                  "native_sha256=%s; registry_sha256=%s"
                  % (len(cases), len(native.splitlines()) - 1, sha256(native), sha256(registry)))
            return 0
        cases, native, _, _ = check_fixtures()
        if args.live:
            compare_live(jar=args.jar, timeout=args.timeout)
        print("PASS: SURVIVAL-001 furnace fixtures; cases=%d; ticks=%d; native_sha256=%s"
              % (len(cases), len(native.splitlines()) - 1, sha256(native)))
        return 0
    except (FurnaceError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile,
            json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
