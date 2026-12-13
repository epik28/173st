#!/usr/bin/env python3
"""POPULATE-001 native corpus: strict TSV parsing, pinned fixtures, two-JVM capture."""

import argparse
import base64
from pathlib import Path
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parents[2]
ORACLE = Path("tools/oracle/src/PopulateOracle.java")
STUBS = Path("tools/oracle/src/populate_stub")
FIXTURES = Path("tests/fixtures/populate")
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"

SEEDS = [0, 1, -1, -(1 << 63), (1 << 63) - 1, 12345]
CHUNKS = [(0, 0), (-1, 0), (0, -1), (-1, -1), (7, -3)]
HELL_SEED = 0
FEATURES = ("dj", "er", "ms", "fl", "ap", "kt", "be", "ir", "wx", "fx", "xo")
CLASS_NAMES = ("cl", "xa", "xv", "yf", "jd", "lm", "fd", "uu", "kd", "fv", "rh", "ay", "wd",
               "wi", "eb", "ln", "wb", "ow", "sn", "iz", "gk", "wt") + FEATURES
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
HEX = re.compile(r"[0-9a-f]+")
SHA = re.compile(r"[0-9a-f]{64}")
SIGNED = re.compile(r"-?(0|[1-9][0-9]*)")
KIND_CODE = {"I": ("int", None), "B": ("int", 1), "L": ("long", None),
             "D": ("double", None), "F": ("float", None), "Z": ("boolean", None)}
MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
AUDIT_HEADER = "POPULATE_NATIVE_AUDIT\t1"
BASE_AUDIT_HEADER = "POPULATE_BASE_AUDIT\t1"
TSV_HEADER = b"populate-tsv\t1\n"
GROUP_SIZES = {"rng": 16, "cell": 8}
FIELD_HEX = {"blocks": 65536, "metadata": 32768, "height": 512, "biomes": 512,
             "temperature": 4096, "rainfall": 4096, "mixing": 4096}
REQUIRED_AUDIT = (
    "jar", "code_source", "classes", "shadow_classes", "world_constructors",
    "synthetic_fd_ctor_calls", "save_access", "save_api_calls", "case_count",
    "chunk_reads", "chunk_creates", "chunk_preloaded", "block_reads", "write_calls",
    "feature_attempts", "feature_successes", "feature_counts", "rng_draws", "cells",
    "markers", "yf_constructors", "jd_constructors", "xv_constructors", "seed_reads",
    "fd_a_reads", "base_terrain_calls", "base_surface_calls", "base_cave_calls",
    "base_heightmap_calls", "population_calls", "reflective_native_calls",
    "output_sha256", "bootstrap_bytes", "bootstrap_sha", "bootstrap_base64")


