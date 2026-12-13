"""Integrity and guard tests for the native death/respawn corpus (SURVIVAL-001-C02)."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import types
from unittest import mock
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/oracle/death_respawn_corpus.py"
spec = importlib.util.spec_from_file_location("death_respawn_corpus", SCRIPT)
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


def fake_result(stdout, stderr):
    return types.SimpleNamespace(returncode=0, stdout=stdout, stderr=stderr)


class DeathRespawnCorpusTests(unittest.TestCase):
    def setUp(self):
        self.native = (corpus.FIXTURE / "native.tsv").read_bytes()
        self.input = (corpus.FIXTURE / "input.tsv").read_bytes()
        self.manifest = json.loads((corpus.FIXTURE / "audit.json").read_text())
        self.provenance = (corpus.FIXTURE / "provenance.md").read_bytes()

    def fake_captures(self, native=None, stderr=None):
        native = self.native if native is None else native
        audit = corpus.audit_bytes(self.manifest["native_audit"]) if stderr is None else stderr
        return (fake_result(native, audit), fake_result(native, audit))

    def test_pins_match_committed_files(self):
        self.assertEqual(sha(corpus.JAR), corpus.JAR_SHA)
        self.assertEqual(checksum(self.input), corpus.INPUT_SHA256)
        self.assertEqual(self.manifest["native_tsv_sha256"], checksum(self.native))
        self.assertEqual(self.manifest["oracle_source_sha256"], sha(corpus.SOURCE))
        self.assertEqual(self.manifest["class_sha256"], corpus.class_hashes(corpus.JAR))
        self.assertEqual(len(self.manifest["class_sha256"]), len(corpus.CLASS_NAMES))
        self.assertEqual(corpus.provenance(self.manifest), self.provenance)
        self.assertEqual(self.manifest["jvm_runs"], 2)
        self.assertIs(self.manifest["outputs_identical"], True)
        self.assertEqual(self.manifest["case_count"], 30)
        self.assertEqual(self.manifest["state_rows"], 30)
        self.assertEqual(self.manifest["event_rows"], 549)
        self.assertEqual(self.manifest["invocation_counts"]["respawn_calls"], 7)
        self.assertEqual(self.manifest["invocation_counts"]["progress_calls"],
                         corpus.RESPAWN_LOAD_CELLS * 7)

    def test_case_count_shape_and_order(self):
        cases = corpus.parse_input(self.input)
        self.assertEqual(tuple(case.id for case in cases), tuple(row[0] for row in corpus.CASES))
        self.assertEqual(tuple(case.scenario for case in cases), tuple(row[1] for row in corpus.CASES))
        by_id = {case.id: case for case in cases}
        self.assertEqual(by_id["dmg_plain_1"].armor, (None, None, None, None))
        self.assertEqual(by_id["dmg_armor_full"].armor[0], (306, 1, 0))
        self.assertEqual(len(by_id["drop_inventory"].main), 3)
        self.assertEqual(by_id["drop_inventory"].main[2], (35, 4, 64, 0))
        self.assertEqual(by_id["respawn_bed_valid"].bed, (4, 64, 4))
        parsed = corpus.parse_native(self.native, cases)
        self.assertEqual(len(parsed), 30)
        self.assertEqual(tuple(parsed), tuple(case.id for case in cases))

        def kinds(case_id):
            return [kind for kind, _ in parsed[case_id]]

        self.assertIn("ch", [values["screen"] for kind, values in parsed["screen_dead"] if kind == "state"])
        self.assertEqual([values["screen"] for kind, values in parsed["screen_alive"] if kind == "state"], ["null"])
        bed_valid = [values for kind, values in parsed["respawn_bed_valid"] if kind in ("bed_set", "pos_set")]
        self.assertEqual([values["bed"] for values in bed_valid if "bed" in values], [(4, 64, 4)])
        self.assertIn("player_message", kinds("respawn_bed_invalid"))
        self.assertNotIn("bed_query", kinds("respawn_keep_bed"))
        self.assertIn("bed_query", kinds("respawn_bed_valid"))
        self.assertEqual(kinds("timers_death_0_22").count("world_particle"), 40)
        self.assertEqual(kinds("dmg_cooldown_reject").count("armor_begin"), 0)
        self.assertEqual([values["result"] for kind, values in parsed["dmg_cooldown_reject"] if kind == "state"], ["0"])
        armor = [values for kind, values in parsed["dmg_armor_full"] if kind == "armor_begin"][0]
        self.assertEqual(armor["points"], 20)
        self.assertIn("death_begin", kinds("dmg_lethal"))
        self.assertEqual([values["Y"] for kind, values in parsed["dmg_negative"] if kind == "state"], [13])
        lethal_ticks = [values for kind, values in parsed["dmg_lethal_ticks"] if kind == "state"][0]
        self.assertEqual((lethal_ticks["ad"], lethal_ticks["be"]), (22, 1))

    def test_malformed_rows_and_headers_are_rejected(self):
        cases = corpus.parse_input(self.input)
        rows = self.native.decode("ascii").splitlines()
        with self.assertRaisesRegex(corpus.DeathRespawnError, "extra records|end before state"):
            corpus.parse_native(("\n".join(rows[:-1]) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.DeathRespawnError, "extra records"):
            corpus.parse_native((self.native.decode("ascii") + rows[2] + "\n").encode("ascii"), cases)
        swapped = rows[:]
        swapped[2], swapped[3] = swapped[3], swapped[2]
        with self.assertRaisesRegex(corpus.DeathRespawnError, "sequence mismatch|order mismatch"):
            corpus.parse_native(("\n".join(swapped) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.DeathRespawnError, "prefix|header mismatch"):
            corpus.parse_native(self.native.replace(b"payload", b"payloa", 1), cases)
        broken = rows[:]
        broken[2] = broken[2].replace("\t", ";bad\t", 1)
        with self.assertRaises(corpus.DeathRespawnError):
            corpus.parse_native(("\n".join(broken) + "\n").encode("ascii"), cases)
        with self.assertRaisesRegex(corpus.DeathRespawnError, "noncanonical"):
            corpus.parse_input(self.input.replace(b"\t20\t20\t0\t", b"\t020\t20\t0\t", 1))
        with self.assertRaisesRegex(corpus.DeathRespawnError, "bed respawn fields"):
            corpus.parse_input(self.input.replace(b"screen_alive\tscreen\t20\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t0\t0\t0\t-\t0",
                                                  b"screen_alive\tscreen\t20\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t0\t0\t0\t4,64,4\t1"))
        with self.assertRaisesRegex(corpus.DeathRespawnError, "button respawn is fixed"):
            corpus.parse_input(self.input.replace(b"button_respawn\tbutton\t0\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t0\t0\t0\t4,64,4\t1",
                                                  b"button_respawn\tbutton\t0\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t0\t1\t0\t4,64,4\t1"))

    def test_wrong_jar_and_failed_process_are_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / "wrong.jar"
            wrong.write_bytes(b"not the pinned client jar")
            with self.assertRaisesRegex(corpus.DeathRespawnError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(wrong)
        failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"oracle exploded")
        with self.assertRaisesRegex(corpus.DeathRespawnError, "failed"):
            corpus._require_clean(failed, "native")
        javac_failed = types.SimpleNamespace(returncode=1, stdout=b"", stderr=b"bad javac")
        with tempfile.TemporaryDirectory() as local, \
                mock.patch.object(corpus.subprocess, "run", return_value=javac_failed):
            with self.assertRaisesRegex(corpus.DeathRespawnError, "javac failed"):
                corpus.compile_oracle(corpus.JAR, Path(local) / "classes")

    def test_changed_class_hash_and_wrong_jar_java_guard(self):
        with tempfile.TemporaryDirectory() as local:
            altered = Path(local) / "altered.jar"
            with zipfile.ZipFile(corpus.JAR) as source, zipfile.ZipFile(altered, "w") as target:
                for item in source.infolist():
                    data = source.read(item.filename)
                    if item.filename == "ls.class":
                        data += b"\x00"
                    target.writestr(item, data)
            self.assertNotEqual(corpus.class_hashes(altered)["ls"], corpus.class_hashes(corpus.JAR)["ls"])
            with self.assertRaisesRegex(corpus.DeathRespawnError, "wrong or missing pinned client JAR"):
                corpus.pinned_jar(altered)
            classes = Path(local) / "classes"
            build = subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                                    "-cp", str(corpus.JAR), "-d", str(classes), str(corpus.SOURCE)],
                                   capture_output=True, timeout=120)
            self.assertEqual(build.returncode, 0, build.stderr.decode("utf-8", "replace"))
            stub = subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-encoding", "UTF-8",
                                   "-d", str(classes), str(corpus.STUB)], capture_output=True, timeout=120)
            self.assertEqual(stub.returncode, 0, stub.stderr.decode("utf-8", "replace"))
            run = subprocess.run(["java", "-cp", str(classes) + os.pathsep + str(corpus.JAR),
                                  "DeathRespawnOracle", str(altered)], input=self.input,
                                 capture_output=True, timeout=120)
            self.assertNotEqual(run.returncode, 0)
            self.assertTrue(run.stderr)

    def test_live_mutations_fail_exact_compare(self):
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures()):
            corpus.compare_live()
        rows = self.native.decode("ascii").splitlines()
        first = rows[2].split("\t")
        first[3] = first[3].split("=")[0] + "=0"
        mutated_native = ("\n".join([rows[0], rows[1], "\t".join(first)] + rows[3:]) + "\n").encode("ascii")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures(native=mutated_native)):
            with self.assertRaisesRegex(corpus.DeathRespawnError, "differs from fixture"):
                corpus.compare_live()
        bad_audit = corpus.audit_bytes(self.manifest["native_audit"]).replace(
            b"damage_calls=", b"damage_calls=9")
        with mock.patch.object(corpus, "live_capture", return_value=self.fake_captures(stderr=bad_audit)):
            with self.assertRaises(corpus.DeathRespawnError):
                corpus.compare_live()

    def test_strict_runner_is_not_implemented_without_rust_probe(self):
        if (ROOT / "crates/beta-core/examples/death_probe.rs").is_file():
            self.skipTest("Rust death_probe is present; not_implemented guard is not applicable")
        result = subprocess.run(
            [sys.executable, "tools/parity/run.py", "death-respawn", "--strict"],
            cwd=ROOT, capture_output=True, timeout=600)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not_implemented", (result.stdout + result.stderr).decode("utf-8", "replace"))


if __name__ == "__main__":
    unittest.main()
