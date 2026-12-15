import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CORPUS = _load("network_server_corpus", ROOT / "tools/oracle/network_server_corpus.py")


class NetworkServerCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = CORPUS.fixture_check()
        cls.dispatch = {row["id"]: row for row in cls.result["dispatch_rows"]}
        cls.loopback = cls.result["loopback_rows"]
        cls.chunk = {row["case"]: row for row in cls.result["chunk_rows"]}
        cls.raw_dispatch = (CORPUS.FIXTURES / "dispatch.tsv").read_bytes()
        cls.raw_loopback = (CORPUS.FIXTURES / "loopback.tsv").read_bytes()
        cls.raw_chunk = (CORPUS.FIXTURES / "chunk_apply.tsv").read_bytes()
        cls.raw_provenance = (CORPUS.FIXTURES / "provenance.json").read_bytes()
        cls.raw_audit = (CORPUS.FIXTURES / "audit.json").read_bytes()
        cls.provenance = json.loads(cls.raw_provenance.decode("utf-8"))
        cls.audit = json.loads(cls.raw_audit.decode("utf-8"))

    def test_pins_and_counts(self):
        self.assertEqual(CORPUS.JAR_SHA,
                         "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
        self.assertEqual(set(CORPUS.CLASS_HASHES), set(CORPUS.GUARD_CLASSES))
        self.assertEqual(len(CORPUS.CLASS_HASHES), 73)
        self.assertEqual(CORPUS.CLASS_HASHES["mm"],
                         "f339e3a1b4a6efa9c61e176641285b6146373e531d265ebf5e097c8480afab8a")
        self.assertEqual(CORPUS.CLASS_HASHES["ef"],
                         "3bdcfb9e93b5ad39f161bf396ccde9baa1fc363a1e2eadc1ae66480ba5bb9b6f")
        self.assertEqual(self.result["dispatch_sha256"],
                         "d77de3fa2eab8464868c38ef9432d28fd714aafa2643d32a562b5c02671121c7")
        self.assertEqual(self.result["loopback_sha256"],
                         "d7090bb3e4878da604ef98909781c71d18b2045c18602296d531c8ea9a7a6719")
        self.assertEqual(self.result["chunk_apply_sha256"],
                         "b2bc861f2c8fe7c790b3d12b4378adb166c1d2c7354837b0d438cf1cdab2e7fb")
        self.assertEqual(self.result["provenance_sha256"],
                         "d7007fd6a2306b019404776ceebedb18c1a8e8eda426fd9072763ab6ce415cee")
        self.assertEqual(self.result["audit_sha256"],
                         "218cba5dcb173a3a80c9f0c5740e97ca71eeb1d9a0639ebb0496e5e2d2a05aba")
        self.assertEqual(self.result["counts"], {
            "dispatch_rows": 57, "loopback_packets": 13,
            "loopback_dispatch_rows": 11, "chunk_cases": 3,
            "chunk_se_cases": 2, "chunk_no_se_cases": 1,
            "packet_classes": 57, "guard_classes": 73})
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertTrue(self.audit["bootstrap_stdout_suppressed"])
        self.assertTrue(self.result["repeatable"])

    def test_dispatch_covers_every_registered_packet(self):
        self.assertEqual(len(self.dispatch), 57)
        self.assertEqual(sorted(self.dispatch), sorted(CORPUS.PACKET_CLASSES))
        for packet_id, cls in CORPUS.PACKET_CLASSES.items():
            self.assertEqual(self.dispatch[packet_id]["class"], cls)
        self.assertEqual(self.dispatch[0x00], {"id": 0, "class": "lz",
                                               "handler": "-", "arg_class": "-"})
        for name in ("af", "vh", "ev"):
            row = next(row for row in self.dispatch.values() if row["class"] == name)
            self.assertEqual(row["handler"], "a(ig)")
            self.assertEqual(row["arg_class"], name)
        for name in ("sv", "sb", "pz"):
            row = next(row for row in self.dispatch.values() if row["class"] == name)
            self.assertEqual(row["handler"], "a(uh)")
            self.assertEqual(row["arg_class"], name)
        handlers = {row["handler"] for row in self.dispatch.values() if row["handler"] != "-"}
        self.assertEqual(len(handlers), 50)

    def test_loopback_order_and_disconnect(self):
        sequence = [row for row in self.loopback if row["kind"] == "dispatch"]
        self.assertEqual([row["id"] for row in sequence],
                         [pid for pid in CORPUS.LOOPBACK_SEQUENCE
                          if CORPUS.PACKET_CLASSES[pid] != "lz"])
        self.assertEqual(len(sequence), 11)
        self.assertNotIn("lz", [row["arg_class"] for row in self.loopback])
        self.assertEqual([row["arg_class"] for row in sequence],
                         ["mp", "nz", "pe", "ox", "ig", "af", "vh", "ev",
                          "jv", "ho", "mn"])
        disconnect = self.loopback[-1]
        self.assertEqual(disconnect["kind"], "disconnect")
        self.assertEqual(disconnect["id"], 0x04)
        self.assertEqual(disconnect["handler"], "disconnect.genericReason")
        self.assertEqual(disconnect["arg_class"],
                         "Internal exception: java.io.IOException: Bad packet id 4")

    def test_chunk_apply_cases(self):
        self.assertEqual(list(self.chunk), ["full-column", "section-y32", "no-se"])
        full = self.chunk["full-column"]
        self.assertEqual((full["origin"], full["dim"], full["h"]),
                         ((0, 0, 0), (16, 128, 16), 81920))
        self.assertEqual(full["payload_sha256"],
                         "9773f29add553ee085563f97e3a59c13f98e05f23cf1629392a718aa340927ac")
        self.assertEqual(full["chunk"], "lm")
        self.assertEqual(full["readback"], "match")
        self.assertIn("5,64,7:226,6,2,10", full["pinned"])
        section = self.chunk["section-y32"]
        self.assertEqual((section["origin"], section["dim"], section["h"]),
                         ((0, 32, 0), (16, 16, 16), 10240))
        self.assertEqual(section["payload_sha256"],
                         "a70809f85922664be3ed3b878276979120dea070c7862ae3ebc4e36f221ca1ec")
        self.assertIn("5,37,6:80,14,2,10", section["pinned"])
        self.assertTrue(all(int(piece.split(":")[0].split(",")[1]) in range(32, 48)
                            for piece in section["pinned"].split(";")))
        lost = self.chunk["no-se"]
        self.assertFalse(lost["se"])
        self.assertEqual(lost["chunk"], "li")
        self.assertEqual(lost["readback"], "lost")
        self.assertTrue(all(piece.endswith(":0,0,0,0")
                            for piece in lost["pinned"].split(";")))
        self.assertEqual(lost["payload_sha256"],
                         "1556a12e6eadbd98cac2cf76bac669487ec2fb62a32c3f0f6e7801d0802bee39")
        self.assertNotEqual(lost["payload_sha256"], section["payload_sha256"])

    def test_wrong_jar_and_class_hash_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(provenance_override=self.raw_provenance.replace(
                CORPUS.JAR_SHA.encode("ascii"), b"0" * 64, 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(provenance_override=self.raw_provenance.replace(
                CORPUS.CLASS_HASHES["mm"].encode("ascii"), b"1" * 64, 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(audit_override=self.raw_audit.replace(
                CORPUS.JAR_SHA.encode("ascii"), b"0" * 64, 1))

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        for raw, key in ((self.raw_dispatch, "dispatch_override"),
                         (self.raw_loopback, "loopback_override"),
                         (self.raw_chunk, "chunk_override")):
            lines = raw.decode("ascii").splitlines()
            with self.assertRaises(ValueError):
                CORPUS.fixture_check(**{key: ("\n".join(lines[:-1]) + "\n").encode("ascii")})
            with self.assertRaises(ValueError):
                CORPUS.fixture_check(**{key: raw + lines[-1].encode("ascii") + b"\n"})
            swapped = lines[:]
            swapped[-2], swapped[-1] = swapped[-1], swapped[-2]
            with self.assertRaises(ValueError):
                CORPUS.fixture_check(**{key: ("\n".join(swapped) + "\n").encode("ascii")})

    def test_single_field_mutations_are_rejected(self):
        mutations = [
            (self.raw_dispatch, b"0b\taf\ta(ig)\taf", b"0b\taf\ta(af)\taf", "dispatch_override"),
            (self.raw_dispatch, b"0b\taf\ta(ig)\taf", b"0b\taf\ta(ig)\tig", "dispatch_override"),
            (self.raw_dispatch, b"00\tlz\t-\t-", b"00\tlz\ta(lz)\t-", "dispatch_override"),
            (self.raw_loopback, b"seq\t02,01,03,09,0a,0b,0c,0d,0e,10,65,00",
             b"seq\t02,01,03,09,0a,0b,0c,0d,0e,10,65,01", "loopback_override"),
            (self.raw_loopback, b"Bad packet id 4", b"Bad packet id 5", "loopback_override"),
            (self.raw_loopback, b"disconnect\t04", b"disconnect\t05", "loopback_override"),
            (self.raw_chunk, b"\t1\t0,0,0\t16,128,16\t81920\t9773f29a",
             b"\t0\t0,0,0\t16,128,16\t81920\t9773f29a", "chunk_override"),
            (self.raw_chunk, b"\t81920\t9773f29a", b"\t81919\t9773f29a", "chunk_override"),
            (self.raw_chunk, b"9773f29add553ee0", b"9773f29add553ee1", "chunk_override"),
            (self.raw_chunk, b"5,64,7:226,6,2,10", b"5,64,7:226,6,2,11", "chunk_override"),
            (self.raw_chunk, b"\tlm\tmatch\t", b"\tlm\tlost\t", "chunk_override"),
            (self.raw_chunk, b"no-se\t0\t16,0,0\t16,16,16\t10240\t1556a12e",
             b"no-se\t1\t16,0,0\t16,16,16\t10240\t1556a12e", "chunk_override"),
        ]
        for raw, old, new, key in mutations:
            self.assertIn(old, raw)
            with self.assertRaises(ValueError, msg=old):
                CORPUS.fixture_check(**{key: raw.replace(old, new, 1)})

    def test_limits_are_enforced_by_the_parser(self):
        self.assertEqual(len(self.dispatch), CORPUS.MAX_DISPATCH_ROWS)
        self.assertEqual(len(CORPUS.LOOPBACK_SEQUENCE) + 1, 13)
        self.assertLessEqual(len(CORPUS.LOOPBACK_SEQUENCE) + 1, CORPUS.MAX_LOOPBACK_PACKETS)
        self.assertEqual(sum(1 for case in CORPUS.CHUNK_CASES if case["se"]),
                         CORPUS.MAX_CHUNK_SE_CASES)
        self.assertIn("<=2", CORPUS.CHUNK_LIMIT_NOTE)
        self.assertIn("no-se", CORPUS.CHUNK_LIMIT_NOTE)

    def test_provenance_binds_javap_runtime_and_input(self):
        self.assertEqual(set(self.provenance["javap_signatures"]),
                         set(CORPUS.JAVAP_CLASSES))
        self.assertIn("public abstract boolean c();",
                      self.provenance["javap_signatures"]["ti"])
        self.assertIn("public pf(java.net.Socket, java.lang.String, ti);",
                      self.provenance["javap_signatures"]["pf"])
        self.assertTrue(self.provenance["java_runtime"]["java"])
        self.assertTrue(self.provenance["java_runtime"]["javac"])
        self.assertEqual(self.provenance["packet_classes"]["33"], "ef")
        self.assertEqual(self.provenance["modes"], ["dispatch", "loopback", "chunk"])
        self.assertEqual(self.provenance["input_sha256"],
                         CORPUS.digest(CORPUS.build_input()))
        self.assertEqual(self.audit["counts"], self.result["counts"])

    def test_oracle_uses_native_execution_and_suppresses_stdout(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for needle in ("ki.a(id)", "packet.a(recorder)", "new pf(", "extends ti",
                       "allocate.invoke(unsafe, nb.class)", "new mm(handler, 0L, 0)",
                       "handler.a(packet)", "world.c(", "world.a(cc.x >> 4, cc.z >> 4, true)",
                       "System.setOut(new PrintStream(new ByteArrayOutputStream()))",
                       CORPUS.JAR_SHA):
            self.assertIn(needle, source)
        self.assertEqual(source.count("@Override public void a("), 51)
        for forbidden in ("new lz(", "new nz(", "class lz extends", "class nz extends"):
            self.assertNotIn(forbidden, source)

    def test_crate_wiring_and_manifest(self):
        crate = ROOT / "crates/beta-protocol"
        lib = (crate / "src/lib.rs").read_text(encoding="utf-8")
        for module in ("codec", "connection", "packet", "registry", "server"):
            self.assertIn("pub mod %s;" % module, lib)
        self.assertTrue((crate / "src/server.rs").is_file())
        server = ROOT / "crates/beta-server"
        self.assertTrue((server / "Cargo.toml").is_file())
        self.assertTrue((server / "src/lib.rs").is_file())
        root_manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn('"crates/beta-server"', root_manifest)
        server_manifest = (server / "Cargo.toml").read_text(encoding="utf-8")
        dependency_lines = [line.strip() for line in server_manifest.splitlines()
                            if "=" in line and not line.strip().startswith("#")]
        self.assertFalse(any("version" in line and "workspace" not in line
                             for line in dependency_lines
                             if line.startswith(("flate2", "sha2", "bytemuck", "glam",
                                                "image", "pollster", "wgpu", "winit"))))

    def test_live_wrong_jar_is_rejected_by_oracle(self):
        if not shutil.which("javac") or not shutil.which("java"):
            self.skipTest("javac/java unavailable")
        try:
            jar = CORPUS.configured_jar()
        except (ValueError, OSError):
            self.skipTest("pinned client JAR not configured")
        with tempfile.TemporaryDirectory() as temporary:
            temp = Path(temporary)
            classes = temp / "classes"
            compiled = subprocess.run(
                ["javac", "--release", "8", "-Xlint:none", "-encoding", "UTF-8",
                 "-cp", str(jar), "-d", str(classes), str(CORPUS.ORACLE)],
                capture_output=True, timeout=120)
            self.assertEqual(compiled.returncode, 0, compiled.stderr.decode(errors="replace"))
            wrong_jar = temp / "wrong.jar"
            data = bytearray(jar.read_bytes())
            data[100] ^= 0xFF
            wrong_jar.write_bytes(bytes(data))
            result = subprocess.run(
                ["java", "-XX:-UsePerfData", "-cp",
                 os.pathsep.join((str(classes), str(jar))), "NetworkServerOracle",
                 "dispatch", str(wrong_jar)],
                capture_output=True, timeout=120)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"SHA-256 mismatch", result.stderr)


if __name__ == "__main__":
    unittest.main()
