#!/usr/bin/env python3
"""DIMENSIONS-003-C01 native Nether corpus: strict TSV parsing, pinned fixtures, two-JVM capture.

The oracle emits at most MAX_CHUNK_ROWS chunk rows per JVM invocation, so the
canonical six-seed/five-chunk matrix is captured as batches (25 + 5) plus one
separate `wd` facts document. Every batch runs twice and the two JVM outputs must
be byte-identical; a missing JAR/oracle is an error, never a pass.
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
import tomllib
import zipfile
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parents[2]
ORACLE = Path("tools/oracle/src/DimensionsNetherOracle.java")
FIXTURE = Path("tests/fixtures/dimensions_nether")
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375
MAIN_CLASS = "DimensionsNetherOracle"

SEEDS = [0, 1, -1, -(1 << 63), (1 << 63) - 1, 12345]
CHUNKS = [(0, 0), (-1, 0), (0, -1), (-1, -1), (7, -3)]
MAX_CHUNK_ROWS = 25
BATCH_ROWS = (25, 5)
MAX_BYTES = 8 * 1024 * 1024
MAX_ROWS = 100000
CASE_ID = re.compile(r"[A-Za-z0-9_.:-]{1,96}")
DECIMAL = re.compile(r"0|-?[1-9][0-9]*")
HEX = re.compile(r"[0-9a-f]+")
SHA = re.compile(r"[0-9a-f]{64}")

CLASS_NAMES = ("xa", "wd", "hd", "kd", "qn", "fd", "lm", "uu", "cl", "fv", "pk", "uf", "wt", "in")
CLASS_SHA256 = {
    "xa": "8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa",
    "wd": "b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651",
    "hd": "e9afaa1a42a6717bb4d401bb8c9ed1f4b620e8d784f65548ed412f4cc8981d90",
    "kd": "0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f",
    "qn": "aeb19db6852f0c77ce3593242ca056296350bc0949aeee8450de389a295202fc",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "lm": "ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "cl": "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343",
    "fv": "5e46a619ad7f9d97c12872f30b2276cc7318b3b1ef5ef96104e5de504b3495e7",
    "pk": "580b07ad1f131dc1c09f471ae69fa974f0d47861372ab21e24ec8d63de9f8af3",
    "uf": "d7080a62cd84667b9e28144358610e1b52b7b711d8882bd2f0ec2cf56b741120",
    "wt": "0147951c7b3b7036b4a79066dd932651a90351c698c9d0a121180fdaab6ab8e9",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
}

# Main-data columns in the pinned order.
CHUNK_COLUMNS = ("kind", "case", "seed", "cx", "cz", "block_ids", "metadata", "height",
                 "density", "p", "q", "r", "histogram")
WD_COLUMNS = ("kind", "case", "dimension", "provider", "chunk_provider", "manager", "biome",
              "has_sky", "sun", "fog_a", "fog_b", "fog_c", "fog_colors", "c")
FIELD_HEX = {"block_ids": 65536, "metadata": 32768, "height": 512,
             "density": 425 * 16, "p": 256 * 16, "q": 256 * 16, "r": 256 * 16}
ARRAY_ORDER = ("block_ids", "metadata", "height_getchunk", "height", "density", "p", "q", "r")
ZERO_HEIGHT_SHA = hashlib.sha256(bytes(256)).hexdigest()

WD_EXPECTED = {
    "kind": "wd",
    "case": "wd-facts",
    "dimension": "-1",
    "provider": "wd",
    "chunk_provider": "qn",
    "manager": "hd",
    "biome": "Hell",
    "has_sky": "false",
    "sun": "3f000000",
    "fog_a": "3fc99999a0000000",
    "fog_b": "3f9eb851e0000000",
    "fog_c": "3f9eb851e0000000",
    "fog_colors": ("3dcccccd,3ded2308,3e088888,3e1c9c9c,3e333333,3e4cccce,3e6a0ea0,3e85e85f,"
                   "3e99999a,3eb0df6c,3ecccccd,3eeeeeef,3f0cccce,3f283a84,3f4ccccc,3f800000"),
    "c": "true",
}
WD_ROW = "\t".join(["wd"] + [WD_EXPECTED[name] for name in WD_COLUMNS[1:]])

JAVAP_SIGNATURES = (
    "xa.a(I)Lxa;", "xa.a(Lfd;)V", "xa.e()V", "xa.b()Lcl;", "xa.c()Z",
    "wd.<init>()V", "wd.a()V", "wd.e()V", "wd.b()Lcl;", "wd.b(FF)Lbt;", "wd.a(JF)F", "wd.f()Z",
    "hd.<init>(Lkd;DD)V", "hd.e:Lkd;", "kd.l:Lkd;", "kd.n:Ljava/lang/String;",
    "qn.<init>(Lfd;J)V", "qn.b(II)Llm;", "qn.c(II)Llm;", "qn.a(II[B)V", "qn.b(II[B)V",
    "qn.h:Ljava/util/Random;", "qn.o:[D", "qn.p:[D", "qn.q:[D", "qn.r:[D", "qn.s:Lfv;",
    "fd.s()J", "fd.x:Lei;", "fd.v:Lcl;", "fd.w:Lwt;",
    "lm.<init>(Lfd;[BII)V", "lm.b()V", "lm.b:[B", "lm.e:Lwi;", "lm.h:[B", "wi.a:[B",
    "fv.a(Lcl;Lfd;II[B)V", "pk.<init>()V",
    "uf.<init>(Ljava/util/Random;I)V", "uf.a([DDDDIIIDDD)[D",
    "bt.b(DDD)Lbt;", "bt.a:D", "bt.b:D", "bt.c:D", "in.a(F)F", "in.b(F)F",
    "wt.c()Lei;", "wt.b()V", "wt.a(Lxa)Lbf;", "wt.a(Lei,Ljava/util/List;)V", "wt.a(Lei)V",
    "wt.a(Ljava/lang/String;)Ljava/io/File;",
)

AUDIT_HEADER = "DIMENSIONS_NETHER_NATIVE_AUDIT\t1"
DOCUMENT_HEADERS = {"chunks": "#DIMENSIONS_NETHER_CHUNKS\t1",
                    "wd": "#DIMENSIONS_NETHER_WD\t1"}
REQUIRED_DESCRIPTORS = ("qn.<init>(Lfd;J)V", "qn.b(II)Llm;", "qn.a(II[B)V", "qn.b(II[B)V",
                        "fv.a(Lcl;Lfd;II[B)V", "hd.<init>(Lkd;DD)V", "wd.b()Lcl;",
                        "wd.a(JF)F", "wd.b(FF)Lbt;", "lm.<init>(Lfd;[BII)V", "uf.<init>(Ljava/util/Random;I)V")


class NetherError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def decimal(text, lo, hi):
    if not DECIMAL.fullmatch(text):
        raise NetherError("noncanonical decimal: " + text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise NetherError("decimal outside domain: " + text[:40])
    return value


def case_id(seed_index, chunk_index):
    return f"s{seed_index:02d}c{chunk_index:02d}"


def input_rows():
    return [(case_id(si, ci), seed, cx, cz)
            for si, seed in enumerate(SEEDS) for ci, (cx, cz) in enumerate(CHUNKS)]


def input_bytes():
    return "".join(f"{cid}\t{seed}\t{cx}\t{cz}\n" for cid, seed, cx, cz in input_rows()).encode("ascii")


def lines(data, label, limit=MAX_BYTES):
    if not data or len(data) > limit:
        raise NetherError(label + " must be nonempty and <=8MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise NetherError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise NetherError(label + " requires final LF")
    rows = text[:-1].split("\n")
    if len(rows) > MAX_ROWS:
        raise NetherError(label + " exceeds row limit")
    return rows


def parse_input(data, max_rows=MAX_CHUNK_ROWS):
    cases = []
    seen = set()
    for number, row in enumerate(lines(data, "input"), 1):
        parts = row.split("\t")
        if len(parts) != 4 or not CASE_ID.fullmatch(parts[0]) or parts[0] in seen:
            raise NetherError(f"input row {number}: invalid ID/arity or duplicate")
        if len(cases) >= max_rows:
            raise NetherError(f"input row {number}: chunk row limit {max_rows} exceeded")
        seen.add(parts[0])
        cases.append((parts[0], decimal(parts[1], -(1 << 63), (1 << 63) - 1),
                      decimal(parts[2], -(1 << 31), (1 << 31) - 1),
                      decimal(parts[3], -(1 << 31), (1 << 31) - 1)))
    if not cases:
        raise NetherError("input contains no cases")
    return cases


def hex_bytes(text, width, label):
    if not HEX.fullmatch(text) or len(text) != width:
        raise NetherError(f"{label}: invalid hex width")
    return bytes.fromhex(text)


def finite_f64_words(text, label):
    if not HEX.fullmatch(text) or len(text) % 16:
        raise NetherError(f"{label}: invalid f64 hex")
    for offset in range(0, len(text), 16):
        bits = int(text[offset:offset + 16], 16)
        if (bits >> 52) & 0x7FF == 0x7FF:
            raise NetherError(f"{label}: non-finite f64 at word {offset // 16}")


def parse_histogram(text, block_ids):
    if not text:
        raise NetherError("histogram is empty")
    counts = {}
    previous = -1
    for item in text.split(","):
        pair = item.split(":")
        if len(pair) != 2 or not pair[0].isdigit() or not pair[1].isdigit():
            raise NetherError("histogram entry is not id:count")
        block, count = int(pair[0]), int(pair[1])
        if block <= previous or block > 255 or count <= 0:
            raise NetherError("histogram ids must be strictly ascending in 0..255 with positive counts")
        previous = block
        counts[block] = count
    actual = {}
    for value in block_ids:
        actual[value] = actual.get(value, 0) + 1
    if counts != actual or sum(counts.values()) != 32768:
        raise NetherError("histogram does not match block ids")
    return counts


def parse_chunk_row(row, expected):
    parts = row.split("\t")
    if len(parts) != len(CHUNK_COLUMNS):
        raise NetherError("chunk row has wrong column count")
    fields = dict(zip(CHUNK_COLUMNS, parts))
    if fields["kind"] != "chunk":
        raise NetherError("expected chunk row")
    cid, seed, cx, cz = expected
    if fields["case"] != cid:
        raise NetherError("chunk row case mismatch")
    if (decimal(fields["seed"], -(1 << 63), (1 << 63) - 1) != seed
            or decimal(fields["cx"], -(1 << 31), (1 << 31) - 1) != cx
            or decimal(fields["cz"], -(1 << 31), (1 << 31) - 1) != cz):
        raise NetherError("chunk row seed/coordinate mismatch: " + cid)
    block_ids = hex_bytes(fields["block_ids"], FIELD_HEX["block_ids"], "block_ids")
    metadata = hex_bytes(fields["metadata"], FIELD_HEX["metadata"], "metadata")
    height = hex_bytes(fields["height"], FIELD_HEX["height"], "height")
    if any(metadata):
        raise NetherError("metadata must be all zero: " + cid)
    if any(value > 127 for value in height):
        raise NetherError("height outside 0..127: " + cid)
    finite_f64_words(fields["density"], "density")
    finite_f64_words(fields["p"], "p")
    finite_f64_words(fields["q"], "q")
    finite_f64_words(fields["r"], "r")
    parse_histogram(fields["histogram"], block_ids)
    return fields, block_ids, metadata, height


def parse_wd_row(row):
    parts = row.split("\t")
    if len(parts) != len(WD_COLUMNS):
        raise NetherError("wd row has wrong column count")
    fields = dict(zip(WD_COLUMNS, parts))
    for name in WD_COLUMNS:
        if fields[name] != WD_EXPECTED[name]:
            raise NetherError("wd field differs from pinned native value: " + name)
    colors = fields["fog_colors"].split(",")
    if len(colors) != 16 or any(not re.fullmatch(r"[0-9a-f]{8}", value) for value in colors):
        raise NetherError("wd fog colors must be 16 f32 hex words")
    return fields


def parse_native(data, cases=None):
    """Split the capture into its three self-describing documents and validate every row."""
    rows = lines(data, "native")
    documents = []
    current = None
    for number, row in enumerate(rows, 1):
        if row.startswith("#"):
            match = re.fullmatch(r"#DIMENSIONS_NETHER_(CHUNKS|WD)\t1\tjar=([0-9a-f]{64})(?:\trows=([0-9]+))?",
                                 row)
            if not match:
                raise NetherError(f"native row {number}: malformed document header")
            kind = match.group(1).lower()
            if match.group(2) != JAR_SHA:
                raise NetherError(f"native row {number}: document header has a different JAR SHA")
            if current is not None:
                documents.append(current)
            current = {"kind": kind, "rows": None if match.group(3) is None else int(match.group(3)),
                       "lines": [], "header": row}
            if kind == "wd" and match.group(3) is not None:
                raise NetherError("wd document must not declare chunk rows")
            if kind == "chunks" and (current["rows"] is None or not 1 <= current["rows"] <= MAX_CHUNK_ROWS):
                raise NetherError("chunk document rows outside 1..25")
        else:
            if current is None:
                raise NetherError(f"native row {number}: data before any document header")
            current["lines"].append(row)
    if current is not None:
        documents.append(current)
    if not documents:
        raise NetherError("native capture contains no documents")

    expected = {cid: (cid, seed, cx, cz) for cid, seed, cx, cz in (cases or input_rows())}
    chunks = {}
    order = []
    wd = None
    for index, document in enumerate(documents):
        if document["kind"] == "chunks":
            if document["rows"] != len(document["lines"]) or not document["lines"]:
                raise NetherError("chunk document row count differs from its header")
            for row in document["lines"]:
                cid = row.split("\t", 2)[1] if len(row.split("\t")) > 1 else ""
                if cid not in expected:
                    raise NetherError("unknown chunk case: " + cid[:40])
                if cid in chunks:
                    raise NetherError("duplicate chunk case: " + cid)
                chunks[cid] = parse_chunk_row(row, expected[cid])[0]
                order.append(cid)
        else:
            if len(document["lines"]) != 1:
                raise NetherError("wd document must contain exactly one row")
            if wd is not None:
                raise NetherError("duplicate wd document")
            wd = parse_wd_row(document["lines"][0])
        document["raw"] = (document["header"] + "\n" + "\n".join(document["lines"]) + "\n").encode("ascii")
    if order != [cid for cid, _, _, _ in (cases or input_rows())]:
        raise NetherError("chunk rows are missing, extra or reordered")
    if wd is None:
        raise NetherError("wd facts document is missing")
    return {"documents": documents, "chunks": chunks, "chunk_order": order, "wd": wd}


def normalize_audit(raw):
    return re.sub(rb"code_source=[^\t\n]+", b"code_source=<configured-original-jar>", raw)


def parse_audit(raw):
    text = raw.decode("ascii")
    if not text.endswith("\n"):
        raise NetherError("audit requires final LF")
    arrays = {}
    audits = []
    for row in text[:-1].split("\n"):
        if row.startswith("NETHER_ARRAY_SHA\t"):
            parts = row.split("\t")
            if len(parts) != 4 or not CASE_ID.fullmatch(parts[1]) or parts[2] not in ARRAY_ORDER \
                    or not SHA.fullmatch(parts[3]):
                raise NetherError("malformed array SHA row")
            key = (parts[1], parts[2])
            if key in arrays:
                raise NetherError("duplicate array SHA row")
            arrays[key] = parts[3]
        elif row.startswith(AUDIT_HEADER + "\t"):
            audit = {}
            for item in row.split("\t")[2:]:
                if "=" not in item:
                    raise NetherError("malformed audit field")
                key, value = item.split("=", 1)
                if key in audit or not key:
                    raise NetherError("duplicate/empty audit field: " + key[:40])
                audit[key] = value
            audits.append(audit)
        else:
            raise NetherError("unknown audit row: " + row[:60])
    if not audits:
        raise NetherError("native audit line is missing")
    return {"arrays": arrays, "audits": audits}


REQUIRED_AUDIT = ("document", "rows", "jar", "jar_size", "code_source", "classes",
                  "method_descriptors", "world_constructors", "synthetic_fd_allocations",
                  "fd_constructor_calls", "save_access", "save_api_calls", "stub_chunk_reads",
                  "qn_constructors", "getchunk_calls", "terrain_calls", "column_calls",
                  "cave_calls", "heightmap_calls", "replay_equal", "metadata_nonzero_total",
                  "height_getchunk_nonzero_total", "nether_providers", "provider_a_calls",
                  "provider_e_calls", "chunk_provider_calls", "fog_calls", "sun_calls",
                  "f_calls", "c_calls", "output_sha256", "bootstrap_bytes", "bootstrap_sha",
                  "bootstrap_base64")


def validate_audit(record, documents, manifest, jar=None):
    audits = record["audits"]
    layout = manifest["documents"]
    if [(audit.get("document"), audit.get("rows")) for audit in audits] != \
            [(item["kind"], str(item["rows"])) for item in layout]:
        raise NetherError("audit documents are missing, extra or reordered")
    for audit, document in zip(audits, documents):
        for key in REQUIRED_AUDIT:
            if key not in audit:
                raise NetherError("native audit field missing: " + key)
        if audit["jar"] != JAR_SHA or audit["classes"] != classes_text(manifest["classes"]):
            raise NetherError("native audit JAR/class pins differ")
        if jar is not None and audit["classes"] != classes_text(class_hashes(jar)):
            raise NetherError("native audit class hashes differ from pinned JAR")
        if audit["jar_size"] != str(JAR_SIZE):
            raise NetherError("native audit JAR size differs")
        if audit["code_source"] != "<configured-original-jar>":
            source = urlparse(audit["code_source"])
            if jar is None or source.scheme != "file" or source.netloc or \
                    Path(unquote(source.path)).resolve() != jar.resolve():
                raise NetherError("native audit code source differs from configured JAR")
        for fragment in REQUIRED_DESCRIPTORS:
            if fragment not in audit["method_descriptors"]:
                raise NetherError("native descriptor evidence missing: " + fragment)
        rows = int(audit["rows"])
        if audit["world_constructors"] != "0" or audit["fd_constructor_calls"] != "0" \
                or audit["save_access"] != "false" or audit["save_api_calls"] != "0" \
                or audit["stub_chunk_reads"] != "0":
            raise NetherError("forbidden world constructor, stub or save access in audit")
        if audit["synthetic_fd_allocations"] != str(rows if document["kind"] == "chunks" else 1):
            raise NetherError("synthetic world allocation count differs")
        if audit["output_sha256"] != sha256(document["raw"]):
            raise NetherError("audit output hash differs from the retained document")
        bootstrap = base64.b64decode(audit["bootstrap_base64"], validate=True)
        if len(bootstrap) != int(audit["bootstrap_bytes"]) or sha256(bootstrap) != audit["bootstrap_sha"]:
            raise NetherError("bootstrap capture differs")
        if document["kind"] == "chunks":
            counts = {"qn_constructors": rows, "getchunk_calls": rows, "terrain_calls": rows,
                      "column_calls": rows, "cave_calls": rows, "heightmap_calls": rows,
                      "replay_equal": rows, "metadata_nonzero_total": 0,
                      "height_getchunk_nonzero_total": 0, "nether_providers": 0,
                      "provider_a_calls": 0, "provider_e_calls": 0, "chunk_provider_calls": 0,
                      "fog_calls": 0, "sun_calls": 0, "f_calls": 0, "c_calls": 0}
        else:
            counts = {"qn_constructors": 1, "getchunk_calls": 0, "terrain_calls": 0,
                      "column_calls": 0, "cave_calls": 0, "heightmap_calls": 0,
                      "replay_equal": 0, "metadata_nonzero_total": 0,
                      "height_getchunk_nonzero_total": 0, "nether_providers": 1,
                      "provider_a_calls": 1, "provider_e_calls": 1,
                      "chunk_provider_calls": 1, "fog_calls": 1, "sun_calls": 1,
                      "f_calls": 1, "c_calls": 1}
        for key, expected in counts.items():
            if audit.get(key) != str(expected):
                raise NetherError(f"native invocation count differs: {key} in {document['kind']}")
    if set(record["arrays"]) != {(cid, name) for cid, _, _, _ in input_rows() for name in ARRAY_ORDER}:
        raise NetherError("array SHA rows are missing or extra")


def verify_arrays(record, chunks):
    for cid, fields in chunks.items():
        for name in ("block_ids", "metadata", "height", "density", "p", "q", "r"):
            raw = bytes.fromhex(fields[name])
            if record["arrays"][(cid, name)] != sha256(raw):
                raise NetherError("array SHA mismatch: " + cid + "/" + name)
        if record["arrays"][(cid, "height_getchunk")] != ZERO_HEIGHT_SHA:
            raise NetherError("lm.h right after getChunk was not zero: " + cid)


def classes_text(hashes):
    return "".join(f"{name}:{hashes[name]}," for name in CLASS_NAMES)


def class_hashes(jar):
    with zipfile.ZipFile(jar) as archive:
        names = set(archive.namelist())
        hashes = {}
        for name in CLASS_NAMES:
            entry = name + ".class"
            if entry not in names:
                raise NetherError("pinned JAR lacks class: " + name)
            hashes[name] = sha256(archive.read(entry))
    if hashes != CLASS_SHA256:
        raise NetherError("JAR class hashes differ from the pinned Beta 1.7.3 values")
    return hashes


def jar_path(root=ROOT):
    local = root / "config/local.toml"
    if local.is_file():
        configured = tomllib.loads(local.read_text()).get("paths", {}).get("client_jar")
        if configured:
            candidate = (root / configured).resolve()
            if candidate.is_file() and sha256(candidate.read_bytes()) == JAR_SHA:
                return candidate
            raise NetherError("configured client JAR is missing or hash differs")
    if DEFAULT_JAR.is_file() and sha256(DEFAULT_JAR.read_bytes()) == JAR_SHA:
        return DEFAULT_JAR.resolve()
    raise NetherError("pinned client JAR is unavailable")


def pinned_jar(path):
    path = Path(path)
    if not path.is_file() or path.stat().st_size != JAR_SIZE or sha256(path.read_bytes()) != JAR_SHA:
        raise NetherError("wrong or missing pinned client JAR")
    return path.resolve()


def compile_oracle(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise NetherError("javac unavailable")
    classes.mkdir(parents=True, exist_ok=True)
    command = [javac, "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
               "-cp", str(jar), "-d", str(classes), str(ROOT / ORACLE)]
    result = subprocess.run(command, capture_output=True, check=False, timeout=180)
    if result.returncode:
        raise NetherError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def run_oracle(jar, classes, data, mode=None, timeout=120):
    java = shutil.which("java")
    if java is None:
        raise NetherError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx512m", "-cp",
               str(classes) + os.pathsep + str(jar), MAIN_CLASS, str(jar)]
    if mode:
        command.append(mode)
    return subprocess.run(command, input=data, capture_output=True, check=False, timeout=timeout)


def batches(cases=None):
    cases = cases or input_rows()
    result = []
    offset = 0
    for size in BATCH_ROWS:
        result.append(cases[offset:offset + size])
        offset += size
    if offset != len(cases):
        raise NetherError("canonical case count does not match the pinned batch layout")
    return result


def batch_bytes(batch):
    return "".join(f"{cid}\t{seed}\t{cx}\t{cz}\n" for cid, seed, cx, cz in batch).encode("ascii")


def live_capture(jar, timeout=120, cases=None):
    """Compile once, run every document twice; both JVM runs must agree byte for byte."""
    jar = pinned_jar(jar)
    group = batches(cases)
    with tempfile.TemporaryDirectory(prefix="nether-native-") as directory:
        classes = Path(directory) / "classes"
        compile_oracle(jar, classes)
        captures = []
        for batch in group:
            runs = []
            for _ in range(2):
                result = run_oracle(jar, classes, batch_bytes(batch), timeout=timeout)
                if result.returncode != 0:
                    raise NetherError("native oracle failed: "
                                      + result.stderr.decode("utf-8", "replace")[:2000])
                runs.append(result)
            if runs[0].stdout != runs[1].stdout or \
                    normalize_audit(runs[0].stderr) != normalize_audit(runs[1].stderr):
                raise NetherError("two JVM runs are not byte-identical")
            captures.append((runs[0].stdout, normalize_audit(runs[0].stderr)))
        runs = []
        for _ in range(2):
            result = run_oracle(jar, classes, b"", mode="wd", timeout=timeout)
            if result.returncode != 0:
                raise NetherError("native wd oracle failed: "
                                  + result.stderr.decode("utf-8", "replace")[:2000])
            runs.append(result)
        if runs[0].stdout != runs[1].stdout or normalize_audit(runs[0].stderr) != normalize_audit(runs[1].stderr):
            raise NetherError("two JVM wd runs are not byte-identical")
        captures.append((runs[0].stdout, normalize_audit(runs[0].stderr)))
    return captures


def joined(captures, index):
    return b"".join(item[index] for item in captures)


def check_fixtures(root=ROOT):
    path = root / FIXTURE
    required = ("input.tsv", "native.tsv", "native-repeat.tsv", "native.audit",
                "native-repeat.audit", "summary.json", "provenance.md", "provenance.json")
    for name in required:
        if not (path / name).is_file():
            raise NetherError("fixture missing: " + name)
    data = (path / "input.tsv").read_bytes()
    if data != input_bytes():
        raise NetherError("input corpus differs from the canonical seed/chunk matrix")
    cases = parse_input(data, max_rows=MAX_ROWS)
    native = (path / "native.tsv").read_bytes()
    repeat = (path / "native-repeat.tsv").read_bytes()
    if native != repeat:
        raise NetherError("two native captures differ")
    document = parse_native(native, cases)
    parse_native(repeat, cases)
    audit = normalize_audit((path / "native.audit").read_bytes())
    audit_repeat = normalize_audit((path / "native-repeat.audit").read_bytes())
    if audit != audit_repeat:
        raise NetherError("two native audits differ")
    manifest = json.loads((path / "summary.json").read_text(encoding="utf-8"))
    if manifest.get("schema_version") != 1 or manifest.get("suite") != "dimensions-nether" \
            or manifest.get("jar_sha256") != JAR_SHA or manifest.get("jar_size") != JAR_SIZE:
        raise NetherError("summary.json schema/JAR pin differs")
    if manifest.get("classes") != CLASS_SHA256:
        raise NetherError("summary.json class pins differ from the corpus constants")
    if [item["rows"] for item in manifest.get("documents", [])] != list(BATCH_ROWS) + [0] or \
            [item["kind"] for item in manifest.get("documents", [])] != ["chunks", "chunks", "wd"]:
        raise NetherError("summary.json document layout differs from the pinned batches")
    pins = {"input.tsv": sha256(data), "native.tsv": sha256(native),
            "native-repeat.tsv": sha256(repeat), "native.audit": sha256(audit),
            "native-repeat.audit": sha256(audit_repeat),
            "oracle_source_sha256": sha256((root / ORACLE).read_bytes())}
    for name, value in pins.items():
        if manifest.get(name) != value:
            raise NetherError("summary.json pin differs from fixture: " + name)
    record = parse_audit(audit)
    parse_audit(audit_repeat)
    jar = None
    try:
        jar = jar_path(root)
    except NetherError:
        pass  # offline check still validates the committed class pins against the summary
    validate_audit(record, document["documents"], manifest, jar)
    verify_arrays(record, document["chunks"])
    if document["wd"] != WD_EXPECTED:
        raise NetherError("wd facts row differs from pinned native values")
    if manifest.get("wd_row") != WD_ROW:
        raise NetherError("summary.json wd row differs")
    provenance = (path / "provenance.md").read_text(encoding="utf-8")
    for fragment in (JAR_SHA, "DimensionsNetherOracle", str(len(SEEDS)) + " seeds",
                     "height_getchunk", "lm.b()", "25 + 5"):
        if fragment not in provenance:
            raise NetherError("provenance.md lacks: " + fragment)
    validate_provenance(json.loads((path / "provenance.json").read_text(encoding="utf-8")),
                        manifest, root)
    return cases, native, record


def validate_provenance(provenance, manifest, root=ROOT):
    if provenance.get("schema_version") != 1 or provenance.get("suite") != "DIMENSIONS-003-C01":
        raise NetherError("provenance.json schema/suite differs")
    if provenance.get("jar_sha256") != JAR_SHA or provenance.get("jar_size") != JAR_SIZE:
        raise NetherError("provenance.json JAR pin differs")
    if provenance.get("oracle_source_sha256") != manifest["oracle_source_sha256"]:
        raise NetherError("provenance.json oracle source hash differs")
    classes = provenance.get("classes", {})
    if set(classes) != set(CLASS_NAMES) or any(
            classes[name].get("entry") != name + ".class"
            or classes[name].get("sha256") != manifest["classes"][name] for name in CLASS_NAMES):
        raise NetherError("provenance.json class hashes differ from summary.json")
    if provenance.get("matrix") != {"seeds": SEEDS, "chunks": [list(chunk) for chunk in CHUNKS],
                                    "batches": list(BATCH_ROWS), "chunk_rows": len(SEEDS) * len(CHUNKS)}:
        raise NetherError("provenance.json matrix differs from the canonical list")
    if provenance.get("limits") != {"max_chunk_rows_per_document": MAX_CHUNK_ROWS,
                                    "max_bytes": MAX_BYTES}:
        raise NetherError("provenance.json limits differ")
    signatures = provenance.get("javap_signatures")
    if not isinstance(signatures, list) or any(not isinstance(item, str) for item in signatures):
        raise NetherError("provenance.json javap signatures are malformed")
    for fragment in REQUIRED_DESCRIPTORS:
        if not any(fragment in item for item in signatures):
            raise NetherError("provenance.json lacks javap signature: " + fragment)
    fixtures = provenance.get("fixtures", {})
    for name in ("input.tsv", "native.tsv", "native-repeat.tsv", "native.audit", "native-repeat.audit"):
        if fixtures.get(name) != manifest.get(name):
            raise NetherError("provenance.json fixture pin differs: " + name)
    if provenance.get("wd_row") != WD_ROW:
        raise NetherError("provenance.json wd row differs")
    sources = provenance.get("class_pin_sources", {})
    if set(sources) != set(CLASS_NAMES) or any(value not in ("reused", "computed")
                                               for value in sources.values()):
        raise NetherError("provenance.json class pin sources are malformed")
    dimensions = root / "tests/fixtures/dimensions/provenance.json"
    if dimensions.is_file():
        shared = json.loads(dimensions.read_text(encoding="utf-8"))["classes"]
        for name in CLASS_NAMES:
            if name in shared:
                if sources[name] != "reused" or shared[name]["sha256"] != CLASS_SHA256[name]:
                    raise NetherError("reused class pin differs from DIMENSIONS-001 provenance: " + name)
            elif sources[name] != "computed":
                raise NetherError("new class pin must be marked computed: " + name)


def mutations(native):
    rows = native.splitlines(keepends=True)
    header_index = [i for i, row in enumerate(rows) if row.startswith(b"#")][0]
    chunk_index = header_index + 1
    header = rows[header_index]
    chunk = rows[chunk_index].split(b"\t")
    changed = list(chunk)
    changed[5] = (b"0" if changed[5][0:1] != b"0" else b"1") + changed[5][1:]
    fields = {
        "block_ids": 5, "metadata": 6, "height": 7, "density": 8, "p": 9, "q": 10, "r": 11,
        "histogram": 12, "seed": 2, "cx": 3, "cz": 4, "case": 1,
    }
    result = {}
    for name, column in fields.items():
        mutated = list(chunk)
        value = mutated[column]
        if name == "histogram":
            first, _, rest = value.partition(b",")
            block, count = first.split(b":")
            mutated[column] = block + b":" + str(int(count) + 1).encode() + \
                ((b"," + rest) if rest else b"")
        elif name in ("seed", "cx", "cz"):
            mutated[column] = str(int(value) + 1).encode()
        else:
            mutated[column] = (b"0" if value[0:1] != b"0" else b"1") + value[1:]
        result[name] = b"".join(rows[:chunk_index] + [b"\t".join(mutated) + b"\n"] + rows[chunk_index + 1:])
    result["missing"] = b"".join(rows[:chunk_index] + rows[chunk_index + 1:])
    result["extra"] = b"".join(rows[:chunk_index + 1] + [rows[chunk_index]] + rows[chunk_index + 1:])
    result["reordered"] = b"".join(rows[:chunk_index] + [rows[chunk_index + 1], rows[chunk_index]]
                                  + rows[chunk_index + 2:])
    result["header_jar"] = b"".join(rows[:header_index]
                                   + [header.replace(JAR_SHA.encode(), b"0" * 64)]
                                   + rows[header_index + 1:])
    result["header_rows"] = b"".join(rows[:header_index]
                                    + [header.replace(b"rows=25", b"rows=24")]
                                    + rows[header_index + 1:])
    return result


def write_fixtures(root=ROOT, jar=None, timeout=120):
    jar = pinned_jar(jar or jar_path(root))
    captures = live_capture(jar, timeout)
    native = joined(captures, 0)
    audit = joined(captures, 1)
    cases = parse_input(input_bytes(), max_rows=MAX_ROWS)
    document = parse_native(native, cases)
    record = parse_audit(audit)
    manifest = {
        "schema_version": 1, "suite": "dimensions-nether",
        "jar_sha256": JAR_SHA, "jar_size": JAR_SIZE,
        "classes": class_hashes(jar),
        "documents": [{"kind": item["kind"], "rows": item["rows"] if item["rows"] is not None else 0,
                       "cases": [row.split("\t")[1] for row in item["lines"]]}
                      for item in document["documents"]],
        "case_count": len(cases), "jvm_runs": 2, "outputs_identical": True,
        "chunk_columns": list(CHUNK_COLUMNS), "wd_columns": list(WD_COLUMNS),
        "array_order": list(ARRAY_ORDER), "field_hex_lengths": FIELD_HEX,
        "wd_row": WD_ROW,
    }
    validate_audit(record, document["documents"], manifest, jar)
    verify_arrays(record, document["chunks"])
    path = root / FIXTURE
    path.mkdir(parents=True, exist_ok=True)
    (path / "input.tsv").write_bytes(input_bytes())
    (path / "native.tsv").write_bytes(native)
    (path / "native-repeat.tsv").write_bytes(joined(captures, 0))
    (path / "native.audit").write_bytes(audit)
    (path / "native-repeat.audit").write_bytes(joined(captures, 1))
    manifest.update({
        "input.tsv": sha256(input_bytes()),
        "native.tsv": sha256(native),
        "native-repeat.tsv": sha256(joined(captures, 0)),
        "native.audit": sha256(audit),
        "native-repeat.audit": sha256(joined(captures, 1)),
        "oracle_source_sha256": sha256((root / ORACLE).read_bytes()),
        "capture_sha256_preimage": "per chunk: block_ids||metadata||height||density||p||q||r bytes, "
                                   "big-endian raw IEEE-754 f64 bits",
    })
    (path / "summary.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    (path / "provenance.md").write_text(provenance_text(manifest), encoding="utf-8")
    (path / "provenance.json").write_text(
        json.dumps(provenance_json(manifest, root), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return check_fixtures(root)


def provenance_json(manifest, root=ROOT):
    dimensions = root / "tests/fixtures/dimensions/provenance.json"
    shared = json.loads(dimensions.read_text(encoding="utf-8"))["classes"] if dimensions.is_file() else {}
    return {
        "schema_version": 1,
        "suite": "DIMENSIONS-003-C01",
        "oracle": str(ORACLE),
        "oracle_source_sha256": manifest["oracle_source_sha256"],
        "jar_sha256": JAR_SHA,
        "jar_size": JAR_SIZE,
        "classes": {name: {"entry": name + ".class", "sha256": CLASS_SHA256[name]}
                    for name in CLASS_NAMES},
        "class_pin_sources": {name: ("reused" if name in shared else "computed")
                              for name in CLASS_NAMES},
        "javap_signatures": list(JAVAP_SIGNATURES),
        "fixtures": {name: manifest[name] for name in
                     ("input.tsv", "native.tsv", "native-repeat.tsv", "native.audit", "native-repeat.audit")},
        "documents": manifest["documents"],
        "matrix": {"seeds": SEEDS, "chunks": [list(chunk) for chunk in CHUNKS],
                   "batches": list(BATCH_ROWS), "chunk_rows": len(SEEDS) * len(CHUNKS)},
        "wd_row": WD_ROW,
        "limits": {"max_chunk_rows_per_document": MAX_CHUNK_ROWS, "max_bytes": MAX_BYTES},
        "scope_notes": [
            "Only the pinned client JAR; no server JAR, world file or save is read or written.",
            "qn runs on a synthetic Unsafe-allocated fd subclass: no fd constructor, no save handler.",
            "lm.h is zero right after qn.b(II); the captured height is the native lm.b() heightmap pass.",
            "No noise formula is rewritten in Java; density and p/q/r are read from native fields.",
            "The wd facts row pins provider, biome manager and fog/sun values from real native calls.",
        ],
    }


def provenance_text(manifest):
    return f"""# DIMENSIONS-003-C01 native Nether corpus provenance

