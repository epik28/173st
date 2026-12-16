#!/usr/bin/env python3
"""WORLDGEN-001 native corpus: strict TSV parsing, pinned fixtures, two-JVM capture."""

import argparse
import base64
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parents[2]
ORACLE = Path("tools/oracle/src/WorldGenOracle.java")
FIXTURES = Path("tests/fixtures/worldgen")
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"

SEEDS = [0, 1, -1, -(1 << 63), (1 << 63) - 1, 12345]
CHUNKS = [(0, 0), (-1, 0), (0, -1), (-1, -1), (7, -3)]
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
HEX = re.compile(r"[0-9a-f]+")
SHA = re.compile(r"[0-9a-f]{64}")

ARRAY_ORDER = ("block_ids", "metadata", "height", "biome_ids", "temperature", "rainfall", "mixing",
               "noise_g", "noise_h", "noise_d", "noise_e", "noise_f")
FIELD_HEX = {"block_ids": 65536, "metadata": 32768, "height": 512, "biome_ids": 512,
             "temperature": 4096, "rainfall": 4096, "mixing": 4096,
             "g": 400, "h": 400, "d": 6800, "e": 6800, "f": 6800}
NOISE_LABELS = ("g", "h", "d", "e", "f")
MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
AUDIT_HEADER = "WORLDGEN_NATIVE_AUDIT\t1"
CLASS_NAMES = ("cl", "xa", "rh", "ay", "wd", "xv", "uf", "ug", "am", "cc", "kd",
               "fv", "sq", "lm", "yf", "jd", "ei", "wi", "uu", "in", "eb", "wt")
REQUIRED_AUDIT = ("jar", "code_source", "classes", "world_type", "world_constructors",
                  "synthetic_fd_ctor_calls", "save_access", "save_api_calls", "case_count",
                  "chunk_seed_resets", "xv_constructors", "yf_constructors", "fd_s_reads",
                  "fd_a_reads", "xv_biome_calls", "xv_climate_calls", "yf_terrain_calls",
                  "yf_surface_calls", "cave_calls", "heightmap_calls", "stub_chunk_reads",
                  "stub_chunk_creates", "stub_other_calls", "reflective_native_calls",
                  "per_array_sha_rows", "biome_name_rows", "output_sha256", "bootstrap_bytes",
                  "bootstrap_sha", "bootstrap_base64")


