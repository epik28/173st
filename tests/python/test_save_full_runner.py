"""SAVE-002 guard tests: pins, corpus, canonical projections and strict exit codes."""
import gzip
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zlib

from tools.parity import save_full_run
from tools.oracle import save_corpus, save_full_corpus

ROOT = save_full_run.ROOT
LIVE = ROOT / save_full_corpus.LIVE
NATIVE = ROOT / save_full_corpus.NATIVE
AUDIT = ROOT / save_full_corpus.AUDIT
PROBE = ROOT / save_full_run.PROBE
CONFIG = ROOT / "config/local.toml"


def live_ready():
    if not CONFIG.is_file() or not (ROOT / "artifacts/user-world-postplay.sha256").is_file():
        return False
    try:
        save_full_corpus.source_manifest(ROOT)
        save_full_corpus.pinned_jar(ROOT / save_full_corpus.configuration(ROOT)["client_jar"])
    except (save_full_corpus.SaveError, OSError, KeyError):
        return False
    return True


def chunk_nbt(entities=None, blocks=None):
    level = {b"xPos": (3, 0), b"zPos": (3, 0), b"LastUpdate": (4, 1437),
             b"Blocks": (7, blocks if blocks is not None else bytes(32768)),
             b"HeightMap": (7, bytes(256)), b"TerrainPopulated": (1, 1),
             b"Entities": (9, (10, entities or [])),
             b"TileEntities": (9, (1, []))}
    return save_full_corpus.encode_tag((10, {b"Level": (10, level)}))


def make_region(entries):
    """Minimal valid McRegion file: (slot, raw NBT, timestamp) entries."""
    header = bytearray(8192)
    body = bytearray()
    offset = 2
    for slot, raw, timestamp in entries:
        payload = zlib.compress(raw)
        record = (len(payload) + 1).to_bytes(4, "big") + b"\x02" + payload
        count = (len(record) + 4095) // 4096
        header[slot * 4:slot * 4 + 4] = ((offset << 8) | count).to_bytes(4, "big")
        header[4096 + slot * 4:4100 + slot * 4] = timestamp.to_bytes(4, "big")
        body += record + b"\x00" * (count * 4096 - len(record))
        offset += count
    return bytes(header) + bytes(body)


def make_world(directory, regions):
    directory = Path(directory)
    (directory / "region").mkdir(parents=True)
    for name, data in regions.items():
        (directory / "region" / name).write_bytes(data)
    return directory