- Reference: pinned Beta 1.7.3 client `client-b1.7.3.jar`, SHA-256 `{JAR_SHA}`,
  size {JAR_SIZE} bytes. No server JAR, world or save is read or written.
- Oracle: `tools/oracle/src/DimensionsNetherOracle.java` (Java 8 source level),
  running the real `wd` (WorldProviderHell), `hd`/`kd` biome manager and `qn`
  (HellRandomLevelSource) on a synthetic `fd` subclass allocated with Unsafe:
  no fd constructor runs, the `wt` save stub is never touched.
- Matrix: {len(SEEDS)} seeds `{", ".join(str(seed) for seed in SEEDS)}` x
  {len(CHUNKS)} chunks `{", ".join(f"({cx},{cz})" for cx, cz in CHUNKS)}` =
  {manifest["case_count"]} chunk rows. The oracle accepts at most 25 chunk rows
  per JVM invocation, so the capture is batched as 25 + 5 plus one `wd` facts
  document. Every document runs twice; the two JVM outputs must be byte-identical.
- Per chunk: `lm.b` block ids, `lm.e.a` metadata (nibbles; must be zero),
  `lm.h` height, id histogram and raw f64 bits of `qn.o` (425), `qn.p/q/r` (256).
- Height: `qn.b(II)` itself leaves `lm.h` zero (bytecode fact, pinned as
  `height_getchunk` SHA); the oracle then calls the native `lm.b()` heightmap pass
  and captures the resulting `lm.h` as `height`. No formula is rewritten.
