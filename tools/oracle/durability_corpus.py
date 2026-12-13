#!/usr/bin/env python3
"""SURVIVAL-001-C01 native durability corpus: strict TSV parsing and pinned fixtures.

The reference is the original Beta 1.7.3 client JAR observed through
DurabilityOracle. Nothing here re-implements the damage formula; the fixture is
the native output and every consumer must reproduce it exactly.
"""

import argparse
import base64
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
SOURCE = ROOT / "tools/oracle/src/DurabilityOracle.java"
FIXTURE = ROOT / "tests/fixtures/durability"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
INPUT_SHA256 = "bd64fdc7a0587e6e68726bfff42d7f5132fdabdcecda9f633c64ab4072ce25df"

CLASS_NAMES = ("iz", "gm", "gs")
NATIVE_HEADER = (
    "case\tid\tevent\tcount_before\tdamage_before\tcount_after\tdamage_after"
    "\tmax_damage\tdamageable\tstat_event"
)
INPUT_TEXT = (
    "schema\tdurability-v1\n"
    "jar_sha256\taf1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\n"
    "ids\t256,267,276,359\n"
    "counts\t1,2\n"
    "damages\t0,max-1,max\n"
    "amounts\t-1,0,1,2,max,max+1\n"
    "holders\tnone,player\n"
    "repeat_until_break\t1\n"
).encode("ascii")
INPUT_KEYS = ("schema", "jar_sha256", "ids", "counts", "damages", "amounts", "holders",
              "repeat_until_break")

MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
CASE = re.compile(r"i[0-9]+_c[0-9]+_d[0-9]+_a-?[0-9]+_h(?:none|player)")
REPEAT = re.compile(r"i[0-9]+_repeat_s[0-9]+")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
SHA = re.compile(r"[0-9a-f]{64}")

AUDIT_HEADER = "DURABILITY_NATIVE_AUDIT\t1"
REQUIRED_AUDIT = (
    "jar", "jar_size", "code_source", "java_runtime", "java_vendor", "platform", "classes",
    "method_descriptors", "holder_allocations", "native_world_constructors",
    "synthetic_gs_ctor_calls", "save_access", "save_api_calls", "damage_calls", "stat_calls",
    "matrix_rows", "repeat_steps", "bootstrap_bytes", "bootstrap_sha", "bootstrap_base64",
    "output_sha256",
)
COUNTER_KEYS = ("holder_allocations", "damage_calls", "stat_calls", "matrix_rows", "repeat_steps")
MATRIX_ROWS = 4 * 2 * 3 * 6 * 2


class DurabilityError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def pinned_jar(path):
    path = Path(path).resolve()
    if not path.is_file() or sha256(path.read_bytes()) != JAR_SHA:
        raise DurabilityError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise DurabilityError("cannot verify pinned JAR class entries: %s" % exc) from exc


def decimal(text, lo, hi, context):
    if not DECIMAL.fullmatch(text):
        raise DurabilityError("%s: noncanonical decimal %r" % (context, text[:40]))
    value = int(text)
    if not lo <= value <= hi:
        raise DurabilityError("%s: decimal outside domain %r" % (context, text[:40]))
    return value


def lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise DurabilityError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise DurabilityError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise DurabilityError(label + " requires final LF")
    if "\r" in text:
        raise DurabilityError(label + " must use LF endings")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise DurabilityError(label + " exceeds 100000 rows")
    return rows


def token_list(text, label):
    if not text:
        raise DurabilityError(label + " list is empty")
    parts = text.split(",")
    if any(not part for part in parts):
        raise DurabilityError(label + " list has an empty element")
    return parts


