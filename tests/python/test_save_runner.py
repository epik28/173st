"""SAVE-001 guard tests: pins, corpus, canonical projections and strict exit codes."""
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zlib

from tools.parity import save_review, save_run
from tools.oracle import save_corpus

ROOT = save_run.ROOT
LIVE = ROOT / save_corpus.LIVE
NATIVE = ROOT / save_corpus.NATIVE
AUDIT = ROOT / save_corpus.AUDIT
JAR = ROOT / "config/local.toml"
PROBE = ROOT / "crates/beta-viewer/examples/save_probe.rs"


def live_ready():
    if not JAR.is_file() or not (ROOT / "artifacts/user-world-postplay.sha256").is_file():
        return False
    try:
        _, _ = save_corpus.source_manifest(ROOT)
        save_corpus.pinned_jar(ROOT / save_corpus.configuration(ROOT)["client_jar"])
    except (save_corpus.SaveError, OSError, KeyError):
        return False
    return True


def chunk_nbt():
    level = {b"LastUpdate": (4, 1437), b"Blocks": (7, bytes(32768))}
    return save_review.encode_tag((10, {b"Level": (10, level)}))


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


class SaveFixtureTests(unittest.TestCase):
    def test_fixture_pins_match_committed_files(self):
        audit = json.loads(AUDIT.read_text())
        native = NATIVE.read_bytes()
        self.assertEqual(audit["jar_sha256"], save_corpus.JAR_SHA)
        self.assertEqual(audit["native_rows_sha256"], save_corpus.sha256(native))
        self.assertEqual(audit["corpus_sha256"], save_corpus.sha256(LIVE.read_bytes()))
        self.assertEqual(len(native.splitlines()), 3)
        for line in native.decode().splitlines():
            self.assertEqual(len(line.split("\t")), len(save_corpus.CANON_FIELDS))

    def test_class_hashes_match_configured_jar(self):
        if not live_ready():
            self.skipTest("local JAR is not configured")
        jar = save_corpus.pinned_jar(ROOT / save_corpus.configuration(ROOT)["client_jar"])
        audit = json.loads(AUDIT.read_text())
        self.assertEqual(save_corpus.class_hashes(jar), audit["class_sha256"])
        self.assertEqual(len(audit["class_sha256"]), 18)

    def test_corpus_shape(self):
        cases = save_corpus.parse_corpus(LIVE.read_bytes())
        self.assertEqual([case["id"] for case in cases],
                         ["save-block-01", "save-player-01", "save-both-01"])
        self.assertEqual(cases[2]["edit"]["old_id"], 1)
        self.assertEqual(cases[2]["player"]["inventory"], [(0, 1, 5, 0), (35, 17, 2, 3)])
        self.assertEqual(cases[1]["player"]["pos"][1], 66.62000000476837)

    def test_corpus_rejects_missing_extra_reordered_and_duplicate_rows(self):
        lines = [line for line in LIVE.read_text().splitlines() if not line.startswith("#")]
        players = [line for line in lines if "\tplayer\t" in line]
        for name, table in (("missing", [line for line in lines if line not in players]),
                            ("reordered", [lines[0], lines[2], lines[1], lines[3]])):
            with self.assertRaises(save_corpus.SaveError, msg=name):
                save_corpus.parse_corpus("\n".join(table) + "\n")
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.parse_corpus("\n".join(lines + [lines[0]]) + "\n")
        duplicate = lines[:]
        duplicate.insert(1, lines[1])
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.parse_corpus("\n".join(duplicate) + "\n")
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.parse_corpus(LIVE.read_text().replace("\t0:1:5:0", "\t0:1:5:00"))