- The `wd` document pins dimension `g`, `wd.b()` -> `qn`, biome manager `hd`,
  `kd.l` name, `f()`, `a(JF)` f32 bits, `b(FF)` fog f64 bits, `e()` colors and `c()`.
- Encoding: f64 as 16 lowercase hex digits of raw bits, f32 as 8, booleans as
  `true`/`false`; ASCII TSV with LF and a final LF.
- Documents: {json.dumps([{"kind": d["kind"], "rows": d["rows"]} for d in manifest["documents"]])}
  pinned in `summary.json` together with every file SHA-256.
"""


def compare_live(root=ROOT, jar=None, timeout=120):
    check_fixtures(root)
    path = root / FIXTURE
    captures = live_capture(jar or jar_path(root), timeout)
    native = joined(captures, 0)
    audit = joined(captures, 1)
    if native != (path / "native.tsv").read_bytes():
        raise NetherError("live native capture differs from fixture")
    if audit != (path / "native.audit").read_bytes():
        raise NetherError("live native audit differs from fixture")
    return native


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="recapture fixtures with two fresh JVMs per document")
    parser.add_argument("--live", action="store_true", help="compare a live native capture with committed fixtures")
    parser.add_argument("--jar", type=Path, help="explicit client JAR path (hash is always enforced)")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args(argv)
    try:
        if args.write:
            cases, native, _ = write_fixtures(jar=args.jar, timeout=args.timeout)
            print(f"PASS: wrote/verified DIMENSIONS-003-C01 Nether corpus; cases={len(cases)}; "
                  f"native_sha256={sha256(native)}")
            return 0
        cases, native, _ = check_fixtures()
        if args.live:
            compare_live(jar=args.jar, timeout=args.timeout)
        print(f"PASS: DIMENSIONS-003-C01 Nether corpus; cases={len(cases)}; "
              f"native_sha256={sha256(native)}")
        return 0
    except (NetherError, OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