class WorldgenError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def decimal(text, lo, hi):
    if not DECIMAL.fullmatch(text):
        raise WorldgenError("noncanonical decimal: " + text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise WorldgenError("decimal outside domain: " + text[:40])
    return value


def input_rows():
    rows = []
    for seed_index, seed in enumerate(SEEDS):
        for chunk_index, (cx, cz) in enumerate(CHUNKS):
            rows.append((f"s{seed_index:02d}c{chunk_index:02d}", seed, cx, cz))
    return rows


def input_bytes():
    return "".join(f"{case_id}\t{seed}\t{cx}\t{cz}\n" for case_id, seed, cx, cz in input_rows()).encode("ascii")


def lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise WorldgenError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise WorldgenError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise WorldgenError(label + " requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise WorldgenError(label + " exceeds 100000 rows")
    return rows


def parse_input(data):
    cases = []
    seen = set()
    for number, row in enumerate(lines(data, "input"), 1):
        parts = row.split("\t")
        if len(parts) != 4 or not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise WorldgenError(f"input row {number}: invalid ID/arity or duplicate")
        seen.add(parts[0])
        cases.append((parts[0],
                      decimal(parts[1], -(1 << 63), (1 << 63) - 1),
                      decimal(parts[2], -(1 << 31), (1 << 31) - 1),
                      decimal(parts[3], -(1 << 31), (1 << 31) - 1)))
    if not cases:
        raise WorldgenError("input contains no cases")
    return cases


def parse_output(data, cases, field_hex=FIELD_HEX):
    rows = lines(data, "output")
    if len(rows) != len(cases) * 6:
        raise WorldgenError("output row count must be exactly six per case")
    expected = {case[0]: case for case in cases}
    seen = set()
    fields = {}
    for position, row in enumerate(rows):
        parts = row.split("\t")
        case_id = parts[0]
        if case_id not in expected:
            raise WorldgenError(f"output row {position + 1}: unknown case ID")
        if position % 6 == 0:
            if case_id in seen:
                raise WorldgenError(f"output row {position + 1}: repeated case ID")
            seen.add(case_id)
            _, seed, cx, cz = expected[case_id]
            if len(parts) != 12 or parts[0] != case_id:
                raise WorldgenError(f"output row {position + 1}: chunk arity/ID mismatch")
            if (decimal(parts[1], -(1 << 63), (1 << 63) - 1),
                    decimal(parts[2], -(1 << 31), (1 << 31) - 1),
                    decimal(parts[3], -(1 << 31), (1 << 31) - 1)) != (seed, cx, cz):
                raise WorldgenError(f"output row {position + 1}: seed/coordinate mismatch")
            names = ARRAY_ORDER[:7]
            if not all(HEX.fullmatch(parts[4 + i]) and len(parts[4 + i]) == field_hex[name]
                       for i, name in enumerate(names)):
                raise WorldgenError(f"output row {position + 1}: invalid array width/hex")
            if not SHA.fullmatch(parts[11]):
                raise WorldgenError(f"output row {position + 1}: invalid capture SHA")
            fields[case_id] = {ARRAY_ORDER[i]: parts[4 + i] for i in range(7)}
            fields[case_id]["sha256"] = parts[11]
        else:
            label_index = position % 6 - 1
            if len(parts) != 5 or parts[0] != case_id or parts[1] != "noise" \
                    or parts[2] != NOISE_LABELS[label_index]:
                raise WorldgenError(f"output row {position + 1}: noise label/order mismatch")
            label = parts[2]
            if not HEX.fullmatch(parts[3]) or len(parts[3]) != field_hex[label] or not SHA.fullmatch(parts[4]):
                raise WorldgenError(f"output row {position + 1}: invalid noise bits/SHA")
            raw = bytes.fromhex(parts[3])
            if sha256(raw) != parts[4]:
                raise WorldgenError(f"output row {position + 1}: noise SHA mismatch")
            fields[case_id]["noise_" + label] = parts[3]
    if len(seen) != len(cases):
        raise WorldgenError("output missing cases")
    for case_id, arrays in fields.items():
        raw = b"".join(bytes.fromhex(arrays[name]) for name in ARRAY_ORDER)
        if sha256(raw) != arrays["sha256"]:
            raise WorldgenError("capture SHA mismatch: " + case_id)
    return fields


def parse_audit(raw):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise WorldgenError("audit must be ASCII") from error
    if not text.endswith("\n"):
        raise WorldgenError("audit requires final LF")
    rows = text[:-1].split("\n")
    if not rows or not rows[-1].startswith(AUDIT_HEADER + "\t"):
        raise WorldgenError("native audit header missing or malformed")
    header = rows[-1].split("\t")[2:]
    audit = {}
    for item in header:
        if "=" not in item:
            raise WorldgenError("malformed audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in audit or not key:
            raise WorldgenError("duplicate/empty audit field: " + key)
        audit[key] = value
    arrays = {}
    names = {}
    for row in rows[:-1]:
        parts = row.split("\t")
        if len(parts) >= 4 and parts[0] == "WORLDGEN_ARRAY_SHA":
            if parts[2] in arrays.setdefault(parts[1], {}):
                raise WorldgenError("duplicate array SHA row")
            arrays[parts[1]][parts[2]] = parts[3]
        elif len(parts) >= 3 and parts[0] == "WORLDGEN_BIOME_NAMES":
            if parts[1] in names:
                raise WorldgenError("duplicate biome names row")
            names[parts[1]] = parts[2:]
        else:
            raise WorldgenError("unknown audit row: " + row[:60])
    return {"audit": audit, "arrays": arrays, "names": names}


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t]+", b"code_source=<configured-original-jar>", raw)


def native_hashes(jar):
    with zipfile.ZipFile(jar) as archive:
        return {name: sha256(archive.read(name + ".class")) for name in CLASS_NAMES}


def jar_path(root=ROOT):
    local = root / "config/local.toml"
    if local.is_file():
        configured = tomllib.loads(local.read_text()).get("paths", {}).get("client_jar")
        if configured:
            candidate = (root / configured).resolve()
            if candidate.is_file() and sha256(candidate.read_bytes()) == JAR_SHA:
                return candidate
            raise WorldgenError("configured client JAR is missing or hash differs")
    if DEFAULT_JAR.is_file() and sha256(DEFAULT_JAR.read_bytes()) == JAR_SHA:
        return DEFAULT_JAR.resolve()
    raise WorldgenError("pinned client JAR is unavailable")


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise WorldgenError("javac unavailable")
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(ROOT / ORACLE)]
    result = subprocess.run(command, capture_output=True, check=False, timeout=60)
    if result.returncode:
        raise WorldgenError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, data, timeout=120):
    java = shutil.which("java")
    if java is None:
        raise WorldgenError("java unavailable")
    result = subprocess.run([java, "-XX:-UsePerfData", "-cp", os.pathsep.join((str(classes), str(jar))),
                             "WorldGenOracle", str(jar)],
                            input=data, capture_output=True, check=False, timeout=timeout)
    return result