def parse_input(data):
    rows = lines(data, "durability input")
    if len(rows) != len(INPUT_KEYS):
        raise DurabilityError("durability input must have exactly %d rows" % len(INPUT_KEYS))
    values = {}
    for index, row in enumerate(rows):
        parts = row.split("\t")
        if len(parts) != 2 or parts[0] != INPUT_KEYS[index]:
            raise DurabilityError("input row %d: expected key %s" % (index + 1, INPUT_KEYS[index]))
        values[parts[0]] = parts[1]
    if values["schema"] != "durability-v1":
        raise DurabilityError("unsupported durability schema")
    if values["jar_sha256"] != JAR_SHA:
        raise DurabilityError("input JAR hash mismatch")
    ids = [decimal(part, 0, 31999, "ids") for part in token_list(values["ids"], "ids")]
    if ids != sorted(set(ids)):
        raise DurabilityError("ids must be strictly increasing")
    counts = [decimal(part, 1, 64, "counts") for part in token_list(values["counts"], "counts")]
    damages = token_list(values["damages"], "damages")
    amounts = token_list(values["amounts"], "amounts")
    holders = token_list(values["holders"], "holders")
    if any(holder not in ("none", "player") for holder in holders) or len(set(holders)) != len(holders):
        raise DurabilityError("holders must be unique none/player values")
    repeat = decimal(values["repeat_until_break"], 0, 64, "repeat_until_break")
    return {"ids": ids, "counts": counts, "damages": damages, "amounts": amounts,
            "holders": holders, "repeat": repeat}


def resolved(token, maximum, context):
    if token == "max":
        return maximum
    if token == "max-1":
        return maximum - 1
    if token == "max+1":
        return maximum + 1
    return decimal(token, -(1 << 31), (1 << 31) - 1, context)


def matrix_case(id_value, count, damage, amount, holder):
    return "i%d_c%d_d%d_a%d_h%s" % (id_value, count, damage, amount, holder)


def parse_native(data, config):
    rows = lines(data, "durability native")
    if not rows or rows[0] != NATIVE_HEADER:
        raise DurabilityError("durability native header mismatch")
    body = rows[1:]
    parsed = []
    maxima = {}
    for position, row in enumerate(body):
        context = "native row %d" % (position + 2)
        parts = row.split("\t")
        if len(parts) != 10:
            raise DurabilityError(context + ": wrong column count")
        case, id_text = parts[0], parts[1]
        if not (CASE.fullmatch(case) or REPEAT.fullmatch(case)):
            raise DurabilityError(context + ": malformed case ID")
        id_value = decimal(id_text, 0, 31999, context)
        if id_value not in config["ids"]:
            raise DurabilityError(context + ": item ID outside input matrix")
        if parts[2] not in ("0", "1"):
            raise DurabilityError(context + ": event must be 0/1")
        decimal(parts[3], 0, 1 << 31, context)
        decimal(parts[4], -(1 << 31), (1 << 31) - 1, context)
        decimal(parts[5], 0, 1 << 31, context)
        decimal(parts[6], -(1 << 31), (1 << 31) - 1, context)
        maximum = decimal(parts[7], 1, (1 << 31) - 1, context)
        if parts[8] not in ("0", "1"):
            raise DurabilityError(context + ": damageable must be 0/1")
        if parts[9] != "-":
            decimal(parts[9], 0, 31999, context)
        if maxima.setdefault(id_value, maximum) != maximum:
            raise DurabilityError(context + ": max damage changed within an item")
        parsed.append(tuple(parts))
    if set(maxima) != set(config["ids"]):
        raise DurabilityError("native output does not cover every input item ID")
    expected = []
    for id_value in config["ids"]:
        maximum = maxima[id_value]
        for count in config["counts"]:
            for damage_token in config["damages"]:
                damage = resolved(damage_token, maximum, "damage")
                if not 0 <= damage <= maximum:
                    raise DurabilityError("damage outside 0..max for item %d" % id_value)
                for amount_token in config["amounts"]:
                    amount = resolved(amount_token, maximum, "amount")
                    for holder in config["holders"]:
                        expected.append(matrix_case(id_value, count, damage, amount, holder))
    if len(parsed) < len(expected):
        raise DurabilityError("native output is missing matrix rows")
    for position, case in enumerate(expected):
        if parsed[position][0] != case:
            raise DurabilityError("matrix row %d is out of order: %s != %s"
                                  % (position + 1, parsed[position][0], case))
        parts = parsed[position]
        id_value = int(parts[1])
        maximum = maxima[id_value]
        damage_before = int(parts[4])
        amount = int(case.rsplit("_a", 1)[1].split("_h", 1)[0])
        holder = case.rsplit("_h", 1)[1]
        broke = damage_before + amount > maximum
        if holder == "player" and broke and parts[9] != str(id_value):
            raise DurabilityError("matrix row %d: missing player stat event" % (position + 1))
        if (holder != "player" or not broke) and parts[9] != "-":
            raise DurabilityError("matrix row %d: unexpected stat event" % (position + 1))
    repeats = parsed[len(expected):]
    expected_repeat_rows = sum(maxima[id_value] + 1 for id_value in config["ids"]) if config["repeat"] else 0
    if len(repeats) != expected_repeat_rows:
        raise DurabilityError("repeat_until_break row count must be %d, got %d"
                              % (expected_repeat_rows, len(repeats)))
    position = 0
    for id_value in config["ids"]:
        maximum = maxima[id_value]
        stats = 0
        last = None
        for step in range(1, maximum + 2):
            parts = repeats[position]
            context = "repeat row %d" % (position + 1)
            if parts[0] != "i%d_repeat_s%d" % (id_value, step):
                raise DurabilityError(context + ": repeat case order mismatch")
            if parts[1] != str(id_value):
                raise DurabilityError(context + ": repeat item ID mismatch")
            if step == 1 and int(parts[3]) != config["repeat"]:
                raise DurabilityError(context + ": repeat must start from the configured count")
            if parts[9] != "-":
                stats += 1
                if parts[9] != str(id_value):
                    raise DurabilityError(context + ": repeat stat event differs from item ID")
            last = parts
            position += 1
        if stats != 1 or last[5] != "0" or last[6] != "0":
            raise DurabilityError("repeat_until_break must finish count 0 damage 0 with one stat")
    return parsed, maxima


