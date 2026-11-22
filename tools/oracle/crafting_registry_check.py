#!/usr/bin/env python3
"""Capture and verify the original Beta 1.7.3 crafting recipe registry."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/oracle/src/RecipeRegistryOracle.java"
FIXTURE = ROOT / "tests/fixtures/crafting_registry"
JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
CLASS_NAMES = ("hk", "is", "tt", "dt", "ky", "mq", "iz", "aa", "wl", "uu")
SCHEMA = "1"
EXPECTED_RECIPES = 151
EXPECTED_SHAPED = 120
EXPECTED_SHAPELESS = 31
EXPECTED_DISTINCT_IDS = 143
HEADER = "#CRAFTING_REGISTRY_NATIVE " + SCHEMA + " " + JAR_SHA
CASE_HEADER = "#case index kind width height ingredients result_id result_count result_damage"
LIMITS_HEADER = "#CRAFTING_REGISTRY_LIMITS " + SCHEMA + " " + JAR_SHA
LIMITS_COLUMNS = "item_id\tcount_limit\tdamage_limit"
MANIFEST_FIELDS = (
    "schema_version", "jar_sha256", "source_sha256", "output_sha256",
    "capture_output_sha256", "capture_audit_sha256", "limits_output_sha256",
    "class_sha256", "class_source", "recipe_count", "class_counts",
    "ingredient_count", "wildcard_count", "distinct_item_ids", "recipe_schema",
)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def canonical_int(field: str, context: str) -> int:
    if not field.isdecimal() or (len(field) > 1 and field.startswith("0")):
        raise ValueError(f"{context}: non-canonical decimal field {field!r}")
    return int(field, 10)


def signed_int(field: str, context: str) -> int:
    value = field[1:] if field.startswith("-") else field
    if not value.isdecimal() or (len(value) > 1 and value.startswith("0")):
        raise ValueError(f"{context}: non-canonical integer field {field!r}")
    return int(field, 10)


def parse_stack(encoded: str, context: str) -> tuple[int, int, int]:
    parts = encoded.split(":")
    if len(parts) != 3:
        raise ValueError(f"{context}: ingredient must be id:count:damage or '-'")
    item_id = canonical_int(parts[0], context)
    count = canonical_int(parts[1], context)
    damage = signed_int(parts[2], context)
    if item_id <= 0 or count < 1 or damage < -1:
        raise ValueError(f"{context}: native stack fields out of domain")
    return item_id, count, damage


def parse_native(output: bytes) -> list[tuple]:
    if not output.endswith(b"\n") or b"\r" in output:
        raise ValueError("native registry output must use LF line endings and end with LF")
    try:
        lines = output.decode("ascii").splitlines()
    except UnicodeDecodeError as exc:
        raise ValueError("native registry output must be ASCII") from exc
    if len(lines) < 13:
        raise ValueError("native registry output is truncated")
    if lines[0] != HEADER:
        raise ValueError("native registry header or JAR hash mismatch")
    for offset, name in enumerate(CLASS_NAMES, start=1):
        fields = lines[offset].split(" ")
        if len(fields) != 3 or fields[0] != "#class_sha256" or fields[1] != name:
            raise ValueError(f"class hash row {offset} is malformed or reordered")
        if len(fields[2]) != 64 or any(char not in "0123456789abcdef" for char in fields[2]):
            raise ValueError(f"class hash row {offset} is not a lowercase SHA-256")
    if lines[11] != CASE_HEADER:
        raise ValueError("native registry case header mismatch")
    rows = lines[12:]
    if len(rows) != EXPECTED_RECIPES:
        raise ValueError(f"native registry must contain exactly {EXPECTED_RECIPES} rows, got {len(rows)}")
    result: list[tuple] = []
    for index, line in enumerate(rows):
        context = f"recipe row {index}"
        fields = line.split("\t")
        if len(fields) != 8:
            raise ValueError(f"{context}: expected eight tab-separated fields")
        if canonical_int(fields[0], context) != index:
            raise ValueError(f"{context}: index must be ordered exactly once")
        kind = fields[1]
        if kind not in ("is", "tt"):
            raise ValueError(f"{context}: unknown recipe kind {kind!r}")
        width = canonical_int(fields[2], context)
        height = canonical_int(fields[3], context)
        if kind == "is":
            if not 1 <= width <= 3 or not 1 <= height <= 3:
                raise ValueError(f"{context}: shaped width/height outside 1..3")
        elif width != 0 or height != 0:
            raise ValueError(f"{context}: shapeless width/height must be zero")
        if fields[4] == "":
            raise ValueError(f"{context}: empty ingredient list")
        parts = fields[4].split(",")
        if any(part == "" for part in parts):
            raise ValueError(f"{context}: empty ingredient cell")
        ingredients: list[tuple[int, int, int] | None] = []
        for cell, part in enumerate(parts):
            ingredients.append(None if part == "-" else parse_stack(part, f"{context} cell {cell}"))
        if kind == "is" and len(ingredients) != width * height:
            raise ValueError(f"{context}: shaped ingredient count must equal width*height")
        if kind == "tt" and len(ingredients) < 1:
            raise ValueError(f"{context}: shapeless recipe needs an ingredient")
        result_stack = parse_stack(fields[5] + ":" + fields[6] + ":" + fields[7], f"{context} result")
        if result_stack[2] < 0:
            raise ValueError(f"{context}: recipe result damage cannot be a wildcard")
        result.append((index, kind, width, height, tuple(ingredients), result_stack))
    return result


def summarize(rows: list[tuple]) -> dict:
    item_ids: set[int] = set()
    ingredient_count = 0
    wildcard_count = 0
    class_counts = {"is": 0, "tt": 0}
    for _, kind, _, _, ingredients, result in rows:
        class_counts[kind] += 1
        item_ids.add(result[0])
        for stack in ingredients:
            if stack is None:
                continue
            ingredient_count += 1
            item_ids.add(stack[0])
            if stack[2] == -1:
                wildcard_count += 1
    return {
        "recipe_count": len(rows),
        "class_counts": class_counts,
        "ingredient_count": ingredient_count,
        "wildcard_count": wildcard_count,
        "distinct_item_ids": len(item_ids),
    }


def parse_limits(output: bytes, rows: list[tuple] | None = None) -> dict[int, tuple[int, int]]:
    if not output.endswith(b"\n") or b"\r" in output:
        raise ValueError("limits output must use LF line endings and end with LF")
    try:
        lines = output.decode("ascii").splitlines()
    except UnicodeDecodeError as exc:
        raise ValueError("limits output must be ASCII") from exc
    if len(lines) < 13 or lines[0] != LIMITS_HEADER:
        raise ValueError("limits header or JAR hash mismatch")
    for offset, name in enumerate(CLASS_NAMES, start=1):
        fields = lines[offset].split(" ")
        if len(fields) != 3 or fields[0] != "#class_sha256" or fields[1] != name:
            raise ValueError(f"limits class hash row {offset} is malformed or reordered")
    if lines[11] != LIMITS_COLUMNS:
        raise ValueError("limits column header mismatch")
    limits: dict[int, tuple[int, int]] = {}
    previous = 0
    for line in lines[12:]:
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError("limits row must have three tab-separated fields")
        item_id = canonical_int(fields[0], "limits id")
        count_limit = canonical_int(fields[1], "limits count")
        damage_limit = canonical_int(fields[2], "limits damage")
        if item_id <= previous or count_limit < 1 or damage_limit < 0:
            raise ValueError("limits ids must be strictly ascending with valid native limits")
        limits[item_id] = (count_limit, damage_limit)
        previous = item_id
    if rows is not None and len(limits) != summarize(rows)["distinct_item_ids"]:
        raise ValueError("limits must cover every distinct recipe item ID exactly once")
    return limits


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


def audit_fields(stderr: bytes) -> dict[str, list[str]]:
    if b"\r" in stderr:
        raise ValueError("native audit must use LF line endings")
    result: dict[str, list[str]] = {}
    for line in stderr.decode("ascii", "strict").splitlines():
        if not line.startswith("AUDIT "):
            continue
        fields = line.split(" ")
        if len(fields) < 2:
            raise ValueError("malformed native audit line")
        result.setdefault(fields[1], []).append(" ".join(fields[2:]))
    return result


def audit_bytes(stderr: bytes) -> bytes:
    return b"".join(line + b"\n" for line in stderr.splitlines() if line.startswith(b"AUDIT "))


def expected_audit(jar: pathlib.Path, hashes: dict[str, str], rows: list[tuple]) -> dict[str, list[str]]:
    summary = summarize(rows)
    expected: dict[str, list[str]] = {
        "schema": [SCHEMA],
        "jar_sha256": [JAR_SHA],
        "recipe_count": [str(summary["recipe_count"])],
        "class_count": [f"is {summary['class_counts']['is']}", f"tt {summary['class_counts']['tt']}"],
        "ingredient_count": [str(summary["ingredient_count"])],
        "wildcard_count": [str(summary["wildcard_count"])],
        "distinct_item_ids": [str(summary["distinct_item_ids"])],
        "ky_order_ok": ["1"],
    }
    for name in CLASS_NAMES:
        expected["class_sha256"] = expected.get("class_sha256", []) + [f"{name} {hashes[name]}"]
        expected["class_source"] = expected.get("class_source", []) + [f"{name} {jar}"]
    return expected


def validate_audit(stderr: bytes, jar: pathlib.Path, hashes: dict[str, str], rows: list[tuple]) -> None:
    actual = audit_fields(stderr)
    expected = expected_audit(jar, hashes, rows)
    if actual != expected:
        raise ValueError(f"native audit mismatch: expected {sorted(expected)}, got {sorted(actual)}")


def capture(jar: pathlib.Path, build: pathlib.Path, limits: bool = False) -> tuple[bytes, bytes]:
    javac, java = shutil.which("javac"), shutil.which("java")
    if not javac or not java:
        raise ValueError("javac and java are required for the native recipe audit")
    classes = build / "classes"
    classes.mkdir(parents=True)
    compiled = subprocess.run(
        [javac, "--release", "8", "-encoding", "UTF-8", "-cp", str(jar),
         "-d", str(classes), str(SOURCE)],
        capture_output=True, timeout=60, check=False,
    )
    if compiled.returncode:
        raise ValueError("javac failed: " + compiled.stderr.decode("utf-8", "replace")[-3000:])
    command = [java, "-cp", f"{classes}{os.pathsep}{jar}", "RecipeRegistryOracle", str(jar)]
    if limits:
        command.append("--limits")
    result = subprocess.run(command, capture_output=True, timeout=60, check=False)
    if result.returncode:
        raise ValueError("native oracle failed: " + result.stderr.decode("utf-8", "replace")[-3000:])
    output = result.stdout
    if limits:
        parse_limits(output)
    else:
        parse_native(output)
    return output, result.stderr


def provenance(manifest: dict) -> bytes:
    lines = [
        "# CRAFTS-001 native crafting registry provenance",
        "",
        "Source of truth: the pinned Beta 1.7.3 client JAR, observed by reflection.",
        f"jar_sha256={manifest['jar_sha256']}",
        f"source_sha256={manifest['source_sha256']['RecipeRegistryOracle.java']}",
        f"java_compile_release=8",
        f"bootstrap=Class.forName(uu) before hk.a(); hk.<clinit> stdout suppressed",
        "registry=hk.a().b(); cross-checked against field hk.b; native ky order verified with ky.a(dt,dt)",
        "native_fields=is.b width; is.c height; is.d iz[] row-major; is.e result;",
        "  tt.a result; tt.b List ingredients; iz.c id; iz.a count; iz.i() damage (-1 wildcard)",
        f"recipe_count={manifest['recipe_count']}",
        f"class_counts=is:{manifest['class_counts']['is']},tt:{manifest['class_counts']['tt']}",
        f"ingredient_count={manifest['ingredient_count']}",
        f"wildcard_count={manifest['wildcard_count']}",
        f"distinct_item_ids={manifest['distinct_item_ids']}",
        f"native.tsv sha256={manifest['output_sha256']}",
        f"limits.tsv sha256={manifest['limits_output_sha256']}",
        "limits=iz.c() count limit and iz.j() damage limit for every distinct recipe item ID",
        "Columns: index, kind, width, height, ingredients (comma CSV id:count:damage or -),",
        "  result_id, result_count, result_damage; fields are tab separated with LF endings.",
        "No Rust code, decompilation, JAR, class file, save or game asset is stored in Git.",
        "",
    ]
    text = "\n".join(lines)
    if not text.isascii():
        raise ValueError("provenance must be ASCII")
    return text.encode("ascii")


def manifest_from(
    jar: pathlib.Path, source_bytes: bytes, output: bytes, limits_output: bytes,
    stderr: bytes, hashes: dict[str, str],
) -> dict:
    rows = parse_native(output)
    parse_limits(limits_output, rows)
    validate_audit(stderr, jar, hashes, rows)
    return {
        "schema_version": int(SCHEMA),
        "jar_sha256": sha(jar.read_bytes()),
        "source_sha256": {"RecipeRegistryOracle.java": sha(source_bytes)},
        "output_sha256": sha(output),
        "capture_output_sha256": [sha(output), sha(output)],
        "capture_audit_sha256": sha(audit_bytes(stderr)),
        "limits_output_sha256": sha(limits_output),
        "class_sha256": hashes,
        "class_source": {name: str(jar) for name in CLASS_NAMES},
        **summarize(rows),
        "recipe_schema": {
            "header": HEADER,
            "case_header": CASE_HEADER,
            "kinds": {"is": "shaped", "tt": "shapeless"},
            "native_fields": {
                "width": "is.b", "height": "is.c", "ingredients": "is.d (row-major)",
                "shaped_result": "is.e", "shapeless_result": "tt.a",
                "shapeless_ingredients": "tt.b", "id": "iz.c",
                "count": "iz.a", "damage": "iz.i()", "wildcard": -1,
            },
            "limits_header": LIMITS_HEADER,
            "limits_columns": LIMITS_COLUMNS,
            "limits_fields": {"count_limit": "iz.c()", "damage_limit": "iz.j()"},
            "separator": "tab", "line_ending": "LF",
        },
    }


def validate_evidence(
    captures: list[tuple[bytes, bytes]], limits_capture: tuple[bytes, bytes],
    expected_output: bytes, expected_limits: bytes, expected_manifest: dict,
    expected_provenance: bytes, source_bytes: bytes, jar: pathlib.Path,
) -> None:
    if len(captures) != 2:
        raise ValueError("exactly two independent native captures are required")
    if captures[0][0] != captures[1][0]:
        raise ValueError("independent native recipe captures differ")
    if audit_bytes(captures[0][1]) != audit_bytes(captures[1][1]):
        raise ValueError("independent native audits differ")
    if captures[0][0] != expected_output:
        raise ValueError("native recipe capture differs from committed native.tsv")
    if limits_capture[0] != expected_limits:
        raise ValueError("native limits capture differs from committed limits.tsv")
    missing = [field for field in MANIFEST_FIELDS if field not in expected_manifest]
    if missing:
        raise ValueError("committed audit manifest is missing fields: " + ", ".join(missing))
    actual = manifest_from(
        jar, source_bytes, captures[0][0], limits_capture[0], captures[0][1], class_hashes(jar),
    )
    actual["capture_output_sha256"] = [sha(c[0]) for c in captures]
    for field in MANIFEST_FIELDS:
        if expected_manifest[field] != actual[field]:
            raise ValueError(f"audit manifest {field} mismatch")
    if provenance(expected_manifest) != expected_provenance:
        raise ValueError("committed provenance.md differs from the pinned manifest")


def run(jar_path: pathlib.Path, write: bool) -> None:
    jar = pinned_jar(jar_path)
    source_bytes = SOURCE.read_bytes()
    hashes = class_hashes(jar)
    with tempfile.TemporaryDirectory(prefix="crafting-registry-oracle-") as temporary:
        base = pathlib.Path(temporary)
        captures = [capture(jar, base / f"run-{index}") for index in (1, 2)]
        if captures[0][0] != captures[1][0] or audit_bytes(captures[0][1]) != audit_bytes(captures[1][1]):
            raise ValueError("two fresh native captures differ")
        limits_capture = capture(jar, base / "limits", limits=True)
    output, stderr = captures[0]
    limits_output = limits_capture[0]
    manifest = manifest_from(jar, source_bytes, output, limits_output, stderr, hashes)
    document = provenance(manifest)
    if write:
        FIXTURE.mkdir(parents=True, exist_ok=True)
        (FIXTURE / "native.tsv").write_bytes(output)
        (FIXTURE / "limits.tsv").write_bytes(limits_output)
        (FIXTURE / "audit.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
        (FIXTURE / "provenance.md").write_bytes(document)
    else:
        expected_output = (FIXTURE / "native.tsv").read_bytes()
        expected_limits = (FIXTURE / "limits.tsv").read_bytes()
        expected_manifest = json.loads((FIXTURE / "audit.json").read_text())
        expected_provenance = (FIXTURE / "provenance.md").read_bytes()
        validate_evidence(captures, limits_capture, expected_output, expected_limits,
                          expected_manifest, expected_provenance, source_bytes, jar)
    print(f"PASS: {manifest['recipe_count']} native recipes "
          f"({manifest['class_counts']['is']} is / {manifest['class_counts']['tt']} tt); "
          f"two identical captures; native SHA-256 {sha(output)}; "
          f"limits SHA-256 {sha(limits_output)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=pathlib.Path, default=JAR)
    parser.add_argument("--write", action="store_true", help="replace the committed native fixture after two fresh identical runs")
    args = parser.parse_args()
    try:
        run(args.jar, args.write)
    except (OSError, ValueError, subprocess.SubprocessError, json.JSONDecodeError,
            UnicodeDecodeError, zipfile.BadZipFile) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
