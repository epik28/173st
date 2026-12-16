"""Capture native special-block placement metadata in disposable memory chunks.

The oracle drives the pinned Beta 1.7.3 client's own item-use/placement path
(``ob.a(gs, fd, iz, x, y, z, side)``) against byte-array chunks only, and replays
the native metadata pipeline (``world.b`` + ``Block.onBlockPlaced`` +
``Block.onBlockAdded``) in a second fresh memory world so orientation rules are
visible separately from later neighbour side effects. It records the resulting
block ID+metadata, accepted/rejected, inventory delta and the local
before/after neighbourhood for every case, twice, and refuses to write a
fixture when the two independent JVM runs differ.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
JAR_SHA = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
FIXTURE_DIR = ROOT / "tests/fixtures/block_orient"
SOURCE = FIXTURE_DIR / "BlockOrientOracle.java"
OUTPUT = FIXTURE_DIR / "native.tsv"
AUDIT = FIXTURE_DIR / "audit.json"

# Accepted block_registry "Special" IDs: the metadata domain of each ID is
# pinned by the accepted render/redstone corpora. IDs the registry marks
# Unsupported have no accepted model and are outside this corpus.
IDS = (27, 28, 36, 44, 50, 53, 54, 59, 60, 64, 65, 66, 67, 70, 71, 72, 75, 76, 78, 81, 85, 90)
DAMAGES = {44: (0, 1, 2)}
SIDES = (0, 1, 2, 3, 4, 5)
YAWS = (0, 90, 180, 270)
PITCHES = (-90, 0, 90)
NEIGHBORS = ("air", "solid_below", "sand_below", "same_target")
# side 1 places into the cell above the aimed stone: a "below" variant would
# overwrite the aimed block, so the Java matrix does not generate those cases.
SIDE_ONE_SKIPPED = ("solid_below", "sand_below")
FIELDS = (
    "id",
    "item",
    "damage",
    "side",
    "yaw",
    "pitch",
    "neighbor",
    "clicked_before",
    "accepted",
    "target_after",
    "above_after",
    "below_after",
    "stack_before",
    "stack_after",
    "damage_before",
    "damage_after",
    "meta_placed",
    "meta_added",
    "upper_added",
    "before",
    "after",
)
CROSS = ((0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
# Accepted native fixtures this corpus must leave untouched.
ACCEPTED_FIXTURES = (
    "tests/fixtures/block/native.tsv",
    "tests/fixtures/block-placement/native.tsv",
)


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def damages(item: int) -> tuple[int, ...]:
    return DAMAGES.get(item, (0,))


def expected_case_ids() -> list[str]:
    out = []
    for item in IDS:
        for damage in damages(item):
            for side in SIDES:
                for yaw in YAWS:
                    for pitch in PITCHES:
                        out.append(f"b{item}_d{damage}_s{side}_y{yaw}_p{pitch}_nair")
            for side in SIDES:
                for neighbor in NEIGHBORS:
                    if neighbor == "air" or (
                        side == 1 and neighbor in SIDE_ONE_SKIPPED
                    ):
                        continue
                    out.append(f"b{item}_d{damage}_s{side}_y0_p0_n{neighbor}")
    return out


def parse(raw: bytes) -> list[dict[str, str]]:
    if len(raw) > 4 * 1024 * 1024 or not raw.endswith(b"\n") or b"\r" in raw:
        raise ValueError("block orientation native TSV exceeds limits or has invalid line endings")
    lines = raw.decode("ascii").splitlines()
    expected_ids = expected_case_ids()
    if len(lines) != len(expected_ids) + 2:
        raise ValueError("block orientation native TSV has wrong case count")
    if lines[0] != f"#BLOCK_ORIENT_NATIVE\t1\t{JAR_SHA}":
        raise ValueError("block orientation native TSV has wrong schema or JAR")
    if tuple(lines[1].removeprefix("#").split("\t")) != FIELDS:
        raise ValueError("block orientation native TSV fields differ")
    rows: dict[str, dict[str, str]] = {}
    for line in lines[2:]:
        columns = line.split("\t")
        if len(columns) != len(FIELDS):
            raise ValueError("block orientation case row is malformed")
        row = dict(zip(FIELDS, columns, strict=True))
        case = row["id"]
        if case in rows:
            raise ValueError("block orientation case row is duplicated")
        rows[case] = row
    if set(rows) != set(expected_ids):
        raise ValueError("block orientation case set differs from the declared matrix")
    for case, row in rows.items():
        item, damage, side, yaw, pitch, neighbor = _case_axes(case)
        if (
            int(row["item"]) != item
            or int(row["damage"]) != damage
            or int(row["side"]) != side
            or int(row["yaw"]) != yaw
            or int(row["pitch"]) != pitch
            or row["neighbor"] != neighbor
        ):
            raise ValueError(f"case id fields differ from row fields: {case}")
        if damage not in damages(item):
            raise ValueError(f"case uses an undeclared item damage: {case}")
        if row["clicked_before"] != "1:0":
            raise ValueError(f"clicked block state is not the captured stone target: {case}")
        if row["accepted"] not in {"true", "false"}:
            raise ValueError(f"accepted field is not boolean: {case}")
        for key in ("stack_before", "stack_after", "damage_before", "damage_after"):
            if not row[key].isdigit():
                raise ValueError(f"integer field {key} is invalid: {case}")
        if row["stack_before"] != "1":
            raise ValueError(f"inventory capture does not start with one item: {case}")
        if row["damage_after"] != row["damage_before"]:
            raise ValueError(f"placement changed the item damage: {case}")
        if row["accepted"] == "true":
            allowed = {int(row["stack_before"]), int(row["stack_before"]) - 1}
            if int(row["stack_after"]) not in allowed:
                raise ValueError(f"accepted case has an impossible inventory delta: {case}")
        else:
            if row["stack_after"] != row["stack_before"]:
                raise ValueError(f"rejected case consumed the item: {case}")
            if row["target_after"] != _cross_value(row["before"], 0):
                raise ValueError(f"rejected case mutated the target: {case}")
        for key in ("target_after", "above_after", "below_after", "meta_placed", "meta_added", "upper_added"):
            if "unloaded" in row[key] or ":" not in row[key]:
                raise ValueError(f"state field {key} is not a captured block state: {case}")
        if row["neighbor"] == "same_target" and row["meta_placed"] == "unloaded":
            raise ValueError(f"same-target probe lost its target: {case}")
        for name in ("before", "after"):
            cells = row[name].split(",")
            if len(cells) != len(CROSS):
                raise ValueError(f"neighbourhood snapshot is incomplete: {case}")
            for cell, offset in zip(cells, CROSS, strict=True):
                head, _, value = cell.partition("=")
                if head != ":".join(str(v) for v in offset) or (
                    value != "unloaded" and ":" not in value
                ):
                    raise ValueError(f"neighbourhood snapshot is malformed: {case}")
    if any("unloaded" in rows[case]["before"].split(",")[0] for case in rows):
        raise ValueError("the aimed block cell is not a loaded state")
    _check_pitch_invariance(rows)
    return list(rows.values())


def _cross_value(snapshot: str, index: int) -> str:
    return snapshot.split(",")[index].split("=")[1]


def _case_axes(case: str) -> tuple[int, int, int, int, int, str]:
    try:
        head, neighbor = case.split("_n", 1)
        item, damage, side, yaw, pitch = (part[1:] for part in head.split("_"))
        return int(item), int(damage), int(side), int(yaw), int(pitch), neighbor
    except (ValueError, IndexError) as error:
        raise ValueError(f"case id is malformed: {case}") from error


def _check_pitch_invariance(rows: dict[str, dict[str, str]]) -> None:
    for case, row in rows.items():
        if row["pitch"] == "0":
            continue
        base = rows.get(case.replace(f"_p{row['pitch']}_", "_p0_"))
        if base is None:
            raise ValueError(f"pitch case has no zero-pitch pair: {case}")
        for key in FIELDS:
            if key not in {"id", "pitch"} and row[key] != base[key]:
                raise ValueError(f"placement changed with pitch only: {case} field {key}")


def capture(jar_path: Path | None = None) -> tuple[bytes, dict]:
    jar = (jar_path or ROOT / "../.local/minecraft/client-b1.7.3.jar").resolve(strict=True)
    if sha(jar.read_bytes()) != JAR_SHA:
        raise ValueError("configured pinned Beta 1.7.3 JAR hash mismatch")
    source = SOURCE.read_bytes()
    with tempfile.TemporaryDirectory(prefix="block-orient-native-") as temp:
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(
            ["javac", "-cp", str(jar), "-d", str(classes), str(SOURCE)],
            check=True,
            capture_output=True,
            timeout=60,
        )
        proc = subprocess.run(
            [
                "java",
                "-XX:-UsePerfData",
                "-Xmx512m",
                "-cp",
                f"{classes}:{jar}",
                "BlockOrientOracle",
                str(jar),
            ],
            check=True,
            capture_output=True,
            timeout=300,
        )
    parse(proc.stdout)
    audit = json.loads(proc.stderr.decode("utf-8"))
    fixtures = {name: sha((ROOT / name).read_bytes()) for name in ACCEPTED_FIXTURES}
    if (
        audit.get("jar_sha256") != JAR_SHA
        or audit.get("native_cases") != len(expected_case_ids())
        or audit.get("captures") != 2
        or audit.get("repeat_identical") is not True
        or audit.get("world_constructors") != 0
        or audit.get("save_access") is not False
        or audit.get("rotation_fields") != {"yaw": "sn.aS", "pitch": "sn.aT"}
        or not audit.get("classes")
    ):
        raise ValueError("block orientation native provenance or isolation audit mismatch")
    audit["oracle_source_sha256"] = sha(source)
    audit["accepted_fixtures"] = fixtures
    return proc.stdout, audit


def verify(write: bool = False, jar: Path | None = None) -> dict:
    first, audit = capture(jar)
    second, repeat_audit = capture(jar)
    if first != second or audit != repeat_audit:
        raise AssertionError("independent native block orientation captures differ")
    audit["output_sha256"] = sha(first)
    audit["independent_repeat_identical"] = True
    if write:
        FIXTURE_DIR.mkdir(parents=True, exist_ok=True)
        OUTPUT.write_bytes(first)
        AUDIT.write_text(json.dumps(audit, indent=2, sort_keys=True) + "\n")
    elif not OUTPUT.exists() or OUTPUT.read_bytes() != first:
        raise AssertionError("live native block orientation differs from retained fixture")
    elif not AUDIT.exists() or json.loads(AUDIT.read_text()) != audit:
        raise AssertionError("live native block orientation audit differs from retained provenance")
    return {
        "cases": len(parse(first)),
        "sha256": sha(first),
        "repeat_identical": True,
        "jar_sha256": JAR_SHA,
    }


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--jar", type=Path, default=None)
    args = parser.parse_args()
    print(json.dumps(verify(args.write, args.jar), indent=2))