def audit_fields(raw):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise DurabilityError("native audit must be ASCII") from error
    if not text.endswith("\n"):
        raise DurabilityError("native audit requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) != 1 or not rows[0].startswith(AUDIT_HEADER + "\t"):
        raise DurabilityError("native audit header missing or malformed")
    fields = {}
    for item in rows[0].split("\t")[2:]:
        if "=" not in item:
            raise DurabilityError("malformed native audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in fields or not key:
            raise DurabilityError("duplicate/empty native audit field: " + key)
        fields[key] = value
    return fields


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t\n]+", b"code_source=<configured-original-jar>", raw)


def audit_bytes(text):
    return text.encode("ascii") + b"\n"


def validate_audit(audit, jar, output, manifest=None):
    for key in REQUIRED_AUDIT:
        if key not in audit:
            raise DurabilityError("native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or audit["jar_size"] != str(Path(jar).stat().st_size):
        raise DurabilityError("native audit JAR identity differs")
    classes = {}
    for item in audit["classes"].rstrip(",").split(","):
        name, value = item.split(":", 1)
        classes[name] = value
    if classes != class_hashes(jar):
        raise DurabilityError("native class hashes differ from pinned JAR")
    if audit["native_world_constructors"] != "0" or audit["save_access"] != "false" \
            or audit["save_api_calls"] != "0" or audit["synthetic_gs_ctor_calls"] != "0":
        raise DurabilityError("forbidden native constructor or save access")
    if audit["output_sha256"] != sha256(output):
        raise DurabilityError("native audit output hash differs from TSV")
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise DurabilityError("bootstrap capture differs")
    for key in COUNTER_KEYS:
        decimal(audit[key], -(1 << 31), (1 << 31) - 1, "audit " + key)
    if manifest is not None:
        if manifest.get("invocation_counts") != {key: int(audit[key]) for key in COUNTER_KEYS}:
            raise DurabilityError("manifest invocation counts differ from native audit")
        if manifest.get("bootstrap") != {"bytes": int(audit["bootstrap_bytes"]),
                                         "sha": audit["bootstrap_sha"],
                                         "base64": audit["bootstrap_base64"]}:
            raise DurabilityError("manifest bootstrap differs from native audit")
    return audit


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise DurabilityError("javac unavailable")
    result = subprocess.run(
        [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
         "-cp", str(jar), "-d", str(classes), str(SOURCE)],
        capture_output=True, check=False, timeout=120)
    if result.returncode:
        raise DurabilityError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, data, timeout=120):
    java = shutil.which("java")
    if java is None:
        raise DurabilityError("java unavailable")
    return subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", os.pathsep.join((str(classes), str(jar))),
         "DurabilityOracle", str(jar)],
        input=data, capture_output=True, check=False, timeout=timeout)