class PopulateError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def decimal(text, lo, hi):
    if not DECIMAL.fullmatch(text):
        raise PopulateError("noncanonical decimal: " + text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise PopulateError("decimal outside domain: " + text[:40])
    return value


def input_rows():
    rows = []
    for seed_index, seed in enumerate(SEEDS):
        for chunk_index, (cx, cz) in enumerate(CHUNKS):
            rows.append((f"s{seed_index:02d}c{chunk_index:02d}", seed, cx, cz, "normal"))
    for chunk_index, (cx, cz) in enumerate(CHUNKS):
        rows.append((f"h00c{chunk_index:02d}", HELL_SEED, cx, cz, "hell"))
    return rows


def base_input_bytes():
    return "".join(f"{case_id}\t{seed}\t{cx}\t{cz}\t{kind}\n"
                   for case_id, seed, cx, cz, kind in input_rows()).encode("ascii")


def lines(data, label, header=None):
    if not data or len(data) > MAX_BYTES:
        raise PopulateError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise PopulateError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise PopulateError(label + " requires final LF")
    rows = text[:-1].split("\n")
    if header is not None:
        if not rows or rows[0] != header:
            raise PopulateError(label + " header missing or malformed")
        rows = rows[1:]
    if len(rows) > MAX_ROWS:
        raise PopulateError(label + " exceeds 100000 rows")
    return rows


def parse_base_input(data):
    cases = []
    seen = set()
    for number, row in enumerate(lines(data, "base input"), 1):
        parts = row.split("\t")
        if len(parts) != 5 or not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise PopulateError(f"base input row {number}: invalid ID/arity or duplicate")
        if parts[4] not in ("normal", "hell"):
            raise PopulateError(f"base input row {number}: invalid kind")
        seen.add(parts[0])
        cases.append((parts[0], decimal(parts[1], -(1 << 63), (1 << 63) - 1),
                      decimal(parts[2], -(1 << 31), (1 << 31) - 1),
                      decimal(parts[3], -(1 << 31), (1 << 31) - 1), parts[4]))
    if not cases:
        raise PopulateError("base input contains no cases")
    return cases


def parse_input(data):
    cases = []
    seen = set()
    for number, row in enumerate(lines(data, "input"), 1):
        parts = row.split("\t")
        if len(parts) != 12 or not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise PopulateError(f"input row {number}: invalid ID/arity or duplicate")
        if parts[4] not in ("normal", "hell"):
            raise PopulateError(f"input row {number}: invalid kind")
        seen.add(parts[0])
        record = {"id": parts[0],
                  "seed": decimal(parts[1], -(1 << 63), (1 << 63) - 1),
                  "cx": decimal(parts[2], -(1 << 31), (1 << 31) - 1),
                  "cz": decimal(parts[3], -(1 << 31), (1 << 31) - 1),
                  "kind": parts[4]}
        for index, name in enumerate(("blocks", "metadata", "height", "biomes"), 5):
            raw = bytes.fromhex(parts[index]) if HEX.fullmatch(parts[index]) else None
            if raw is None or len(raw) * 2 != FIELD_HEX[name]:
                raise PopulateError(f"input row {number}: invalid {name} hex")
            record[name] = raw
        for index, name in enumerate(("temperature", "rainfall", "mixing"), 9):
            if not HEX.fullmatch(parts[index]) or len(parts[index]) != FIELD_HEX[name]:
                raise PopulateError(f"input row {number}: invalid {name} bits")
            record[name] = bytes.fromhex(parts[index])
        cases.append(record)
    if not cases:
        raise PopulateError("input contains no cases")
    return cases


def canonical_cases(cases):
    return [(case["id"], case["seed"], case["cx"], case["cz"], case["kind"]) for case in cases]


def parse_rec_rng(rec, callers):
    parts = rec.split(":")
    if len(parts) != 4:
        raise PopulateError("rng record arity")
    kind, bound, value, caller = parts
    if kind not in KIND_CODE:
        raise PopulateError("rng kind")
    if KIND_CODE[kind][0] == "int" and KIND_CODE[kind][1] is not None:
        decimal(bound, 1, (1 << 31) - 1)
    elif bound != "-":
        raise PopulateError("rng bound must be '-' for " + kind)
    if kind in ("I", "B"):
        decimal(value, -(1 << 31), (1 << 31) - 1)
    elif kind == "L":
        decimal(value, -(1 << 63), (1 << 63) - 1)
    elif kind == "Z":
        if value not in ("0", "1"):
            raise PopulateError("boolean rng value")
    elif kind == "D":
        if not HEX.fullmatch(value) or len(value) != 16:
            raise PopulateError("double rng bits")
    else:
        if not HEX.fullmatch(value) or len(value) != 8:
            raise PopulateError("float rng bits")
    index = decimal(caller, 0, len(callers) - 1)
    return {"kind": kind, "bound": bound, "value": value, "caller": callers[index]}


def parse_rec_cell(rec):
    parts = rec.split(",")
    if len(parts) != 5:
        raise PopulateError("cell record arity")
    x, y, z = (int(decimal(parts[i], -(1 << 31), (1 << 31) - 1)) for i in range(3))
    if not 0 <= y < 128:
        raise PopulateError("cell y outside world")
    before = parse_block(parts[3])
    after = parse_block(parts[4])
    if before == after:
        raise PopulateError("cell record without change")
    return {"x": x, "y": y, "z": z, "before": before, "after": after}


def parse_block(value):
    parts = value.split(":")
    if len(parts) != 2:
        raise PopulateError("block arity")
    return (int(decimal(parts[0], 0, 255)), int(decimal(parts[1], 0, 15)))


def parse_output(data, cases):
    rows = lines(data, "output", header=TSV_HEADER.decode("ascii").rstrip("\n"))
    expected = {case["id"]: case for case in cases}
    parsed = []
    position = 0
    for case in cases:
        if position >= len(rows):
            raise PopulateError("output truncated before case " + case["id"])
        case_id = case["id"]
        parts = rows[position].split("\t")
        if len(parts) != 6 or parts[0] != "case" or parts[1] != case_id:
            raise PopulateError(f"output row {position + 1}: case row mismatch")
        if (decimal(parts[2], -(1 << 63), (1 << 63) - 1), decimal(parts[3], -(1 << 31), (1 << 31) - 1),
                decimal(parts[4], -(1 << 31), (1 << 31) - 1), parts[5]) != (
                case["seed"], case["cx"], case["cz"], case["kind"]):
            raise PopulateError(f"output row {position + 1}: case input mismatch")
        record = {"id": case_id, "neighbors": [], "features": [], "rng": [], "cells": [], "markers": []}
        position += 1
        parts = rows[position].split("\t") if position < len(rows) else []
        if len(parts) != 5 or parts[0] != "base" or parts[1] != case_id or not all(SHA.fullmatch(v) for v in parts[2:]):
            raise PopulateError(f"output row {position + 1}: base row malformed")
        if parts[2] != sha256(case["blocks"]) or parts[3] != sha256(case["metadata"]) or parts[4] != sha256(case["height"]):
            raise PopulateError("base row differs from input base chunk: " + case_id)
        record["base"] = parts[2:]
        position += 1
        while position < len(rows) and rows[position].startswith("neighbor\t"):
            parts = rows[position].split("\t")
            if len(parts) != 7 or parts[1] != case_id:
                raise PopulateError(f"output row {position + 1}: neighbor row malformed")
            seq = decimal(parts[2], 0, MAX_ROWS)
            if seq != len(record["neighbors"]):
                raise PopulateError(f"output row {position + 1}: neighbor sequence gap")
            dx = decimal(parts[3], -16, 16)
            dz = decimal(parts[4], -16, 16)
            if parts[5] not in ("center", "loaded", "created"):
                raise PopulateError(f"output row {position + 1}: neighbor origin")
            count = decimal(parts[6], 1, 1 << 31)
            if any(entry[0] == dx and entry[1] == dz for entry in record["neighbors"]):
                raise PopulateError(f"output row {position + 1}: duplicate neighbor")
            record["neighbors"].append((dx, dz, parts[5], count))
            position += 1
        while position < len(rows) and rows[position].startswith("feature\t"):
            parts = rows[position].split("\t")
            if len(parts) != 9 or parts[1] != case_id:
                raise PopulateError(f"output row {position + 1}: feature row malformed")
            seq = decimal(parts[2], 0, MAX_ROWS)
            if seq != len(record["features"]):
                raise PopulateError(f"output row {position + 1}: feature sequence gap")
            if parts[3] not in FEATURES:
                raise PopulateError(f"output row {position + 1}: unknown feature class")
            args = parts[4]
            if args and not re.fullmatch(r"[0-9]+(,[0-9]+)*", args):
                raise PopulateError(f"output row {position + 1}: feature constructor args")
            x = decimal(parts[5], -(1 << 31), (1 << 31) - 1)
            y = decimal(parts[6], -(1 << 31), (1 << 31) - 1)
            z = decimal(parts[7], -(1 << 31), (1 << 31) - 1)
            if parts[8] not in ("0", "1"):
                raise PopulateError(f"output row {position + 1}: feature success")
            record["features"].append((parts[3], args, x, y, z, parts[8]))
            position += 1
        parts = rows[position].split("\t") if position < len(rows) else []
        if len(parts) < 3 or parts[0] != "callers" or parts[1] != case_id:
            raise PopulateError(f"output row {position + 1}: callers row missing")
        callers = parts[3:]
        if decimal(parts[2], 0, 256) != len(callers) or len(set(callers)) != len(callers) \
                or any(not re.fullmatch(r"[A-Za-z0-9_$.]+", name) for name in callers):
            raise PopulateError(f"output row {position + 1}: callers table malformed")
        record["callers"] = callers
        position += 1
        while position < len(rows) and rows[position].startswith("rng\t"):
            parts = rows[position].split("\t")
            if len(parts) < 4 or parts[1] != case_id:
                raise PopulateError(f"output row {position + 1}: rng row malformed")
            if decimal(parts[2], 0, MAX_ROWS) != len(record["rng"]):
                raise PopulateError(f"output row {position + 1}: rng group index gap")
            records = parts[3:]
            if len(records) > GROUP_SIZES["rng"]:
                raise PopulateError(f"output row {position + 1}: rng group too large")
            record["rng"].extend(parse_rec_rng(rec, callers) for rec in records)
            position += 1
        while position < len(rows) and rows[position].startswith("cell\t"):
            parts = rows[position].split("\t")
            if len(parts) < 4 or parts[1] != case_id:
                raise PopulateError(f"output row {position + 1}: cell row malformed")
            if decimal(parts[2], 0, MAX_ROWS) != len(record["cells"]):
                raise PopulateError(f"output row {position + 1}: cell group index gap")
            records = parts[3:]
            if len(records) > GROUP_SIZES["cell"]:
                raise PopulateError(f"output row {position + 1}: cell group too large")
            record["cells"].extend(parse_rec_cell(rec) for rec in records)
            position += 1
        while position < len(rows) and rows[position].startswith("marker\t"):
            parts = rows[position].split("\t")
            if len(parts) != 9 or parts[1] != case_id:
                raise PopulateError(f"output row {position + 1}: marker row malformed")
            if decimal(parts[2], 0, MAX_ROWS) != len(record["markers"]):
                raise PopulateError(f"output row {position + 1}: marker sequence gap")
            if parts[3] not in ("entity", "tile"):
                raise PopulateError(f"output row {position + 1}: marker type")
            name = parts[4]
            if not re.fullmatch(r"[A-Za-z0-9_$.]+", name):
                raise PopulateError(f"output row {position + 1}: marker name")
            if parts[3] == "tile":
                coords = tuple(decimal(value, -(1 << 31), (1 << 31) - 1) for value in parts[5:8])
            else:
                if not all(HEX.fullmatch(value) and len(value) == 16 for value in parts[5:8]):
                    raise PopulateError(f"output row {position + 1}: entity marker bits")
                coords = tuple(parts[5:8])
            record["markers"].append((parts[3], name, coords))
            position += 1
        parts = rows[position].split("\t") if position < len(rows) else []
        if len(parts) != 6 or parts[0] != "chunk_sha256" or parts[1] != case_id \
                or not all(SHA.fullmatch(value) for value in parts[2:]):
            raise PopulateError(f"output row {position + 1}: chunk_sha256 row missing or malformed")
        record["chunk_sha256"] = parts[2:]
        parsed.append(record)
        position += 1
    if position != len(rows):
        raise PopulateError(f"output has {len(rows) - position} extra rows")
    if len(parsed) != len(expected):
        raise PopulateError("output missing cases")
    for record in parsed:
        centers = [entry for entry in record["neighbors"] if entry[2] == "center"]
        if len(centers) != 1 or centers[0][0] != 0 or centers[0][1] != 0:
            raise PopulateError("neighbor order must contain exactly one center at (0,0)")
    return parsed


def parse_audit(raw, base=False):
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as error:
        raise PopulateError("audit must be ASCII") from error
    if not text.endswith("\n"):
        raise PopulateError("audit requires final LF")
    rows = text[:-1].split("\n")
    header = (BASE_AUDIT_HEADER if base else AUDIT_HEADER) + "\t"
    if len(rows) != 1 or not rows[0].startswith(header):
        raise PopulateError("native audit header missing or malformed")
    audit = {}
    for item in rows[0].split("\t")[2:]:
        if "=" not in item:
            raise PopulateError("malformed audit field: " + item[:60])
        key, value = item.split("=", 1)
        if key in audit or not key:
            raise PopulateError("duplicate/empty audit field: " + key)
        audit[key] = value
    return audit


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
            raise PopulateError("configured client JAR is missing or hash differs")
    if DEFAULT_JAR.is_file() and sha256(DEFAULT_JAR.read_bytes()) == JAR_SHA:
        return DEFAULT_JAR.resolve()
    raise PopulateError("pinned client JAR is unavailable")


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise PopulateError("javac unavailable")
    sources = [str(ROOT / ORACLE)] + [str(path) for path in sorted((ROOT / STUBS).glob("*.java"))]
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes)] + sources
    result = subprocess.run(command, capture_output=True, check=False, timeout=120)
    if result.returncode:
        raise PopulateError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, data, base=False, timeout=240):
    java = shutil.which("java")
    if java is None:
        raise PopulateError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-cp", os.pathsep.join((str(classes), str(jar))),
               "PopulateOracle"] + (["--base", str(jar)] if base else [str(jar)])
    return subprocess.run(command, input=data, capture_output=True, check=False, timeout=timeout)