class SaveFullFixtureTests(unittest.TestCase):
    def test_fixture_pins_match_committed_files(self):
        audit = json.loads(AUDIT.read_text())
        native = NATIVE.read_bytes()
        self.assertEqual(audit["jar_sha256"], save_full_corpus.JAR_SHA)
        self.assertEqual(audit["native_rows_sha256"], save_full_corpus.sha256(native))
        self.assertEqual(audit["corpus_sha256"], save_full_corpus.sha256(LIVE.read_bytes()))
        self.assertEqual(audit["native_classes"], save_full_corpus.CLASS_NAMES)
        self.assertEqual(len(native.splitlines()), 10)
        for line in native.decode().splitlines():
            self.assertEqual(len(line.split("\t")), len(save_full_corpus.CANON_FIELDS))

    def test_class_hashes_match_configured_jar(self):
        if not live_ready():
            self.skipTest("local JAR is not configured")
        jar = save_full_corpus.pinned_jar(ROOT / save_full_corpus.configuration(ROOT)["client_jar"])
        audit = json.loads(AUDIT.read_text())
        self.assertEqual(save_full_corpus.class_hashes(jar), audit["class_sha256"])
        self.assertEqual(len(audit["class_sha256"]), len(save_full_corpus.CLASS_NAMES))

    def test_corpus_shape(self):
        cases = save_full_corpus.parse_corpus(LIVE.read_bytes())
        self.assertEqual([case["id"] for case in cases], save_full_corpus.MANDATORY)
        by_id = {case["id"]: case for case in cases}
        self.assertEqual(len(by_id["all25"]["edits"]), 25)
        self.assertEqual({(e["cx"], e["cz"]) for e in by_id["all25"]["edits"]},
                         set(save_full_corpus.SCENE))
        self.assertEqual(by_id["player"]["player"]["inventory"],
                         [[0, 1, 5, 0], [35, 17, 2, 3], [100, 298, 1, 7], [103, 314, 1, 0]])
        self.assertEqual(by_id["both"]["clock"], 20000)
        self.assertEqual(by_id["both"]["weather"], [1234, 1, 5678, 1])
        self.assertEqual(by_id["new-region"]["drop_region"], [0, 0])
        self.assertEqual(by_id["tile-entity"]["inject"], {"fixture": "chest", "cx": 1, "cz": 1})
        self.assertEqual(by_id["metadata"]["edits"][0]["old_id"],
                         by_id["metadata"]["edits"][0]["new_id"])

    def test_corpus_rejects_missing_extra_reordered_and_duplicate_rows(self):
        lines = [line for line in LIVE.read_text().splitlines() if not line.startswith("#")]
        for name, table in (("missing", lines[:-1]), ("reordered", [lines[-1]] + lines[:-1])):
            with self.assertRaises(save_full_corpus.SaveError, msg=name):
                save_full_corpus.parse_corpus("\n".join(table) + "\n")
        with self.assertRaises(save_full_corpus.SaveError):
            save_full_corpus.parse_corpus("\n".join(lines + [lines[0]]) + "\n")
        duplicate = lines[:]
        duplicate.insert(1, lines[1])
        with self.assertRaises(save_full_corpus.SaveError):
            save_full_corpus.parse_corpus("\n".join(duplicate) + "\n")

    def test_corpus_rejects_field_mutations(self):
        text = LIVE.read_text()
        mutations = [
            text.replace("\t-3\t-3\t3\t1\t0\t1\t3", "\t-4\t-3\t3\t1\t0\t1\t3", 1),  # chunk outside scene
            text.replace("\t10\t68\t2\t17\t17\t0\t1", "\t10\t68\t2\t17\t18\t0\t1"),  # metadata id
            text.replace("\t42360000\t", "\t4236000\t", 1),            # yaw bits
            text.replace("\t20000\n", "\t020000\n", 1),                # clock
            text.replace("\t1234\t1\t5678\t1", "\t1234\t2\t5678\t1"),   # weather flag
            text.replace("drop-region\t0\t0", "drop-region\t0\t1"),     # setup
            text.replace("inject-tile-entity\t1\t1\tchest", "inject-tile-entity\t1\t2\tchest"),
        ]
        for index, mutation in enumerate(mutations):
            self.assertNotEqual(mutation, text, msg=f"mutation {index} did not apply")
            with self.assertRaises(save_full_corpus.SaveError, msg=f"mutation {index}"):
                save_full_corpus.parse_corpus(mutation)

    def test_tile_fixture_is_pinned_and_mutation_rejected(self):
        fixture, path = save_full_corpus.load_tile_fixture(ROOT, "chest")
        audit = json.loads(AUDIT.read_text())
        self.assertEqual(audit["tile_entity_fixtures"]["tile-entity"]["fixture_sha256"],
                         save_full_corpus.sha256_file(path))
        with tempfile.TemporaryDirectory() as local:
            broken = Path(local) / "tile-entity"
            broken.mkdir()
            data = json.loads(path.read_text())
            data["block"]["id"] = 1
            (broken / "chest.json").write_text(json.dumps(data))
            with self.assertRaises(save_full_corpus.SaveError):
                save_full_corpus.load_tile_fixture(local, "chest")