def live_capture(jar, data, timeout=120):
    with tempfile.TemporaryDirectory(prefix="durability-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_oracle(jar, classes)
        return (run_oracle(jar, classes, data, timeout),
                run_oracle(jar, classes, data, timeout))


def _require_clean(result, label):
    if result.returncode != 0:
        raise DurabilityError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:2000])
    if b"Traceback" in result.stderr:
        raise DurabilityError(label + " printed a traceback")


def build_manifest(jar, source_bytes, captures):
    first, second = captures
    native = first.stdout
    raw_first = normalize_audit(first.stderr)
    raw_second = normalize_audit(second.stderr)
    if first.stdout != second.stdout or raw_first != raw_second:
        raise DurabilityError("two independent JVM captures are not byte-identical")
    audit_text = raw_first.decode("ascii").rstrip("\n")
    audit = audit_fields(audit_bytes(audit_text))
    parsed, maxima = parse_native(native, parse_input(INPUT_TEXT))
    manifest = {
        "schema_version": 1,
        "suite": "durability",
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
        "input_sha256": sha256(INPUT_TEXT),
        "native_tsv_sha256": sha256(native),
        "oracle_source_sha256": sha256(source_bytes),
        "jvm_runs": 2,
        "outputs_identical": True,
        "capture_sha256": [sha256(first.stdout), sha256(second.stdout)],
        "audit_sha256": [sha256(raw_first), sha256(raw_second)],
        "native_audit": audit_text,
        "bootstrap": {"bytes": int(audit["bootstrap_bytes"]), "sha": audit["bootstrap_sha"],
                      "base64": audit["bootstrap_base64"]},
        "case_count": MATRIX_ROWS,
        "repeat_rows": len(parsed) - MATRIX_ROWS,
        "row_count": len(parsed),
        "max_damage": {str(key): maxima[key] for key in sorted(maxima)},
        "tsv_schema": {
            "native_header": NATIVE_HEADER,
            "separator": "tab",
            "line_ending": "LF",
            "event": "native iz.g() after the call (0/1)",
            "stat_event": "- or item ID when a player holder received a break stat",
            "order": "ids x counts x damages x amounts x holders, then repeat_until_break per id",
        },
    }
    return manifest


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance(manifest):
    lines = [
        "# SURVIVAL-001-C01 native durability corpus provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        "No durability formula is reimplemented in this adapter; all rows are native output.",
        "jar_sha256=" + manifest["jar_sha256"],
        "jar_size=%d" % manifest["jar_size"],
        "oracle_source_sha256=" + manifest["oracle_source_sha256"],
        "java_runtime=" + manifest["java_runtime"],
        "java_vendor=" + manifest["java_vendor"],
        "platform=" + manifest["platform"],
        "classes=" + ",".join("%s:%s" % item for item in sorted(manifest["class_sha256"].items())),
        "method_descriptors=" + manifest["method_descriptors"],
        "max_damage=" + ",".join("%s:%s" % item for item in sorted(manifest["max_damage"].items())),
        "",
        "Commands (from the repository root):",
        "  javac --release 8 -Xlint:-options -encoding UTF-8 -cp <client-jar> -d <classes> tools/oracle/src/DurabilityOracle.java",
        "  java -XX:-UsePerfData -Xmx512m -cp <classes>:<client-jar> DurabilityOracle <client-jar> < tests/fixtures/durability/input.tsv",
        "",
        "Holder: Unsafe-allocated HolderPlayer extends gs; the gs constructor is never",
        "executed. Its a(vr, int) override only records the native stat notification and",
        "verifies that the stat index equals the damaged stack item ID.",
        "repeat_until_break starts from the count in input.tsv, damage 0, amount 1 and a",
        "player holder; every step is a row until count reaches 0 (bounded by count*(max+2)).",
        "",
        "Fixture hashes:",
        "  input.tsv=" + manifest["input_sha256"],
        "  native.tsv=" + manifest["native_tsv_sha256"],
        "  audit.json=" + sha256(manifest_bytes(manifest)),
        "",
        "Not verified: inventory removal of a broken stack, attack/block/armor wear call",
        "sites, NBT persistence, any Rust implementation, multiplayer/server behavior.",
        "",
    ]
    text = "\n".join(lines)
    if not text.isascii():
        raise DurabilityError("provenance must be ASCII")
    return text.encode("ascii")