def live_capture(jar, data, timeout=120):
    with tempfile.TemporaryDirectory(prefix="worldgen-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_oracle(jar, classes)
        first = run_oracle(jar, classes, data, timeout)
        second = run_oracle(jar, classes, data, timeout)
    return first, second


def validate_audit(record, cases, data, jar, pinned):
    audit = record["audit"]
    for key in REQUIRED_AUDIT:
        if key not in audit:
            raise WorldgenError("native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or sha256(jar.read_bytes()) != JAR_SHA:
        raise WorldgenError("JAR hash differs in native audit")
    classes = dict(item.split(":", 1) for item in audit["classes"].rstrip(",").split(","))
    if not classes or classes != native_hashes(jar) or classes != pinned["class_sha256"]:
        raise WorldgenError("native class hashes differ from pinned JAR")
    if audit["code_source"] != "<configured-original-jar>":
        source = urlparse(audit["code_source"])
        if source.scheme != "file" or source.netloc or source.query or source.fragment \
                or Path(unquote(source.path)).resolve() != jar.resolve():
            raise WorldgenError("native class code source differs from configured JAR")
    if audit["world_type"] != "xa.a(0):rh" or audit["world_constructors"] != "0" \
            or audit["synthetic_fd_ctor_calls"] != "0" or audit["save_access"] != "false" \
            or audit["save_api_calls"] != "0":
        raise WorldgenError("forbidden world constructor or save access in audit")
    n = len(cases)
    counts = {"chunk_seed_resets": n, "xv_constructors": n, "yf_constructors": n,
              "xv_biome_calls": n, "xv_climate_calls": n, "yf_terrain_calls": n,
              "yf_surface_calls": n, "cave_calls": n, "heightmap_calls": n,
              "per_array_sha_rows": 12 * n, "biome_name_rows": n, "case_count": n}
    for key, expected in counts.items():
        if audit.get(key) != str(expected):
            raise WorldgenError("native invocation count differs: " + key)
    for key, expected in pinned["audit_constants"].items():
        if audit.get(key) != expected:
            raise WorldgenError("pinned native audit field differs: " + key)
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise WorldgenError("bootstrap capture differs")
    if audit["output_sha256"] != sha256(data):
        raise WorldgenError("audit output hash differs from captured TSV")
    if set(record["names"]) != {case[0] for case in cases} or set(record["arrays"]) != {case[0] for case in cases}:
        raise WorldgenError("audit array/name rows do not cover all cases")
    for case_id, names in record["names"].items():
        if len(names) != 256 or any(not name for name in names):
            raise WorldgenError("biome names row malformed: " + case_id)
    for case_id, arrays in record["arrays"].items():
        if set(arrays) != set(ARRAY_ORDER) or any(not SHA.fullmatch(value) for value in arrays.values()):
            raise WorldgenError("array SHA rows malformed: " + case_id)


def verify_output_against_audit(record, fields, cases):
    for case_id, arrays in fields.items():
        for name in ARRAY_ORDER:
            if record["arrays"][case_id][name] != sha256(bytes.fromhex(arrays[name])):
                raise WorldgenError("audit array SHA mismatch: " + case_id + "/" + name)


def mutations(data, cases):
    rows = data.splitlines(keepends=True)
    first = rows[0].decode("ascii").rstrip("\n").split("\t")
    first[4] = ("0" if first[4][0] != "0" else "1") + first[4][1:]
    mutated_first = ("\t".join(first) + "\n").encode("ascii") + b"".join(rows[1:])
    uppercase_first = list(first)
    uppercase_first[4] = uppercase_first[4].upper()
    uppercase = ("\t".join(uppercase_first) + "\n").encode("ascii") + b"".join(rows[1:])
    return {
        "block_id": mutated_first,
        "truncated": b"".join(rows[:-1]),
        "reordered": b"".join(rows[1:] + rows[:1]),
        "extra": data + rows[0],
        "uppercase": uppercase,
    }


def check_fixtures(root=ROOT):
    path = root / FIXTURES
    required = ("input.tsv", "native.tsv", "native-repeat.tsv", "native.audit",
                "native-repeat.audit", "summary.json", "provenance.md")
    for name in required:
        if not (path / name).is_file():
            raise WorldgenError("fixture missing: " + name)
    data = (path / "input.tsv").read_bytes()
    cases = parse_input(data)
    if cases != input_rows() or data != input_bytes():
        raise WorldgenError("input corpus differs from canonical seed/chunk list")
    output = (path / "native.tsv").read_bytes()
    repeat = (path / "native-repeat.tsv").read_bytes()
    if output != repeat:
        raise WorldgenError("two native captures differ")
    fields = parse_output(output, cases)
    parse_output(repeat, cases)
    jar = jar_path(root)
    pinned = __import__("json").loads((path / "summary.json").read_text())
    if pinned.get("input_sha256") != sha256(data) or pinned.get("native_sha256") != sha256(output) \
            or pinned.get("audit_sha256") != sha256((path / "native.audit").read_bytes()) \
            or pinned.get("oracle_sha256") != sha256((root / ORACLE).read_bytes()):
        raise WorldgenError("summary.json pin differs from fixtures")
    if pinned.get("class_sha256") != native_hashes(jar):
        raise WorldgenError("summary.json class hashes differ from JAR")
    first = parse_audit(normalize_audit((path / "native.audit").read_bytes()))
    second = parse_audit(normalize_audit((path / "native-repeat.audit").read_bytes()))
    if first != second:
        raise WorldgenError("native audits differ")
    for record in (first, second):
        validate_audit(record, cases, output, jar, pinned)
        verify_output_against_audit(record, fields, cases)
    for label, changed in mutations(output, cases).items():
        try:
            parse_output(changed, cases)
        except WorldgenError:
            continue
        raise WorldgenError("mutation was not rejected: " + label)
    return cases, output, first


def write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = jar or jar_path(root)
    if sha256(jar.read_bytes()) != JAR_SHA:
        raise WorldgenError("wrong client JAR SHA-256")
    data = input_bytes()
    cases = parse_input(data)
    first, second = live_capture(jar, data, timeout)
    for result in (first, second):
        if result.returncode != 0:
            raise WorldgenError("native oracle failed: " + result.stderr.decode("utf-8", "replace")[:2000])
        if result.stdout.startswith(b"WORLDGEN_") or b"Traceback" in result.stderr:
            raise WorldgenError("bootstrap/error output polluted native stdout/stderr")
    if first.stdout != second.stdout or normalize_audit(first.stderr) != normalize_audit(second.stderr):
        raise WorldgenError("two independent JVM captures are not byte-identical")
    fields = parse_output(first.stdout, cases)
    record = parse_audit(normalize_audit(first.stderr))
    validate_audit(record, cases, first.stdout, jar,
                   {"class_sha256": native_hashes(jar), "audit_constants": {}})
    verify_output_against_audit(record, fields, cases)
    path = root / FIXTURES
    path.mkdir(parents=True, exist_ok=True)
    audit = normalize_audit(first.stderr)
    (path / "input.tsv").write_bytes(data)
    (path / "native.tsv").write_bytes(first.stdout)
    (path / "native-repeat.tsv").write_bytes(second.stdout)
    (path / "native.audit").write_bytes(audit)
    (path / "native-repeat.audit").write_bytes(normalize_audit(second.stderr))
    summary = {
        "schema_version": 1, "suite": "worldgen", "case_count": len(cases),
        "jar_sha256": JAR_SHA, "input_sha256": sha256(data),
        "native_sha256": sha256(first.stdout), "audit_sha256": sha256(audit),
        "oracle_sha256": sha256((root / ORACLE).read_bytes()),
        "class_sha256": native_hashes(jar),
        "audit_constants": {key: record["audit"][key] for key in
                            ("bootstrap_bytes", "bootstrap_sha", "bootstrap_base64",
                             "fd_s_reads", "fd_a_reads", "stub_chunk_reads", "stub_chunk_creates",
                             "stub_other_calls", "reflective_native_calls")},
        "array_order": list(ARRAY_ORDER), "noise_labels": list(NOISE_LABELS),
        "field_hex_lengths": FIELD_HEX,
        "capture_sha256_preimage": "block_ids||metadata||height||biome_ids||temperature||rainfall||mixing||noise_g||noise_h||noise_d||noise_e||noise_f (big-endian f64 bits)",
    }
    import json
    (path / "summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    return cases, first.stdout, record


# ---------------------------------------------------------------------------
# WORLDGEN-EXT-001: LargeBiomes (ay -> jd) corpus and the Flat determination.
# Additive: none of the WORLDGEN-001 constants/functions above are changed.
# ---------------------------------------------------------------------------

EXT_FIXTURES = Path("tests/fixtures/worldgen_ext")
EXT_ORACLE = Path("tools/oracle/src/WorldGenExtOracle.java")
EXT_CASE_COUNT = len(SEEDS) * len(CHUNKS)
EXT_INPUT_HEADER = "WORLDGEN_EXT_INPUT\t1\tlarge"
EXT_NATIVE_HEADER = (f"WORLDGEN_EXT_NATIVE\t1\t{JAR_SHA}\tlarge\tay\tjd"
                     f"\tcases={EXT_CASE_COUNT}\trows={EXT_CASE_COUNT * 6}")
EXT_AUDIT_HEADER = "WORLDGEN_EXT_AUDIT\t1"
EXT_FLAT_HEADER = f"WORLDGEN_EXT_FLAT\t1\t{JAR_SHA}\tsupported=false"
EXT_FLAT_LINE = (f"{EXT_FLAT_HEADER}\tworld_types=-1:wd,0:rh,1:ay,2:absent"
                 f"\tflat_provider=none\tnether_provider=qn\tdimension=-1")
EXT_FLAT_ROWS = (
    ("WORLD_TYPE", "-1", "wd", "xa.a(-1)", "nether"),
    ("WORLD_TYPE", "0", "rh", "xa.a(0)", "normal"),
    ("WORLD_TYPE", "1", "ay", "xa.a(1)", "large_biomes"),
    ("WORLD_TYPE", "2", "-", "xa.a(2)", "absent"),
    ("PROVIDER", "-1", "wd", "qn", "wd.b()"),
    ("PROVIDER", "0", "rh", "yf", "xa.b()"),
    ("PROVIDER", "1", "ay", "jd", "ay.b()"),
)
# Native LargeBiomes sampling grid: g/h are 3x3, d/e/f are 3x33x3.
EXT_FIELD_HEX = dict(FIELD_HEX, g=9 * 16, h=9 * 16, d=297 * 16, e=297 * 16, f=297 * 16)
EXT_REQUIRED_AUDIT = tuple(key for key in REQUIRED_AUDIT
                          if key not in ("yf_constructors", "yf_terrain_calls",
                                         "yf_surface_calls")) + (
    "provider", "xa_type_calls", "ay_constructors", "jd_constructors", "xv_constructors",
    "chunk_seed_resets", "xv_biome_calls", "xv_climate_calls", "jd_terrain_calls",
    "jd_surface_calls", "cave_calls", "heightmap_calls", "fd_s_reads", "fd_a_reads",
    "stub_chunk_reads", "stub_chunk_creates", "stub_other_calls", "reflective_native_calls")


def ext_input_rows():
    return input_rows()


def ext_input_bytes():
    return (EXT_INPUT_HEADER + "\n"
            + "".join(f"{case_id}\t{seed}\t{cx}\t{cz}\n"
                      for case_id, seed, cx, cz in ext_input_rows())).encode("ascii")


def parse_ext_input(data):
    rows = lines(data, "ext input")
    if rows[0] != EXT_INPUT_HEADER:
        raise WorldgenError("ext input header must be exactly: " + EXT_INPUT_HEADER)
    cases = parse_input(("\n".join(rows[1:]) + "\n").encode("ascii"))
    if cases != ext_input_rows():
        raise WorldgenError("ext input differs from the canonical seed/chunk list")
    return cases


def parse_ext_output(data, cases):
    rows = lines(data, "ext native")
    if rows[0] != EXT_NATIVE_HEADER:
        raise WorldgenError("ext native header must be exactly: " + EXT_NATIVE_HEADER)
    if len(rows) != 1 + len(cases) * 6:
        raise WorldgenError("ext native row count must be exactly six per case plus header")
    fields = parse_output(("\n".join(rows[1:]) + "\n").encode("ascii"), cases, EXT_FIELD_HEX)
    for case_id, arrays in fields.items():
        for name, width in EXT_FIELD_HEX.items():
            key = "noise_" + name if name in NOISE_LABELS else name
            if len(arrays[key]) != width:
                raise WorldgenError(f"ext field width differs: {case_id}/{name}")
    return fields


def parse_ext_audit(raw):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise WorldgenError("ext audit must be ASCII") from error
    if not text.endswith("\n"):
        raise WorldgenError("ext audit requires final LF")
    rows = text[:-1].split("\n")
    if not rows or not rows[-1].startswith(EXT_AUDIT_HEADER + "\t"):
        raise WorldgenError("ext native audit header missing or malformed")
    audit = {}
    for item in rows[-1].split("\t")[2:]:
        if "=" not in item:
            raise WorldgenError("malformed ext audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in audit or not key:
            raise WorldgenError("duplicate/empty ext audit field: " + key)
        audit[key] = value
    arrays, names = {}, {}
    for row in rows[:-1]:
        parts = row.split("\t")
        if len(parts) >= 4 and parts[0] == "WORLDGEN_ARRAY_SHA":
            if parts[2] in arrays.setdefault(parts[1], {}):
                raise WorldgenError("duplicate ext array SHA row")
            arrays[parts[1]][parts[2]] = parts[3]
        elif len(parts) >= 3 and parts[0] == "WORLDGEN_BIOME_NAMES":
            if parts[1] in names:
                raise WorldgenError("duplicate ext biome names row")
            names[parts[1]] = parts[2:]
        else:
            raise WorldgenError("unknown ext audit row: " + row[:60])
    return {"audit": audit, "arrays": arrays, "names": names}


def ext_validate_audit(record, cases, data, jar, pinned):
    audit = record["audit"]
    for key in EXT_REQUIRED_AUDIT:
        if key not in audit:
            raise WorldgenError("ext native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or sha256(jar.read_bytes()) != JAR_SHA:
        raise WorldgenError("JAR hash differs in ext native audit")
    classes = dict(item.split(":", 1) for item in audit["classes"].rstrip(",").split(","))
    if not classes or classes != native_hashes(jar) or classes != pinned["class_sha256"]:
        raise WorldgenError("ext native class hashes differ from pinned JAR")
    if audit["code_source"] != "<configured-original-jar>":
        source = urlparse(audit["code_source"])
        if source.scheme != "file" or source.netloc or source.query or source.fragment \
                or Path(unquote(source.path)).resolve() != jar.resolve():
            raise WorldgenError("ext native class code source differs from configured JAR")
    if audit["world_type"] != "xa.a(1):ay" or audit["provider"] != "ay.b():jd" \
            or audit["world_constructors"] != "0" \
            or audit["synthetic_fd_ctor_calls"] != "0" or audit["save_access"] != "false" \
            or audit["save_api_calls"] != "0":
        raise WorldgenError("forbidden world constructor, save access or world type in ext audit")
    n = len(cases)
    counts = {"xa_type_calls": n, "ay_constructors": n, "jd_constructors": n,
              "xv_constructors": n, "chunk_seed_resets": n, "xv_biome_calls": n,
              "xv_climate_calls": n, "jd_terrain_calls": n, "jd_surface_calls": n,
              "cave_calls": n, "heightmap_calls": n, "per_array_sha_rows": 12 * n,
              "biome_name_rows": n, "case_count": n}
    for key, expected in counts.items():
        if audit.get(key) != str(expected):
            raise WorldgenError("ext native invocation count differs: " + key)
    for key, expected in pinned["audit_constants"].items():
        if audit.get(key) != expected:
            raise WorldgenError("pinned ext native audit field differs: " + key)
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise WorldgenError("ext bootstrap capture differs")
    if audit["output_sha256"] != sha256(data):
        raise WorldgenError("ext audit output hash differs from captured TSV")
    if set(record["names"]) != {case[0] for case in cases} \
            or set(record["arrays"]) != {case[0] for case in cases}:
        raise WorldgenError("ext audit array/name rows do not cover all cases")
    for case_id, names in record["names"].items():
        if len(names) != 256 or any(not name for name in names):
            raise WorldgenError("ext biome names row malformed: " + case_id)
    for case_id, arrays in record["arrays"].items():
        if set(arrays) != set(ARRAY_ORDER) or any(not SHA.fullmatch(value)
                                                 for value in arrays.values()):
            raise WorldgenError("ext array SHA rows malformed: " + case_id)


def parse_ext_flat(data, jar=None):
    rows = lines(data, "ext flat")
    if rows[0] != EXT_FLAT_HEADER:
        raise WorldgenError("ext flat header must be exactly: " + EXT_FLAT_HEADER)
    if len(rows) != 2 + len(EXT_FLAT_ROWS):
        raise WorldgenError("ext flat document must contain exactly the pinned rows")
    for number, (expected, row) in enumerate(zip(EXT_FLAT_ROWS, rows[1:1 + len(EXT_FLAT_ROWS)]), 2):
        if tuple(row.split("\t")) != expected:
            raise WorldgenError(f"ext flat row {number} differs from pinned javap facts")
    parts = rows[-1].split("\t")
    if len(parts) != 3 or parts[0] != "CLASS_SHA256" or parts[1] != "qn" \
            or not SHA.fullmatch(parts[2]):
        raise WorldgenError("ext flat class pin row malformed")
    if jar is not None and parts[2] != class_hash(jar, "qn"):
        raise WorldgenError("ext flat qn class hash differs from pinned JAR")
    return {"supported": False, "world_types": dict((row[1], row[2]) for row in EXT_FLAT_ROWS
                                                    if row[0] == "WORLD_TYPE"),
            "providers": dict((row[2], row[3]) for row in EXT_FLAT_ROWS if row[0] == "PROVIDER"),
            "qn_sha256": parts[2]}


def class_hash(jar, name):
    with zipfile.ZipFile(jar) as archive:
        return sha256(archive.read(name + ".class"))


def ext_mutations(data, cases):
    rows = data.splitlines(keepends=True)
    header, first = rows[0], rows[1]
    parts = first.decode("ascii").rstrip("\n").split("\t")
    changed = list(parts)
    changed[4] = ("0" if changed[4][0] != "0" else "1") + changed[4][1:]
    second = rows[2].decode("ascii").rstrip("\n").split("\t")
    uppercase = list(second)
    uppercase[3] = uppercase[3].upper()
    second[2] = "h" if second[2] == "g" else "g"
    return {
        "header_mode": (EXT_NATIVE_HEADER.replace("\tlarge\t", "\tflat\t") + "\n")
                       .encode("ascii") + b"".join(rows[1:]),
        "header_jar": (EXT_NATIVE_HEADER.replace(JAR_SHA, "0" * 64) + "\n")
                      .encode("ascii") + b"".join(rows[1:]),
        "missing_header": b"".join(rows[1:]),
        "block_id": (header + ("\t".join(changed) + "\n").encode("ascii")
                     + b"".join(rows[2:])),
        "uppercase": (header + first + ("\t".join(uppercase) + "\n").encode("ascii")
                      + b"".join(rows[3:])),
        "noise_label": (header + first + ("\t".join(second) + "\n").encode("ascii")
                        + b"".join(rows[3:])),
        "truncated": b"".join(rows[:-1]),
        "reordered": header + b"".join(rows[2:] + rows[1:2]),
        "extra": data + rows[1],
    }


def ext_check_fixtures(root=ROOT):
    path = root / EXT_FIXTURES
    required = ("input.tsv", "native.tsv", "native.audit", "flat.tsv", "summary.json",
                "provenance.md")
    for name in required:
        if not (path / name).is_file():
            raise WorldgenError("ext fixture missing: " + name)
    data = (path / "input.tsv").read_bytes()
    cases = parse_ext_input(data)
    if data != ext_input_bytes():
        raise WorldgenError("ext input corpus is not canonical")
    output = (path / "native.tsv").read_bytes()
    fields = parse_ext_output(output, cases)
    jar = jar_path(root)
    import json
    pinned = json.loads((path / "summary.json").read_text())
    legacy = json.loads((root / FIXTURES / "summary.json").read_text())
    for key, expected in (("jar_sha256", JAR_SHA), ("input_sha256", sha256(data)),
                          ("native_sha256", sha256(output)),
                          ("native_repeat_sha256", sha256(output)),
                          ("audit_sha256", sha256((path / "native.audit").read_bytes())),
                          ("oracle_sha256", sha256((root / EXT_ORACLE).read_bytes())),
                          ("legacy_oracle_sha256", legacy["oracle_sha256"]),
                          ("case_count", len(cases)), ("row_count", len(cases) * 6)):
        if pinned.get(key) != expected:
            raise WorldgenError("ext summary pin differs: " + key)
    if pinned.get("class_sha256") != native_hashes(jar):
        raise WorldgenError("ext summary class hashes differ from JAR")
    if pinned.get("flat_class_sha256") != {"qn": class_hash(jar, "qn")}:
        raise WorldgenError("ext summary flat class hash differs from JAR")
    if pinned.get("field_hex_lengths") != EXT_FIELD_HEX:
        raise WorldgenError("ext summary field widths differ")
    record = parse_ext_audit(normalize_audit((path / "native.audit").read_bytes()))
    ext_validate_audit(record, cases, output, jar, pinned)
    verify_output_against_audit(record, fields, cases)
    parse_ext_flat((path / "flat.tsv").read_bytes(), jar)
    for label, changed in ext_mutations(output, cases).items():
        try:
            parse_ext_output(changed, cases)
        except WorldgenError:
            continue
        raise WorldgenError("ext mutation was not rejected: " + label)
    return cases, output, record


def compile_ext_oracle(jar, classes, root=ROOT):
    javac = shutil.which("javac")
    if javac is None:
        raise WorldgenError("javac unavailable")
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(root / ORACLE), str(root / EXT_ORACLE)]
    result = subprocess.run(command, capture_output=True, check=False, timeout=60)
    if result.returncode:
        raise WorldgenError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_ext_oracle(jar, classes, data, mode="large", timeout=120):
    java = shutil.which("java")
    if java is None:
        raise WorldgenError("java unavailable")
    return subprocess.run([java, "-XX:-UsePerfData", "-cp",
                           os.pathsep.join((str(classes), str(jar))),
                           "WorldGenExtOracle", str(jar), mode],
                          input=data, capture_output=True, check=False, timeout=timeout)


def live_ext_capture(jar, data, timeout=120, root=ROOT):
    with tempfile.TemporaryDirectory(prefix="worldgen-ext-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_ext_oracle(jar, classes, root)
        first = run_ext_oracle(jar, classes, data, "large", timeout)
        second = run_ext_oracle(jar, classes, data, "large", timeout)
        flat = run_ext_oracle(jar, classes, b"", "flat", timeout)
    return first, second, flat


def ext_write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = jar or jar_path(root)
    if sha256(jar.read_bytes()) != JAR_SHA:
        raise WorldgenError("wrong client JAR SHA-256")
    data = ext_input_bytes()
    cases = parse_ext_input(data)
    first, second, flat = live_ext_capture(jar, data, timeout, root)
    for result in (first, second):
        if result.returncode != 0:
            raise WorldgenError("ext native oracle failed: "
                                + result.stderr.decode("utf-8", "replace")[:2000])
        if not result.stdout.startswith(b"WORLDGEN_EXT_NATIVE\t") or b"Traceback" in result.stderr:
            raise WorldgenError("ext bootstrap/error output polluted native stdout/stderr")
    if first.stdout != second.stdout \
            or normalize_audit(first.stderr) != normalize_audit(second.stderr):
        raise WorldgenError("two independent ext JVM captures are not byte-identical")
    if flat.returncode != 3 or flat.stdout or flat.stderr.decode("ascii") != EXT_FLAT_LINE + "\n":
        raise WorldgenError("flat determination mode did not report the pinned unsupported fact")
    fields = parse_ext_output(first.stdout, cases)
    record = parse_ext_audit(normalize_audit(first.stderr))
    ext_validate_audit(record, cases, first.stdout, jar,
                       {"class_sha256": native_hashes(jar), "audit_constants": {}})
    verify_output_against_audit(record, fields, cases)
    path = root / EXT_FIXTURES
    path.mkdir(parents=True, exist_ok=True)
    audit = normalize_audit(first.stderr)
    (path / "input.tsv").write_bytes(data)
    (path / "native.tsv").write_bytes(first.stdout)
    (path / "native.audit").write_bytes(audit)
    flat_text = "\n".join([EXT_FLAT_HEADER]
                         + ["\t".join(row) for row in EXT_FLAT_ROWS]
                         + [f"CLASS_SHA256\tqn\t{class_hash(jar, 'qn')}"]) + "\n"
    (path / "flat.tsv").write_text(flat_text)
    summary = {
        "schema_version": 1, "suite": "worldgen-ext", "mode": "large",
        "case_count": len(cases), "row_count": len(cases) * 6,
        "jar_sha256": JAR_SHA, "input_sha256": sha256(data),
        "native_sha256": sha256(first.stdout),
        "native_repeat_sha256": sha256(second.stdout),
        "audit_sha256": sha256(audit),
        "oracle_sha256": sha256((root / EXT_ORACLE).read_bytes()),
        "legacy_oracle_sha256": sha256((root / ORACLE).read_bytes()),
        "class_sha256": native_hashes(jar),
        "flat_class_sha256": {"qn": class_hash(jar, "qn")},
        "audit_constants": {key: record["audit"][key] for key in
                            ("bootstrap_bytes", "bootstrap_sha", "bootstrap_base64",
                             "fd_s_reads", "fd_a_reads", "stub_chunk_reads",
                             "stub_chunk_creates", "stub_other_calls",
                             "reflective_native_calls")},
        "array_order": list(ARRAY_ORDER), "noise_labels": list(NOISE_LABELS),
        "field_hex_lengths": EXT_FIELD_HEX,
        "flat_supported": False,
        "capture_sha256_preimage": ("block_ids||metadata||height||biome_ids||temperature||"
                                   "rainfall||mixing||noise_g||noise_h||noise_d||noise_e||"
                                   "noise_f (big-endian f64 bits)"),
    }
    import json
    (path / "summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    return cases, first.stdout, record


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="recapture fixtures with two fresh JVMs")
    parser.add_argument("--live", action="store_true", help="compare live native capture with committed fixtures")
    parser.add_argument("--ext", action="store_true", help="WORLDGEN-EXT-001 LargeBiomes suite")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args(argv)
    try:
        if args.ext:
            if args.write:
                ext_write_fixtures(timeout=args.timeout, jar=args.jar)
                cases, output, _ = ext_check_fixtures()
                print(f"PASS: wrote/verified WORLDGEN-EXT-001 fixtures; cases={len(cases)}; "
                      f"native_sha256={sha256(output)}")
                return 0
            cases, output, _ = ext_check_fixtures()
            if args.live:
                jar = args.jar or jar_path()
                data = (ROOT / EXT_FIXTURES / "input.tsv").read_bytes()
                first, second, flat = live_ext_capture(jar, data, args.timeout)
                if first.stdout != output or second.stdout != output:
                    raise WorldgenError("live ext native capture differs from fixture")
                if normalize_audit(first.stderr) != normalize_audit(second.stderr):
                    raise WorldgenError("live ext native audits differ")
                if flat.returncode != 3 or flat.stdout \
                        or flat.stderr.decode("ascii") != EXT_FLAT_LINE + "\n":
                    raise WorldgenError("live flat determination differs")
            print(f"PASS: WORLDGEN-EXT-001 fixtures; cases={len(cases)}; "
                  f"native_sha256={sha256(output)}")
            return 0
        if args.write:
            write_fixtures(timeout=args.timeout, jar=args.jar)
            cases, output, _ = check_fixtures()
            print(f"PASS: wrote/verified WORLDGEN-001 fixtures; cases={len(cases)}; "
                  f"native_sha256={sha256(output)}")
            return 0
        cases, output, _ = check_fixtures()
        if args.live:
            jar = args.jar or jar_path()
            data = (ROOT / FIXTURES / "input.tsv").read_bytes()
            first, second = live_capture(jar, data, args.timeout)
            if first.stdout != output or second.stdout != output:
                raise WorldgenError("live native capture differs from fixture")
            if normalize_audit(first.stderr) != normalize_audit(second.stderr):
                raise WorldgenError("live native audits differ")
        print(f"PASS: WORLDGEN-001 fixtures; cases={len(cases)}; native_sha256={sha256(output)}")
        return 0
    except (WorldgenError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