def live_capture(jar, data, base, timeout=240):
    with tempfile.TemporaryDirectory(prefix="populate-native-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        compile_oracle(jar, classes)
        first = run_oracle(jar, classes, data, base=base, timeout=timeout)
        second = run_oracle(jar, classes, data, base=base, timeout=timeout)
    return first, second


def require_clean(result, label):
    if result.returncode != 0:
        raise PopulateError(f"{label} failed: " + result.stderr.decode("utf-8", "replace")[:2000])
    if b"Traceback" in result.stderr:
        raise PopulateError(f"{label} wrote an error trace")


def validate_base_audit(audit, cases, output, jar):
    if audit.get("jar") != JAR_SHA or sha256(jar.read_bytes()) != JAR_SHA:
        raise PopulateError("JAR hash differs in base audit")
    source = urlparse(audit.get("code_source", ""))
    if audit.get("code_source") != "<configured-original-jar>" and (
            source.scheme != "file" or source.netloc or source.query or source.fragment
            or Path(unquote(source.path)).resolve() != jar.resolve()):
        raise PopulateError("base class code source differs from configured JAR")
    if audit.get("world_constructors") != "0" or audit.get("save_access") != "false":
        raise PopulateError("forbidden world constructor or save access in base audit")
    if audit.get("case_count") != str(len(cases)) or audit.get("output_sha256") != sha256(output):
        raise PopulateError("base audit counts or output hash differ")


def validate_audit(audit, cases, output, jar, pinned):
    for key in REQUIRED_AUDIT:
        if key not in audit:
            raise PopulateError("native audit field missing: " + key)
    if audit["jar"] != JAR_SHA or sha256(jar.read_bytes()) != JAR_SHA:
        raise PopulateError("JAR hash differs in native audit")
    classes = dict(item.split(":", 1) for item in audit["classes"].rstrip(",").split(","))
    if not classes or classes != native_hashes(jar) or classes != pinned["class_sha256"]:
        raise PopulateError("native class hashes differ from pinned JAR")
    source = urlparse(audit["code_source"])
    if audit["code_source"] != "<configured-original-jar>" and (
            source.scheme != "file" or source.netloc or source.query or source.fragment
            or Path(unquote(source.path)).resolve() != jar.resolve()):
        raise PopulateError("native class code source differs from configured JAR")
    shadow = [item for item in audit["shadow_classes"].rstrip(",").split(",") if item]
    if shadow != list(FEATURES):
        raise PopulateError("shadow class list differs")
    if audit["world_constructors"] != "0" or audit["synthetic_fd_ctor_calls"] != "0" \
            or audit["save_access"] != "false" or audit["save_api_calls"] != "0":
        raise PopulateError("forbidden world constructor or save access in audit")
    n = len(cases)
    normal = sum(1 for case in cases if case["kind"] == "normal")
    hell = n - normal
    counts = {"case_count": n, "yf_constructors": normal, "jd_constructors": hell,
              "xv_constructors": n, "population_calls": n, "base_terrain_calls": n,
              "base_surface_calls": n, "base_cave_calls": n, "base_heightmap_calls": n}
    for key, expected in counts.items():
        if audit.get(key) != str(expected):
            raise PopulateError("native invocation count differs: " + key)
    for key, expected in pinned["audit_constants"].items():
        if audit.get(key) != expected:
            raise PopulateError("pinned native audit field differs: " + key)
    bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
    if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
        raise PopulateError("bootstrap capture differs")
    if audit["output_sha256"] != sha256(output):
        raise PopulateError("audit output hash differs from captured TSV")
    parsed = parse_output(output, cases)
    feature_rows = sum(len(record["features"]) for record in parsed)
    rng_rows = sum(len(record["rng"]) for record in parsed)
    cell_rows = sum(len(record["cells"]) for record in parsed)
    marker_rows = sum(len(record["markers"]) for record in parsed)
    if audit["feature_attempts"] != str(feature_rows) or audit["rng_draws"] != str(rng_rows) \
            or audit["cells"] != str(cell_rows) or audit["markers"] != str(marker_rows):
        raise PopulateError("audit capture counts differ from parsed output")
    successes = sum(1 for record in parsed for feature in record["features"] if feature[5] == "1")
    if audit["feature_successes"] != str(successes):
        raise PopulateError("feature success count differs")
    counts_map = {}
    for item in audit["feature_counts"].rstrip(",").split(","):
        if item:
            name, value = item.split(":", 1)
            counts_map[name] = int(value)
    observed = {}
    for record in parsed:
        for feature in record["features"]:
            observed[feature[0]] = observed.get(feature[0], 0) + 1
    if counts_map != observed:
        raise PopulateError("feature invocation counts differ")
    return parsed


def mutations(data, cases):
    rows = data.splitlines(keepends=True)
    header, body = rows[0], rows[1:]

    def replace(index, row):
        return b"".join([header] + body[:index] + [row] + body[index + 1:])

    rng_index = next(i for i, row in enumerate(body) if row.startswith(b"rng\t"))
    cell_index = next(i for i, row in enumerate(body) if row.startswith(b"cell\t"))
    feature_index = next(i for i, row in enumerate(body) if row.startswith(b"feature\t"))
    neighbor_index = next(i for i, row in enumerate(body) if row.startswith(b"neighbor\t"))
    rng = body[rng_index].decode().rstrip("\n").split("\t")
    rng[3] = rng[3].replace(":", "x", 1).replace("x", ":", 1)
    parts = rng[3].split(":")
    parts[2] = "1" if parts[2] != "1" else "2"
    rng[3] = ":".join(parts)
    cell = body[cell_index].decode().rstrip("\n").split("\t")
    last = cell[-1].split(",")
    last[4] = "1:0" if last[4] != "1:0" else "2:0"
    cell[-1] = ",".join(last)
    feature = body[feature_index].decode().rstrip("\n").split("\t")
    feature[8] = "0" if feature[8] == "1" else "1"
    neighbor = body[neighbor_index].decode().rstrip("\n").split("\t")
    neighbor[5] = "created" if neighbor[5] != "created" else "loaded"
    return {
        "rng_value": replace(rng_index, ("\t".join(rng) + "\n").encode()),
        "cell_after": replace(cell_index, ("\t".join(cell) + "\n").encode()),
        "feature_success": replace(feature_index, ("\t".join(feature) + "\n").encode()),
        "neighbor_origin": replace(neighbor_index, ("\t".join(neighbor) + "\n").encode()),
        "missing_row": b"".join([header] + body[:rng_index] + body[rng_index + 1:]),
        "extra_row": b"".join([header] + body[:rng_index] + [body[rng_index]] + body[rng_index:]),
        "reordered_rows": b"".join([header] + body[:rng_index] + [body[rng_index + 1], body[rng_index]] + body[rng_index + 2:]),
        "truncated": b"".join([header] + body[:-1]),
    }


def check_fixtures(root=ROOT):
    path = root / FIXTURES
    required = ("input.tsv", "native.tsv", "native-repeat.tsv", "native.audit",
                "native-repeat.audit", "summary.json", "provenance.md")
    for name in required:
        if not (path / name).is_file():
            raise PopulateError("fixture missing: " + name)
    data = (path / "input.tsv").read_bytes()
    cases = parse_input(data)
    if canonical_cases(cases) != input_rows():
        raise PopulateError("input corpus differs from canonical seed/chunk list")
    output = (path / "native.tsv").read_bytes()
    repeat = (path / "native-repeat.tsv").read_bytes()
    if output != repeat:
        raise PopulateError("two native captures differ")
    jar = jar_path(root)
    pinned = json.loads((path / "summary.json").read_text())
    if pinned.get("input_sha256") != sha256(data) or pinned.get("native_sha256") != sha256(output) \
            or pinned.get("repeat_sha256") != sha256(repeat) \
            or pinned.get("audit_sha256") != sha256((path / "native.audit").read_bytes()) \
            or pinned.get("repeat_audit_sha256") != sha256((path / "native-repeat.audit").read_bytes()) \
            or pinned.get("oracle_sha256") != sha256((root / ORACLE).read_bytes()):
        raise PopulateError("summary.json pin differs from fixtures")
    if pinned.get("class_sha256") != native_hashes(jar):
        raise PopulateError("summary.json class hashes differ from JAR")
    if pinned.get("group_sizes") != GROUP_SIZES or pinned.get("case_count") != len(cases):
        raise PopulateError("summary.json shape pin differs")
    first = parse_audit(normalize_audit((path / "native.audit").read_bytes()))
    second = parse_audit(normalize_audit((path / "native-repeat.audit").read_bytes()))
    if first != second:
        raise PopulateError("native audits differ")
    for audit in (first, second):
        validate_audit(audit, cases, output, jar, pinned)
    for label, changed in mutations(output, cases).items():
        try:
            parse_output(changed, cases)
        except PopulateError:
            continue
        if sha256(changed) != pinned["native_sha256"]:
            continue
        raise PopulateError("mutation was not rejected: " + label)
    return cases, output, first


def write_fixtures(root=ROOT, jar=None, timeout=240):
    jar = jar or jar_path(root)
    if sha256(jar.read_bytes()) != JAR_SHA:
        raise PopulateError("wrong client JAR SHA-256")
    base_data = base_input_bytes()
    base_cases = parse_base_input(base_data)
    base_first, base_second = live_capture(jar, base_data, True, timeout)
    for result in (base_first, base_second):
        require_clean(result, "native base oracle")
    if base_first.stdout != base_second.stdout \
            or normalize_audit(base_first.stderr) != normalize_audit(base_second.stderr):
        raise PopulateError("two independent base JVM captures are not byte-identical")
    validate_base_audit(parse_audit(base_first.stderr, base=True), base_cases, base_first.stdout, jar)
    data = base_first.stdout
    cases = parse_input(data)
    if canonical_cases(cases) != input_rows():
        raise PopulateError("base capture does not match canonical cases")
    first, second = live_capture(jar, data, False, timeout)
    for result in (first, second):
        require_clean(result, "native populate oracle")
    if first.stdout != second.stdout or normalize_audit(first.stderr) != normalize_audit(second.stderr):
        raise PopulateError("two independent JVM captures are not byte-identical")
    pinned = {"class_sha256": native_hashes(jar), "audit_constants": {}}
    parsed = validate_audit(parse_audit(first.stderr), cases, first.stdout, jar, pinned)
    audit = normalize_audit(first.stderr)
    summary = {
        "schema_version": 1, "suite": "populate", "case_count": len(cases),
        "jar_sha256": JAR_SHA, "input_sha256": sha256(data),
        "native_sha256": sha256(first.stdout), "repeat_sha256": sha256(second.stdout),
        "audit_sha256": sha256(audit),
        "repeat_audit_sha256": sha256(normalize_audit(second.stderr)),
        "oracle_sha256": sha256((root / ORACLE).read_bytes()),
        "class_sha256": native_hashes(jar),
        "group_sizes": GROUP_SIZES,
        "feature_classes": list(FEATURES),
        "audit_constants": {},
    }
    parsed_audit = parse_audit(audit)
    for key in ("bootstrap_bytes", "bootstrap_sha", "feature_counts", "chunk_preloaded"):
        summary["audit_constants"][key] = parsed_audit[key]
    path = root / FIXTURES
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(data)
    (path / "native.tsv").write_bytes(first.stdout)
    (path / "native-repeat.tsv").write_bytes(second.stdout)
    (path / "native.audit").write_bytes(audit)
    (path / "native-repeat.audit").write_bytes(normalize_audit(second.stderr))
    (path / "summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    return cases, first.stdout, parsed


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="recapture fixtures with fresh JVMs")
    parser.add_argument("--live", action="store_true", help="compare live native capture with committed fixtures")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=240)
    args = parser.parse_args(argv)
    try:
        if args.write:
            cases, output, _ = write_fixtures(timeout=args.timeout, jar=args.jar)
            check_fixtures()
            print(f"PASS: wrote/verified POPULATE-001 fixtures; cases={len(cases)}; "
                  f"native_sha256={sha256(output)}")
            return 0
        cases, output, _ = check_fixtures()
        if args.live:
            jar = args.jar or jar_path()
            base_first, base_second = live_capture(jar, base_input_bytes(), True, args.timeout)
            for result in (base_first, base_second):
                require_clean(result, "native base oracle")
            if base_first.stdout != (ROOT / FIXTURES / "input.tsv").read_bytes() \
                    or base_second.stdout != base_first.stdout:
                raise PopulateError("live base capture differs from fixture")
            first, second = live_capture(jar, (ROOT / FIXTURES / "input.tsv").read_bytes(), False, args.timeout)
            for result in (first, second):
                require_clean(result, "native populate oracle")
            if first.stdout != output or second.stdout != output:
                raise PopulateError("live native capture differs from fixture")
            if normalize_audit(first.stderr) != normalize_audit(second.stderr):
                raise PopulateError("live native audits differ")
        print(f"PASS: POPULATE-001 fixtures; cases={len(cases)}; native_sha256={sha256(output)}")
        return 0
    except (PopulateError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
