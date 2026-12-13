#!/usr/bin/env python3
"""Capture and verify the native Beta 1.7.3 mob model geometry corpus (ENTITIES-002-C01)."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src/EntityRenderOracle.java"
STUB = ROOT / "tools/oracle/stub/org/lwjgl/opengl/GL11.java"
FIXTURE = ROOT / "tests/fixtures/entities_render"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
SCHEMA = "1"
CLASS_NAMES = (
    "ko", "ps", "tz", "ib", "bt", "nw", "ge", "il", "eh", "nn", "mw", "ej", "fh", "in",
)
MOBS = ("Creeper", "Pig", "Sheep", "Zombie")
MODELS = ("il", "eh", "mw", "ej")
PARTS_BY_MODEL = {
    "il": tuple(f"il.{name}" for name in "abcdefg"),
    "eh": tuple(f"nn.{name}" for name in "defghi"),
    "mw": tuple(f"nn.{name}" for name in "defghi"),
    "ej": tuple(f"fh.{name}" for name in "abcdefghi"),
}
PART_COUNTS = {mob: len(PARTS_BY_MODEL[model]) for mob, model in zip(MOBS, MODELS)}
RENDERED_COUNTS = {"Creeper": 6, "Pig": 6, "Sheep": 6, "Zombie": 7}
CASE_COUNT = len(MOBS)
PART_COUNT = sum(PART_COUNTS.values())
QUADS_PER_PART = 6
CORNERS_PER_QUAD = 4
VERTEX_COUNT = PART_COUNT * QUADS_PER_PART * CORNERS_PER_QUAD
EXPECTED_ROWS = CASE_COUNT + PART_COUNT + VERTEX_COUNT
POSE_BITS = ("00000000", "00000000", "00000000", "00000000", "00000000", "3d800000")
POSE_AUDIT = "P0;m=00000000;n=0;args=" + ",".join(POSE_BITS)
HEADER = f"#ENTITIES_RENDER_NATIVE {SCHEMA} {JAR_SHA}"
ROW_HEADERS = (
    "#row case mob model pose_limb_swing pose_limb_yaw pose_age pose_head_yaw pose_head_pitch pose_scale part_count vertex_count",
    "#row part mob model part_index field_name rotation_x rotation_y rotation_z angle_x angle_y angle_z mirror show hidden rendered",
    "#row vertex mob model part_index quad_index corner x y z u v",
)
FIELD_COUNTS = {"case": 11, "part": 15, "vertex": 11}
METHOD_SIGNATURES = (
    "ko.a(FFFFFF)V",
    "ko.b(FFFFFF)V",
    "ps.a(F)V",
    "ps.a(FFF)V",
    "ps.a(FFFIIIF)V",
    "tz.a(Lnw;F)V",
    "tz.<init>([Lib;IIII)V",
    "ib.<init>(FFFFF)V",
    "nw.a()V",
    "nw.b()V",
    "nw.b(FFF)V",
    "nw.a(DDDDD)V",
    "ge.a(I)I",
    "in.a(F)F",
    "in.b(F)F",
    "il.<init>()V",
    "eh.<init>()V",
    "mw.<init>()V",
    "ej.<init>()V",
)
NATIVE_CALLS = ("ko.a(FFFFFF);ko.b(FFFFFF);ps.a(F);tz.a(nw,F);nw.b();nw.b(FFF);"
                "nw.a(DDDDD);nw.a();ge.a(I);GL11.glDrawArrays")
MANIFEST_FIELDS = (
    "schema_version", "jar_sha256", "source_sha256", "output_sha256",
    "capture_output_sha256", "capture_audit_sha256", "class_sha256", "class_source",
    "method_signatures", "case_count", "part_count", "vertex_count", "row_count",
    "part_counts", "rendered_counts", "pose_bits", "native_calls", "gl_stub_sha256",
    "provenance_sha256", "tsv_schema",
)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def default_jar() -> pathlib.Path:
    config = ROOT / "config/local.toml"
    if config.is_file():
        value = tomllib.loads(config.read_text()).get("paths", {}).get("client_jar")
        if value:
            return (ROOT / value).resolve()
    return (ROOT.parent / ".local/minecraft/client-b1.7.3.jar").resolve()


def pinned_jar(path: pathlib.Path) -> pathlib.Path:
    path = path.resolve()
    if not path.is_file() or sha(path.read_bytes()) != JAR_SHA:
        raise ValueError("wrong or missing pinned client JAR")
    return path


def class_hashes(jar: pathlib.Path) -> dict[str, str]:
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha(archive.read(f"{name}.class")) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as exc:
        raise ValueError(f"cannot verify pinned JAR class entries: {exc}") from exc


def stub_sha() -> str:
    return sha(STUB.read_bytes())


def canonical_int(field: str, context: str) -> int:
    if not re.fullmatch(r"-?(?:0|[1-9][0-9]*)", field):
        raise ValueError(f"{context}: non-canonical integer {field!r}")
    return int(field, 10)


def raw_float_bits(field: str, context: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{8}", field):
        raise ValueError(f"{context}: value is not 8 lowercase hex digits: {field!r}")
    value = struct.unpack(">f", bytes.fromhex(field))[0]
    if not math.isfinite(value):
        raise ValueError(f"{context}: non-finite float bits {field!r}")
    return field


def boolean(field: str, context: str) -> int:
    if field not in ("0", "1"):
        raise ValueError(f"{context}: boolean must be 0/1, got {field!r}")
    return int(field, 10)


def sha_hex(field: str, context: str) -> str:
    if not re.fullmatch(r"[0-9a-f]{64}", field):
        raise ValueError(f"{context}: value is not a lowercase SHA-256: {field!r}")
    return field


def parse_native(output: bytes, expected_hashes: dict[str, str] | None = None):
    """Strictly parse the native geometry TSV. Raises ValueError on any defect."""
    if not output.endswith(b"\n") or b"\r" in output:
        raise ValueError("native geometry output must use LF line endings and end with LF")
    try:
        lines = output.decode("ascii").splitlines()
    except UnicodeDecodeError as exc:
        raise ValueError("native geometry output must be ASCII") from exc
    header_size = 1 + len(CLASS_NAMES) + len(ROW_HEADERS)
    if len(lines) < header_size:
        raise ValueError("native geometry output is truncated")
    if lines[0] != HEADER:
        raise ValueError("native geometry header or JAR hash mismatch")
    for offset, name in enumerate(CLASS_NAMES, start=1):
        fields = lines[offset].split(" ")
        if len(fields) != 3 or fields[0] != "#class_sha256" or fields[1] != name:
            raise ValueError(f"class hash row {offset} is malformed or reordered")
        sha_hex(fields[2], f"class hash row {offset}")
        if expected_hashes is not None and fields[2] != expected_hashes[name]:
            raise ValueError(f"class hash row {offset} differs from the pinned JAR")
    for offset, expected in enumerate(ROW_HEADERS, start=1 + len(CLASS_NAMES)):
        if lines[offset] != expected:
            raise ValueError(f"row schema header {offset} is malformed or reordered")

    rows = lines[header_size:]
    if len(rows) != EXPECTED_ROWS:
        raise ValueError(
            f"native geometry corpus must contain exactly {EXPECTED_ROWS} rows, got {len(rows)}")

    result: list[tuple[str, tuple[str, ...]]] = []
    rendered = {mob: 0 for mob in MOBS}

    for index, line in enumerate(rows[:CASE_COUNT]):
        context = f"case row {index}"
        fields = line.split("\t")
        if len(fields) != FIELD_COUNTS["case"] or fields[0] != "case":
            raise ValueError(f"{context}: malformed case row")
        mob, model = fields[1], fields[2]
        if mob != MOBS[index] or model != MODELS[index]:
            raise ValueError(f"{context}: case rows are not in Creeper,Pig,Sheep,Zombie order")
        if tuple(fields[3:9]) != POSE_BITS:
            raise ValueError(f"{context}: pose differs from P0")
        part_count = canonical_int(fields[9], context)
        vertex_count = canonical_int(fields[10], context)
        if part_count != PART_COUNTS[mob] or vertex_count != part_count * QUADS_PER_PART * CORNERS_PER_QUAD:
            raise ValueError(f"{context}: part/vertex counts differ from the pinned model")
        result.append(("case", tuple(fields[1:])))

    part_base = CASE_COUNT
    global_index = 0
    for mob, model in zip(MOBS, MODELS):
        for field_name in PARTS_BY_MODEL[model]:
            context = f"part row {global_index}"
            fields = rows[part_base + global_index].split("\t")
            if len(fields) != FIELD_COUNTS["part"] or fields[0] != "part":
                raise ValueError(f"{context}: malformed part row")
            if fields[1] != mob or fields[2] != model:
                raise ValueError(f"{context}: part belongs to the wrong mob/model")
            if canonical_int(fields[3], context) != global_index:
                raise ValueError(f"{context}: part_index is not the global deterministic index")
            if fields[4] != field_name:
                raise ValueError(f"{context}: part order differs from {field_name}")
            for value in fields[5:11]:
                raw_float_bits(value, context)
            boolean(fields[11], context)
            if boolean(fields[12], context) != 1 or boolean(fields[13], context) != 0:
                raise ValueError(f"{context}: show/hidden flags differ from a full native render")
            rendered[mob] += boolean(fields[14], context)
            result.append(("part", tuple(fields[1:])))
            global_index += 1

    vertex_base = CASE_COUNT + PART_COUNT
    vertex_index = 0
    global_index = 0
    for mob, model in zip(MOBS, MODELS):
        for _ in PARTS_BY_MODEL[model]:
            for quad in range(QUADS_PER_PART):
                for corner in range(CORNERS_PER_QUAD):
                    context = f"vertex row {vertex_index}"
                    fields = rows[vertex_base + vertex_index].split("\t")
                    if len(fields) != FIELD_COUNTS["vertex"] or fields[0] != "vertex":
                        raise ValueError(f"{context}: malformed vertex row")
                    if fields[1] != mob or fields[2] != model:
                        raise ValueError(f"{context}: vertex belongs to the wrong mob/model")
                    if (canonical_int(fields[3], context) != global_index
                            or canonical_int(fields[4], context) != quad
                            or canonical_int(fields[5], context) != corner):
                        raise ValueError(f"{context}: vertex order differs from part/quad/corner")
                    for value in fields[6:11]:
                        raw_float_bits(value, context)
                    result.append(("vertex", tuple(fields[1:])))
                    vertex_index += 1
            global_index += 1

    if rendered != RENDERED_COUNTS:
        raise ValueError(f"native rendered mask differs from the pinned counts: {rendered}")
    return result


def summarize(rows) -> dict:
    counts = {"case": 0, "part": 0, "vertex": 0}
    for kind, _ in rows:
        counts[kind] += 1
    return {"case_count": counts["case"], "part_count": counts["part"],
            "vertex_count": counts["vertex"], "row_count": len(rows)}


def audit_fields(stderr: bytes) -> dict[str, list[str]]:
    if b"\r" in stderr:
        raise ValueError("native audit must use LF line endings")
    result: dict[str, list[str]] = {}
    for line in stderr.decode("ascii", "strict").splitlines():
        if not line.startswith("AUDIT "):
            continue
        fields = line.split(" ", 2)
        if len(fields) != 3:
            raise ValueError("malformed native audit line")
        result.setdefault(fields[1], []).append(fields[2])
    return result


def audit_bytes(stderr: bytes) -> bytes:
    return b"".join(line + b"\n" for line in stderr.splitlines() if line.startswith(b"AUDIT "))


def expected_audit(jar: pathlib.Path, hashes: dict[str, str]) -> dict[str, list[str]]:
    return {
        "schema": [SCHEMA],
        "jar_sha256": [JAR_SHA],
        "jar_sha256_after": [JAR_SHA],
        "class_sha256": [f"{name} {hashes[name]}" for name in CLASS_NAMES],
        "class_source": [f"{name} {jar}" for name in CLASS_NAMES],
        "method_signature": list(METHOD_SIGNATURES),
        "case_count": [str(CASE_COUNT)],
        "part_count": [str(PART_COUNT)],
        "vertex_count": [str(VERTEX_COUNT)],
        "row_count": [str(EXPECTED_ROWS)],
        "pose": [POSE_AUDIT],
        "gl_stub_sha256": [stub_sha()],
        "gl_context": ["false"],
        "world_instances": ["0"],
        "native_calls": [NATIVE_CALLS],
    }


def validate_audit(stderr: bytes, jar: pathlib.Path, hashes: dict[str, str]) -> None:
    actual = audit_fields(stderr)
    expected = expected_audit(jar, hashes)
    if actual != expected:
        missing = sorted(set(expected) - set(actual))
        extra = sorted(set(actual) - set(expected))
        raise ValueError(f"native audit mismatch: missing={missing} extra={extra}")


def require_exact(expected: bytes, actual: bytes) -> None:
    if expected != actual:
        left = expected.splitlines()
        right = actual.splitlines()
        for index in range(max(len(left), len(right))):
            a = left[index] if index < len(left) else None
            b = right[index] if index < len(right) else None
            if a != b:
                raise ValueError(f"native output differs at line {index}: "
                                 f"expected {a!r}, got {b!r}")
        raise ValueError("native output differs")


def capture(jar: pathlib.Path, build: pathlib.Path) -> tuple[bytes, bytes]:
    javac, java = shutil.which("javac"), shutil.which("java")
    if not javac or not java:
        raise ValueError("javac and java are required for the native geometry audit")
    classes = build / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        [javac, "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(classes), str(STUB), str(SOURCE)],
        capture_output=True, timeout=60, check=False,
    )
    if compiled.returncode:
        raise ValueError("javac failed: " + compiled.stderr.decode("utf-8", "replace")[-3000:])
    result = subprocess.run(
        [java, "-XX:-UsePerfData", "-Xmx512m", "-cp", f"{classes}{os.pathsep}{jar}",
         "EntityRenderOracle", str(jar), str(STUB)],
        capture_output=True, timeout=60, check=False,
    )
    if result.returncode:
        raise ValueError("native oracle failed: " + result.stderr.decode("utf-8", "replace")[-3000:])
    parse_native(result.stdout, class_hashes(jar))
    validate_audit(result.stderr, jar, class_hashes(jar))
    return result.stdout, result.stderr


def provenance(manifest: dict) -> bytes:
    lines = [
        "# ENTITIES-002 native mob model geometry corpus provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        "Models are constructed normally and rendered with ko.a(0,0,0,0,0,0.0625f);",
        "ko.m=0.0f, ko.n=false (pose P0). No entity, world or OpenGL context is created.",
        f"jar_sha256={manifest['jar_sha256']}",
        f"source_sha256={manifest['source_sha256']['EntityRenderOracle.java']}",
        f"gl_stub_sha256={manifest['gl_stub_sha256']}",
        "java_compile_release=8",
        "gl_context=false; world_instances=0; GL11 is a no-op stub that counts glDrawArrays",
        "native_calls=" + manifest["native_calls"],
        "method_signatures=" + ";".join(manifest["method_signatures"]),
        "parts are ordered lexicographically by <declaring_class>.<field>;",
        "part_index is the 0-based index in the global 28-part order (cases Creeper,Pig,Sheep,Zombie);",
        "quads are 0..5 and corners 0..3; floats are raw Float.floatToRawIntBits as 8 lowercase hex.",
        "Vertex x/y/z come from Vec3 doubles that are exactly float-representable and are",
        "therefore written as their exact float bits; the oracle fails on any lossy double.",
        "tz.b must be 4 and tz.c must be false for every quad; the oracle fails otherwise.",
        f"case_count={manifest['case_count']}",
        f"part_count={manifest['part_count']}",
        f"vertex_count={manifest['vertex_count']}",
        f"row_count={manifest['row_count']}",
        "part_counts=" + ",".join(f"{k}:{v}" for k, v in manifest["part_counts"].items()),
        "rendered_counts=" + ",".join(f"{k}:{v}" for k, v in manifest["rendered_counts"].items()),
        f"native.tsv sha256={manifest['output_sha256']}",
        "",
        "## Exact javap signatures",
        "",
        "```",
        "ko: public abstract class ko",
        "    public void a(float,float,float,float,float,float)",
        "    public void b(float,float,float,float,float,float)",
        "    public void a(ls,float,float,float)",
        "    public float m; public boolean n",
        "ps: public ps(int,int)",
        "    public void a(float,float,float,int,int,int)",
        "    public void a(float,float,float,int,int,int,float)",
        "    public void a(float,float,float)",
        "    public void a(float)",
        "    public float a; public float b; public float c",
        "    public float d; public float e; public float f",
        "    public boolean g; public boolean h; public boolean i",
        "tz: public tz(ib[],int,int,int,int)",
        "    public void a(nw,float)",
        "    public ib[] a; public int b; private boolean c",
        "ib: public ib(float,float,float,float,float)",
        "    public ib a(float,float)",
        "    public bt a; public float b; public float c",
        "nw: public void a(); public void b()",
        "    public void b(float,float,float)",
        "    public void a(double,double,double,double,double)",
        "ge: public static synchronized int a(int)",
        "il: public il(); public il(float)",
        "eh: public eh(); public eh(float)",
        "mw: public mw()",
        "ej: public ej()",
        "gv: public gv(ko,float)",
        "m:  public m()",
        "me: public me(ko,ko,float)",
        "xy: public xy(ko,ko,float)",
        "yx: public yx()",
        "v:  public v(fh,float)",
        "th: public bw a(java.lang.Class); public bw a(sn)",
        "    public void a(sn,double,double,double,float,float)",
        "bw: public abstract void a(sn,double,double,double,float,float)",
        "```",
        "",
        "Only ko ps tz ib bt nw ge il eh nn mw ej fh in are loaded and hash-pinned by",
        "C01; the renderer signatures gv/m/me/xy/yx/v/th/bw are recorded for context.",
        "No Rust code, JAR, class file, save or game asset is stored in Git.",
        "",
    ]
    text = "\n".join(lines)
    if not text.isascii():
        raise ValueError("provenance must be ASCII")
    return text.encode("ascii")


def manifest_from(jar: pathlib.Path, output: bytes, stderr: bytes,
                  hashes: dict[str, str]) -> dict:
    rows = parse_native(output, hashes)
    summary = summarize(rows)
    rendered = {mob: 0 for mob in MOBS}
    for kind, fields in rows:
        if kind == "part":
            rendered[fields[0]] += int(fields[13])
    return {
        "schema_version": int(SCHEMA),
        "jar_sha256": sha(jar.read_bytes()),
        "source_sha256": {"EntityRenderOracle.java": sha(SOURCE.read_bytes()),
                          "GL11.java": sha(STUB.read_bytes())},
        "output_sha256": sha(output),
        "capture_output_sha256": [sha(output), sha(output)],
        "capture_audit_sha256": sha(audit_bytes(stderr)),
        "class_sha256": hashes,
        "class_source": {name: str(jar) for name in CLASS_NAMES},
        "method_signatures": list(METHOD_SIGNATURES),
        "case_count": summary["case_count"],
        "part_count": summary["part_count"],
        "vertex_count": summary["vertex_count"],
        "row_count": summary["row_count"],
        "part_counts": dict(PART_COUNTS),
        "rendered_counts": rendered,
        "pose_bits": list(POSE_BITS),
        "native_calls": NATIVE_CALLS,
        "gl_stub_sha256": stub_sha(),
        "tsv_schema": {"header": HEADER, "row_headers": list(ROW_HEADERS),
                       "separator": "tab", "line_ending": "LF",
                       "float_encoding": "Float.floatToRawIntBits as 8 lowercase hex",
                       "case_order": list(MOBS), "model_order": list(MODELS),
                       "part_order": "lexicographic <declaring_class>.<field>",
                       "part_index": "global 0-based over all 28 parts",
                       "quad_order": list(range(QUADS_PER_PART)),
                       "corner_order": list(range(CORNERS_PER_QUAD))},
    }


def _set_provenance_hash(manifest: dict) -> dict:
    result = dict(manifest)
    result["provenance_sha256"] = sha(provenance(result))
    return result


def validate_manifest(manifest: dict, jar: pathlib.Path, output: bytes, stderr: bytes) -> None:
    missing = [field for field in MANIFEST_FIELDS if field not in manifest]
    if missing:
        raise ValueError("audit manifest is missing fields: " + ", ".join(missing))
    actual = _set_provenance_hash(manifest_from(jar, output, stderr, class_hashes(jar)))
    for field in MANIFEST_FIELDS:
        if manifest[field] != actual[field]:
            raise ValueError(f"audit manifest {field} mismatch")


def run(jar_path: pathlib.Path, live: bool, write: bool) -> None:
    jar = pinned_jar(jar_path)
    hashes = class_hashes(jar)
    if live:
        with tempfile.TemporaryDirectory(prefix="entities-render-oracle-") as temporary:
            base = pathlib.Path(temporary)
            captures = [capture(jar, base / f"run-{index}") for index in (1, 2)]
        if (captures[0][0] != captures[1][0]
                or audit_bytes(captures[0][1]) != audit_bytes(captures[1][1])):
            raise ValueError("two independent native captures differ")
        output, stderr = captures[0]
        manifest = manifest_from(jar, output, stderr, hashes)
        manifest["capture_output_sha256"] = [sha(item[0]) for item in captures]
        manifest = _set_provenance_hash(manifest)
        document = provenance(manifest)
        if write:
            FIXTURE.mkdir(parents=True, exist_ok=True)
            (FIXTURE / "native.tsv").write_bytes(output)
            (FIXTURE / "audit.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
            (FIXTURE / "provenance.md").write_bytes(document)
        else:
            require_exact((FIXTURE / "native.tsv").read_bytes(), output)
            expected_manifest = json.loads((FIXTURE / "audit.json").read_text())
            if expected_manifest != manifest:
                raise ValueError("live audit manifest differs from committed audit.json")
            require_exact((FIXTURE / "provenance.md").read_bytes(), document)
    else:
        output = (FIXTURE / "native.tsv").read_bytes()
        manifest = json.loads((FIXTURE / "audit.json").read_text())
        document = (FIXTURE / "provenance.md").read_bytes()
        if provenance(manifest) != document:
            raise ValueError("committed provenance.md differs from audit.json")
        # A saved audit has no stderr; all other fields are recomputed from the JAR and fixture.
        expected = manifest_from(jar, output, b"", hashes)
        expected["capture_audit_sha256"] = manifest.get("capture_audit_sha256")
        expected = _set_provenance_hash(expected)
        for field in MANIFEST_FIELDS:
            if manifest.get(field) != expected.get(field):
                raise ValueError(f"committed manifest {field} mismatch")

    rows = parse_native(output, hashes)
    summary = summarize(rows)
    print(f"PASS: {summary['case_count']} native mob model cases, {summary['part_count']} parts, "
          f"{summary['vertex_count']} vertices, {summary['row_count']} rows; "
          f"native SHA-256 {sha(output)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=pathlib.Path, default=None)
    parser.add_argument("--live", action="store_true", help="run two fresh JVM captures")
    parser.add_argument("--write", action="store_true",
                        help="replace the committed fixture after two fresh identical runs")
    args = parser.parse_args()
    try:
        run(args.jar or default_jar(), args.live, args.write)
    except (OSError, ValueError, subprocess.SubprocessError, json.JSONDecodeError,
            UnicodeDecodeError, zipfile.BadZipFile) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