class SaveCanonicalTests(unittest.TestCase):
    def test_nbt_parser_rejects_truncated_and_trailing(self):
        raw = chunk_nbt()
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.nbt_root(raw[:-1])
        with self.assertRaises(save_corpus.SaveError):
            save_corpus.nbt_root(raw + b"\x00")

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

    def test_player_projection_raw_bits_and_slots(self):
        pos = [(6, (0x4050a7ae14800000).to_bytes(8, "big")),
               (6, (0x4050a7ae14800000).to_bytes(8, "big")),
               (6, (0).to_bytes(8, "big"))]
        inventory = [(1, 0), (2, 1), (1, 5), (2, 0)]
        player = {b"Pos": (9, (6, [tag[1] for tag in pos])), b"Health": (2, 17),
                  b"Air": (2, 321), b"Fire": (2, -80),
                  b"Inventory": (9, (10, [dict(zip((b"Slot", b"id", b"Count", b"Damage"), inventory))]))}
        expected, _ = save_corpus.player_supported_hash(player)
        unchanged = dict(player)
        unchanged[b"Unknown"] = (3, 42)
        self.assertEqual(save_corpus.player_supported_hash(unchanged)[0], expected)
        changed = dict(player)
        changed[b"Pos"] = (9, (6, [(0x4050a7ae14800001).to_bytes(8, "big")] + [tag[1] for tag in pos[1:]]))
        self.assertNotEqual(save_corpus.player_supported_hash(changed)[0], expected)
        changed = dict(player)
        item = dict(zip((b"Slot", b"id", b"Count", b"Damage"), inventory))
        item[b"Count"] = (1, 6)
        changed[b"Inventory"] = (9, (10, [item]))
        self.assertNotEqual(save_corpus.player_supported_hash(changed)[0], expected)

    def test_region_projection_timestamp_ignored_payload_detected(self):
        with tempfile.TemporaryDirectory() as local:
            region = Path(local) / "r.0.0.mcr"
            region.write_bytes(make_region([(0, chunk_nbt(), 111), (1, chunk_nbt(), 222)]))
            before = save_corpus.region_projection(region)
            timestamped = save_review.mutate_region_timestamp(region, 0)
            after = save_corpus.region_projection(timestamped)
            self.assertEqual(after["target_nbt_sha256"], before["target_nbt_sha256"])
            self.assertEqual(after["other_slots_sha256"], before["other_slots_sha256"])
            neighbor = save_review.mutate_region_neighbor(region, 0)
            self.assertNotEqual(save_corpus.region_projection(neighbor)["other_slots_sha256"],
                                before["other_slots_sha256"])
            # A single Blocks byte in the target record changes the exact Level hash.
            records = save_corpus.region_records(region)
            kind, name, fields = save_corpus.nbt_root(records[0]["raw"])
            level = dict(fields[b"Level"][1])
            blocks = bytearray(level[b"Blocks"][1])
            blocks[0] ^= 1
            level[b"Blocks"] = (7, bytes(blocks))
            fields[b"Level"] = (10, level)
            changed_raw = save_review.encode_tag((10, fields))
            self.assertNotEqual(save_corpus.level_tag_bytes(
                save_review.encode_tag((10, {b"Level": (10, level)})))[0],
                save_corpus.level_tag_bytes(records[0]["raw"])[0])

    def test_compare_canonical_masks_reload_rust_and_detects_field_classes(self):
        native = NATIVE.read_bytes()
        rows = [line.split("\t") for line in native.decode().splitlines()]
        rust = [row[:] for row in rows]
        for row in rust:
            row[9] = "ok"
        self.assertEqual(save_run.compare_canonical(native, save_review.rows_text(rust))["mismatch_count"], 0)
        for index in (1, 2, 3, 5, 6):
            changed = [row[:] for row in rows]
            changed[0][index] = changed[0][index][:-1] + ("0" if changed[0][index][-1] != "0" else "1")
            self.assertGreaterEqual(
                save_run.compare_canonical(native, save_review.rows_text(changed))["mismatch_count"], 1,
                msg=f"field {index}")
        changed = [row[:] for row in rows]
        changed[0][8] = "fail"
        self.assertGreaterEqual(save_run.compare_canonical(native, save_review.rows_text(changed))["mismatch_count"], 1)


class SaveProcessTests(unittest.TestCase):
    def test_wrong_jar_hash_is_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            fake = Path(local) / "client.jar"
            fake.write_bytes(b"not the pinned client")
            with self.assertRaises(save_corpus.SaveError):
                save_corpus.pinned_jar(fake)

    def test_wrong_class_pin_is_rejected_by_review(self):
        report = {"schema_version": 1, "suite": "save", "status": "not_implemented",
                  "reference_jar_sha256": save_corpus.JAR_SHA,
                  "reference_class_sha256": {"mx": "0" * 64},
                  "expected_fixture_sha256": save_corpus.sha256(NATIVE.read_bytes()),
                  "input_sha256": save_corpus.sha256(LIVE.read_bytes()),
                  "reference_output_sha256": save_corpus.sha256(NATIVE.read_bytes())}
        with tempfile.TemporaryDirectory() as local:
            path = Path(local) / "report.json"
            path.write_text(json.dumps(report))
            with self.assertRaises(SystemExit):
                save_review.verify_save(path, report)

    def test_timeout_is_an_error_not_a_pass(self):
        with tempfile.TemporaryDirectory() as local:
            directory = Path(local)
            report = {"processes": {}}
            with self.assertRaises(save_run.parity.RunError):
                save_run._record(ROOT, directory, report, "hang", ["sleep", "2"], 0.1)
            self.assertTrue(report["processes"]["hang"]["timeout"])

    @unittest.skipUnless(live_ready(), "local Prism world, client JAR and source manifest are required")
    def test_strict_group_is_not_implemented_without_probe(self):
        if PROBE.is_file():
            self.skipTest("Rust save_probe is present; not_implemented guard is not applicable")
        result = subprocess.run([sys.executable, "tools/parity/run.py", "save", "--strict"],
                                cwd=ROOT, capture_output=True, timeout=300)
        self.assertNotEqual(result.returncode, 0)
        output = (result.stdout + result.stderr).decode("utf-8", "replace")
        self.assertIn("not_implemented", output)


if __name__ == "__main__":
    unittest.main()