def validate_manifest(manifest, jar, input_data, native, source_bytes):
    required = (
        "schema_version", "suite", "jar_sha256", "jar_size", "java_runtime", "java_vendor",
        "platform", "class_sha256", "method_descriptors", "invocation_counts",
        "native_world_constructors", "save_access", "input_sha256", "native_tsv_sha256",
        "oracle_source_sha256", "jvm_runs", "outputs_identical", "capture_sha256",
        "audit_sha256", "native_audit", "bootstrap", "case_count", "repeat_rows", "row_count",
        "max_damage", "tsv_schema",
    )
    missing = [key for key in required if key not in manifest]
    if missing:
        raise DurabilityError("audit manifest is missing fields: " + ", ".join(missing))
    if manifest["schema_version"] != 1 or manifest["suite"] != "durability":
        raise DurabilityError("unsupported audit manifest schema")
    if manifest["jar_sha256"] != JAR_SHA or sha256(Path(jar).read_bytes()) != JAR_SHA \
            or manifest["jar_size"] != Path(jar).stat().st_size:
        raise DurabilityError("audit manifest JAR identity differs")
    if manifest["class_sha256"] != class_hashes(jar):
        raise DurabilityError("audit manifest class hashes differ from pinned JAR")
    if input_data != INPUT_TEXT or sha256(input_data) != INPUT_SHA256 \
            or manifest["input_sha256"] != sha256(input_data):
        raise DurabilityError("audit manifest input hash differs from canonical corpus")
    if manifest["native_tsv_sha256"] != sha256(native):
        raise DurabilityError("audit manifest output hash differs from fixture")
    if manifest["oracle_source_sha256"] != sha256(source_bytes):
        raise DurabilityError("audit manifest oracle source hash differs")
    if manifest["jvm_runs"] != 2 or manifest["outputs_identical"] is not True \
            or manifest["capture_sha256"] != [manifest["native_tsv_sha256"]] * 2:
        raise DurabilityError("audit manifest does not prove two identical JVM runs")
    config = parse_input(input_data)
    parsed, maxima = parse_native(native, config)
    if manifest["case_count"] != MATRIX_ROWS or manifest["row_count"] != len(parsed) \
            or manifest["repeat_rows"] != len(parsed) - MATRIX_ROWS:
        raise DurabilityError("audit manifest case/row counts differ")
    if manifest["max_damage"] != {str(key): maxima[key] for key in sorted(maxima)}:
        raise DurabilityError("audit manifest max damage differs from native rows")
    raw = audit_bytes(manifest["native_audit"])
    if manifest["audit_sha256"] != [sha256(raw)] * 2:
        raise DurabilityError("audit text hash differs")
    audit = validate_audit(audit_fields(raw), jar, native, manifest)
    if audit["java_runtime"] != manifest["java_runtime"] or audit["platform"] != manifest["platform"]:
        raise DurabilityError("audit runtime differs from manifest")
    if int(audit["damage_calls"]) != len(parsed) or int(audit["matrix_rows"]) != MATRIX_ROWS \
            or int(audit["repeat_steps"]) != len(parsed) - MATRIX_ROWS:
        raise DurabilityError("damage invocation counts differ from native rows")
    stat_rows = sum(1 for row in parsed if row[9] != "-")
    if int(audit["stat_calls"]) != stat_rows:
        raise DurabilityError("stat invocation count differs from native rows")
    return config, parsed, maxima