class SaveFullNbtTests(unittest.TestCase):
    def test_nbt_parser_rejects_truncated_and_trailing(self):
        raw = chunk_nbt()
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.nbt_root(raw[:-1])
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.nbt_root(raw + b"\x00")

    def test_encode_roundtrips_and_list_of_compounds(self):
        raw = chunk_nbt(entities=[{b"id": (8, b"Sheep"), b"Health": (2, 10)}])
        kind, name, fields = save_corpus.nbt_root(raw)
        self.assertEqual(save_full_corpus.encode_tag((kind, fields)), raw)
        # A list element carries only its payload, not type/name.
        self.assertEqual(save_full_corpus.encode_tag((9, (10, [{b"a": (3, 1)}])))[-9:],
                         b"\x03\x00\x01a\x00\x00\x00\x01\x00")

    def test_read_level_dat_exact_roundtrips(self):
        with tempfile.TemporaryDirectory() as local:
            path = Path(local) / "level.dat"
            root = (10, {b"Data": (10, {b"Time": (4, 7), b"LevelName": (8, b"New World"),
                                     b"Player": (10, {b"Health": (2, 17)})})})
            path.write_bytes(gzip.compress(save_full_corpus.encode_tag(root)))
            raw, data = save_full_corpus.read_level_dat_exact(path)
            self.assertEqual(data[b"Time"], (4, 7))
            self.assertEqual(data[b"Player"], (10, {b"Health": (2, 17)}))
            path.write_bytes(gzip.compress(save_full_corpus.encode_tag(root)[:-1]))
            with self.assertRaises(save_corpus.SaveError):
                save_full_corpus.read_level_dat_exact(path)

    def test_level_projection_excludes_volatile_and_player(self):
        base = {b"Time": (4, 7), b"LevelName": (8, b"New World"),
                b"LastPlayed": (4, 1), b"SizeOnDisk": (4, 2), b"Player": (10, {b"x": (1, 1)})}
        expected = save_corpus.level_known_hash(base)
        changed = dict(base)
        changed[b"LastPlayed"] = (4, 99)
        changed[b"SizeOnDisk"] = (4, 100)
        changed[b"Player"] = (10, {b"x": (1, 2)})
        self.assertEqual(save_corpus.level_known_hash(changed), expected)
        changed[b"Time"] = (4, 8)
        self.assertNotEqual(save_corpus.level_known_hash(changed), expected)


class SaveFullProjectionTests(unittest.TestCase):
    def test_chunks_projection_exact_normalized_and_absent(self):
        with tempfile.TemporaryDirectory() as local:
            world = make_world(Path(local), {
                "r.0.0.mcr": make_region([
                    (0, chunk_nbt(), 111),
                    (1, chunk_nbt(entities=[{b"id": (8, b"Sheep")}]), 222),
                ])})
            digest, entries, stats = save_full_corpus.chunks_projection(world)
            self.assertEqual(stats, {"present": 2, "absent": 23, "entity_chunks": 1})
            by_chunk = {entry.split(":")[0]: entry for entry in entries}
            self.assertTrue(by_chunk["0,0"].startswith("0,0:exact:"))
            self.assertTrue(by_chunk["1,0"].startswith("1,0:normalized:"))
            self.assertIn(":e=", by_chunk["1,0"])
            # Changing a Blocks byte changes the exact entry.
            region = world / "region/r.0.0.mcr"
            records = save_corpus.region_records(region)
            kind, name, fields = save_corpus.nbt_root(records[0]["raw"])
            level = dict(fields[b"Level"][1])
            blocks = bytearray(level[b"Blocks"][1])
            blocks[0] ^= 1
            level[b"Blocks"] = (7, bytes(blocks))
            fields[b"Level"] = (10, level)
            changed = make_region([(0, save_full_corpus.encode_tag((10, fields)), 111)] +
                                  [(slot, record["raw"], 222) for slot, record in records.items() if slot])
            region.write_bytes(changed)
            self.assertNotEqual(save_full_corpus.chunks_projection(world)[0], digest)

    def test_regions_projection_ignores_timestamp_detects_payload(self):
        with tempfile.TemporaryDirectory() as local:
            world = make_world(Path(local), {
                "r.0.0.mcr": make_region([(0, chunk_nbt(), 111), (1, chunk_nbt(), 222)])})
            before, _ = save_full_corpus.regions_projection(world)
            timestamped = save_full_run.save_review_timestamp(world / "region/r.0.0.mcr", 0)
            self.assertEqual(save_full_corpus.regions_projection(world)[0], before)
            self.assertTrue(timestamped.is_file())
            neighbor = save_full_run.save_review_neighbor(world / "region/r.0.0.mcr", 0)
            (world / "region/r.0.0.mcr").write_bytes(neighbor.read_bytes())
            self.assertNotEqual(save_full_corpus.regions_projection(world)[0], before)

    def test_compare_canonical_masks_reload_rust_and_detects_field_classes(self):
        native = NATIVE.read_bytes()
        rows = [line.split("\t") for line in native.decode().splitlines()]
        rust = [row[:] for row in rows]
        for row in rust:
            row[10] = "ok"
        self.assertEqual(save_full_run.compare_canonical(native, save_full_corpus.rows_text(rust))["mismatch_count"], 0)
        for index in range(1, 10):
            changed = [row[:] for row in rows]
            changed[0][index] = save_full_run._mutate(changed[0][index])
            self.assertGreaterEqual(
                save_full_run.compare_canonical(native, save_full_corpus.rows_text(changed))["mismatch_count"], 1,
                msg=f"field {index}")
        changed = [row[:] for row in rows]
        changed[0][10] = "fail"
        self.assertGreaterEqual(save_full_run.compare_canonical(native, save_full_corpus.rows_text(changed))["mismatch_count"], 1)


class SaveFullProcessTests(unittest.TestCase):
    def test_wrong_jar_hash_is_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            fake = Path(local) / "client.jar"
            fake.write_bytes(b"not the pinned client")
            with self.assertRaises(save_full_corpus.SaveError):
                save_full_corpus.pinned_jar(fake)

    def test_wrong_class_pin_is_rejected_by_review(self):
        report = {"schema_version": 1, "suite": "save-full", "status": "not_implemented",
                  "reference_jar_sha256": save_full_corpus.JAR_SHA,
                  "reference_class_sha256": {"mx": "0" * 64},
                  "expected_fixture_sha256": save_full_corpus.sha256(NATIVE.read_bytes()),
                  "input_sha256": save_full_corpus.sha256(LIVE.read_bytes()),
                  "reference_output_sha256": save_full_corpus.sha256(NATIVE.read_bytes())}
        with tempfile.TemporaryDirectory() as local:
            path = Path(local) / "report.json"
            path.write_text(json.dumps(report))
            with self.assertRaises(SystemExit):
                save_full_run.verify_save_full(path, report)

    def test_timeout_is_an_error_not_a_pass(self):
        with tempfile.TemporaryDirectory() as local:
            directory = Path(local)
            report = {"processes": {}}
            with self.assertRaises(save_full_run.parity.RunError):
                save_full_run._record(ROOT, directory, report, "hang", ["sleep", "2"], 0.1)
            self.assertTrue(report["processes"]["hang"]["timeout"])

    @unittest.skipUnless(live_ready(), "local Prism world, client JAR and source manifest are required")
    def test_strict_group_is_not_implemented_without_probe(self):
        if PROBE.is_file():
            self.skipTest("Rust save_full_probe is present; not_implemented guard is not applicable")
        result = subprocess.run([sys.executable, "tools/parity/run.py", "save-full", "--strict"],
                                cwd=ROOT, capture_output=True, timeout=900)
        self.assertNotEqual(result.returncode, 0)
        output = (result.stdout + result.stderr).decode("utf-8", "replace")
        self.assertIn("not_implemented", output)


if __name__ == "__main__":
    unittest.main()