def check_fixtures(root=ROOT):
    path = root / FIXTURE
    for name in ("input.tsv", "native.tsv", "audit.json", "provenance.md"):
        if not (path / name).is_file():
            raise DurabilityError("fixture missing: " + name)
    jar = pinned_jar(JAR)
    input_data = (path / "input.tsv").read_bytes()
    native = (path / "native.tsv").read_bytes()
    manifest = json.loads((path / "audit.json").read_text(encoding="ascii"))
    config, parsed, maxima = validate_manifest(
        manifest, jar, input_data, native, (root / SOURCE).read_bytes())
    if provenance(manifest) != (path / "provenance.md").read_bytes():
        raise DurabilityError("provenance.md differs from audit.json")
    check_mutations(native, manifest, config)
    return config, native, parsed, maxima, manifest


def check_mutations(native, manifest, config):
    rows = native.decode("ascii").splitlines()
    body = rows[1:]
    first = body[0].split("\t")
    changed = list(first)
    changed[6] = str(int(changed[6]) + 1)
    mutations = {
        "native-single-field": ("\n".join([rows[0], "\t".join(changed)] + body[1:]) + "\n").encode("ascii"),
        "native-missing-row": ("\n".join(rows[:-1]) + "\n").encode("ascii"),
        "native-extra-row": (native.decode("ascii") + body[0] + "\n").encode("ascii"),
        "native-reordered": ("\n".join([rows[0], body[1], body[0]] + body[2:]) + "\n").encode("ascii"),
        "native-bad-max": ("\n".join([rows[0], "\t".join(first[:-3] + [str(int(first[7]) + 1)] + first[8:])]
                                     + body[1:]) + "\n").encode("ascii"),
    }
    for label, mutated in mutations.items():
        try:
            parse_native(mutated, config)
        except DurabilityError:
            continue
        if sha256(mutated) != manifest["native_tsv_sha256"]:
            continue
        raise DurabilityError("mutation was not rejected: " + label)
    return True


def write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = pinned_jar(jar or JAR)
    first, second = live_capture(jar, INPUT_TEXT, timeout)
    _require_clean(first, "durability")
    _require_clean(second, "durability")
    manifest = build_manifest(jar, (root / SOURCE).read_bytes(), (first, second))
    validate_manifest(manifest, jar, INPUT_TEXT, first.stdout, (root / SOURCE).read_bytes())
    path = root / FIXTURE
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(INPUT_TEXT)
    (path / "native.tsv").write_bytes(first.stdout)
    (path / "audit.json").write_bytes(manifest_bytes(manifest))
    (path / "provenance.md").write_bytes(provenance(manifest))
    return check_fixtures(root)


def compare_live(root=ROOT, jar=None, timeout=120):
    _, native, _, _, manifest = check_fixtures(root)
    jar = pinned_jar(jar or JAR)
    first, second = live_capture(jar, INPUT_TEXT, timeout)
    for result in (first, second):
        _require_clean(result, "durability")
    if first.stdout != native or second.stdout != native:
        raise DurabilityError("live native capture differs from fixture")
    if normalize_audit(first.stderr) != normalize_audit(second.stderr):
        raise DurabilityError("live native audits differ")
    if normalize_audit(first.stderr).decode("ascii").rstrip("\n") != manifest["native_audit"]:
        raise DurabilityError("live native audit differs from audit.json")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="capture fixtures once with two fresh JVMs")
    parser.add_argument("--live", action="store_true", help="compare a fresh native capture with committed fixtures")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args(argv)
    try:
        if args.write:
            _, native, parsed, _, _ = write_fixtures(jar=args.jar, timeout=args.timeout)
            print("PASS: wrote/verified SURVIVAL-001 durability fixtures; rows=%d; native_sha256=%s"
                  % (len(parsed), sha256(native)))
            return 0
        _, native, parsed, _, _ = check_fixtures()
        if args.live:
            compare_live(jar=args.jar, timeout=args.timeout)
        print("PASS: SURVIVAL-001 durability fixtures; rows=%d; native_sha256=%s"
              % (len(parsed), sha256(native)))
        return 0
    except (DurabilityError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile,
            json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
