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


CORPUS = _load("network_codec_corpus", ROOT / "tools/oracle/network_codec_corpus.py")


class NetworkCodecCorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = CORPUS.fixture_check()
        cls.inputs = {row["case"]: row for row in cls.result["input_cases"]}
        cls.native = {row["case"]: row for row in cls.result["native_rows"]}
        cls.registry = cls.result["registry"]
        cls.raw_native = (CORPUS.FIXTURES / "native.tsv").read_bytes()
        cls.raw_registry = (CORPUS.FIXTURES / "registry.tsv").read_bytes()
        cls.raw_input = (CORPUS.FIXTURES / "input.tsv").read_bytes()
        cls.raw_provenance = (CORPUS.FIXTURES / "provenance.json").read_bytes()
        cls.raw_audit = (CORPUS.FIXTURES / "audit.json").read_bytes()
        cls.provenance = json.loads(cls.raw_provenance.decode("utf-8"))
        cls.audit = json.loads(cls.raw_audit.decode("utf-8"))

    def test_pins_and_counts(self):
        self.assertEqual(CORPUS.JAR_SHA,
                         "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c")
        self.assertEqual(set(CORPUS.CLASS_HASHES), set(CORPUS.GUARD_CLASSES))
        self.assertEqual(len(CORPUS.CLASS_HASHES), 27)
        self.assertEqual(CORPUS.CLASS_HASHES["nz"],
                         "53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e")
        self.assertEqual(CORPUS.CLASS_HASHES["ki"],
                         "d9ed169665f320c80476174e0eeeb0716b837abb9b991d651e7508393256254e")
        self.assertEqual(self.result["input_sha256"],
                         "d04580fcae963df30237f6ea84151e450d2df10c585dc2e51f457f56bf6b751a")
        self.assertEqual(self.result["native_sha256"],
                         "c744230b1c5f2067e155e31ff41b831f5faf59f4cd9fd28ab1c872efa50aa88e")
        self.assertEqual(self.result["registry_sha256"],
                         "ed098325f300f36b6d7e18693809a76b675b5e036277c7500cbdc238e58f68ed")
        self.assertEqual(self.result["counts"], {
            "input_cases": 42, "codec": 33, "stream": 2, "reject": 6, "truncated": 1,
            "registry_rows": 57, "clientbound_only": 36, "serverbound_only": 7,
            "bidirectional": 14})
        self.assertEqual(self.audit["captures"], 2)
        self.assertTrue(self.audit["repeat_identical"])
        self.assertTrue(self.audit["bootstrap_stdout_suppressed"])
        self.assertTrue(self.result["repeatable"])

    def test_registry_shape_and_in_scope_packets(self):
        self.assertEqual(len(self.registry), 57)
        self.assertEqual(self.result["registry_counts"], {
            "clientbound_only": 36, "serverbound_only": 7, "bidirectional": 14})
        for packet_id, (cls, _fields, _max) in CORPUS.SCHEMAS.items():
            self.assertEqual(self.registry[packet_id]["class"], cls)
        self.assertEqual(self.registry[0x00], {"class": "lz", "clientbound": 1, "serverbound": 1})
        self.assertEqual(self.registry[0x04], {"class": "hg", "clientbound": 1, "serverbound": 0})
        self.assertEqual(self.registry[0x0E], {"class": "jv", "clientbound": 0, "serverbound": 1})
        self.assertEqual(self.registry[0x10], {"class": "ho", "clientbound": 0, "serverbound": 1})
        self.assertEqual(self.registry[0x33], {"class": "ef", "clientbound": 1, "serverbound": 0})
        self.assertEqual(self.registry[0xFF], {"class": "yr", "clientbound": 1, "serverbound": 1})
        self.assertNotIn(0x1A, self.registry)

    def test_codec_semantics_are_pinned(self):
        # eu is i16 on the wire in the pinned bytecode: 65535 -> -1, 3 bytes total.
        self.assertEqual(self.native["eu-health-truncate"]["bytes"], "08ffff")
        self.assertEqual(self.native["eu-health-truncate"]["fields_out"], "a=i16:-1")
        self.assertEqual(
            self.native["s-equipment-truncate"]["fields_out"],
            "a=i32:-1;b=i16:9029;c=i16:-1;d=i16:32767")
        self.assertEqual(self.native["ho-hotbar-slot-truncate"]["fields_out"], "a=i16:-1")
        self.assertEqual(
            self.native["jv-mine-block-truncate"]["fields_out"],
            "e=u8:255;a=i32:-100;b=u8:0;c=i32:200;d=u8:255")
        self.assertEqual(
            self.native["tv-set-block-truncate"]["fields_out"],
            "a=i32:-1;b=u8:255;c=i32:-64;d=u8:0;e=u8:255")
        self.assertEqual(self.native["mn-close-container-truncate"]["fields_out"], "a=i8:44")
        self.assertEqual(
            self.native["vh-player-rotation-nan"]["fields_out"],
            "e=f32:7fc00000;f=f32:80000000;g=bool8:1")
        surrogate = self.native["pe-chat-sent-surrogates"]
        self.assertEqual(surrogate["fields_in"], surrogate["fields_out"])
        self.assertIn("a=str16:0041d83dde00d8000042", surrogate["fields_out"])
        self.assertEqual(self.native["mp-prelogin-empty"]["fields_out"], "a=str16:-")
        self.assertEqual(self.native["lz-keepalive"]["bytes"], "00")

    def test_chunk_and_multi_block_semantics(self):
        tiny = self.native["ef-chunk-tiny"]["fields_out"]
        self.assertIn("g=bytes:0102", tiny)
        short = self.native["ef-chunk-short-inflate"]["fields_out"]
        self.assertIn("g=bytes:68656c6c6f" + "00" * 15, short)  # hello + zero padding
        maximum = self.native["ef-chunk-max"]
        self.assertIn("h=i32:372", maximum["fields_out"])
        self.assertIn("d=u8:16;e=u8:16;f=u8:16", maximum["fields_out"])
        g_hex = maximum["fields_out"].split("g=bytes:", 1)[1]
        self.assertEqual(len(g_hex), 10240 * 2)
        self.assertTrue(g_hex.startswith("000102030405060708090a0b"))
        self.assertEqual(self.native["wu-multiple-blocks-empty"]["fields_out"],
                         "a=i32:0;b=i32:0;f=u16:0;c=i16s:-;d=bytes:-;e=bytes:-")

    def test_stream_rows_concatenate_codec_bytes(self):
        for case, refs in (("stream-clientbound", ("hg-time", "rc-spawn-position",
                                                    "se-chunk-visibility")),
                           ("stream-serverbound", ("mp-prelogin", "af-player-position",
                                                    "jv-mine-block"))):
            row = self.native[case]
            self.assertEqual(row["status"], "ok")
            self.assertEqual(row["id"], "|".join(self.inputs[r]["packet"] for r in refs))
            joined = "".join(self.native[r]["bytes"] for r in refs)
            self.assertEqual(row["bytes"], joined)  # no length-prefix between packets
            self.assertEqual(len(row["fields_out"].split("|")), 3)
            for segment, ref in zip(row["fields_out"].split("|"), refs):
                self.assertTrue(segment.startswith(self.inputs[ref]["packet"] + ":"))
                self.assertEqual(segment.split(":", 1)[1], self.native[ref]["fields_out"])

    def test_reject_is_error_and_truncated_is_null(self):
        for case in ("reject-wrong-side-hg", "reject-wrong-side-ho", "reject-unknown-id-1a",
                     "reject-string-over-max", "reject-string-negative", "reject-bad-zlib-ef"):
            self.assertEqual(self.native[case]["status"], "error:IOException", case)
            self.assertEqual(self.native[case]["fields_out"], "-")
        self.assertEqual(self.native["truncated-pe-payload"]["status"], "ok:null")
        self.assertNotIn(b"Reached end of stream", self.raw_native)
        self.assertNotIn(b"Reached end of stream", self.raw_registry)

    def test_wrong_jar_and_class_hash_are_rejected(self):
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(provenance_override=self.raw_provenance.replace(
                CORPUS.JAR_SHA.encode("ascii"), b"0" * 64, 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(provenance_override=self.raw_provenance.replace(
                CORPUS.CLASS_HASHES["nz"].encode("ascii"), b"1" * 64, 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(audit_override=self.raw_audit.replace(
                CORPUS.JAR_SHA.encode("ascii"), b"0" * 64, 1))

    def test_missing_extra_and_reordered_rows_are_rejected(self):
        lines = self.raw_native.decode("ascii").splitlines()
        missing = ("\n".join(lines[:-1]) + "\n").encode("ascii")
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=missing)
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=self.raw_native + lines[1].encode("ascii") + b"\n")
        swapped = lines[:]
        swapped[1], swapped[2] = swapped[2], swapped[1]
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=("\n".join(swapped) + "\n").encode("ascii"))
        registry_lines = self.raw_registry.decode("ascii").splitlines()
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(registry_override=(
                "\n".join(registry_lines[:-1]) + "\n").encode("ascii"))
        swapped_registry = registry_lines[:]
        swapped_registry[1], swapped_registry[2] = swapped_registry[2], swapped_registry[1]
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(registry_override=(
                "\n".join(swapped_registry) + "\n").encode("ascii"))

    def test_single_field_mutations_are_rejected(self):
        # Validly shaped value changes are caught by transform and hash pins.
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=self.raw_native.replace(
                b"eu-health-truncate\tok\t08\tclientbound\t08ffff\ta=i16:65535\ta=i16:-1",
                b"eu-health-truncate\tok\t08\tclientbound\t08ffff\ta=i16:65535\ta=i16:0", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=self.raw_native.replace(
                b"eu-health\tok\t08\tclientbound\t080014", b"eu-health\tok\t08\tclientbound\t080015", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(native_override=self.raw_native.replace(
                b"truncated-pe-payload\tok:null", b"truncated-pe-payload\terror:IOException", 1))
        with self.assertRaises(ValueError):
            CORPUS.fixture_check(input_override=self.raw_input.replace(
                b"a=i16:65535", b"a=i16:65534", 1))

    def test_limits_are_enforced_by_the_parser(self):
        with self.assertRaises(ValueError):
            CORPUS.parse_input(self.raw_input.replace(
                b"d=u8:16;e=u8:16;f=u8:16", b"d=u8:17;e=u8:16;f=u8:16", 1), self.registry)
        with self.assertRaises(ValueError):
            CORPUS.parse_input(self.raw_input.replace(
                b"f=u16:3;c=i16s:1,-2,300", b"f=u16:9;c=i16s:1,-2,300", 1), self.registry)
        with self.assertRaises(ValueError):
            CORPUS.parse_input(self.raw_input.replace(
                b"b=str16:00530074006500760065", b"b=str16:" + b"0041" * 17, 1), self.registry)

    def test_provenance_binds_javap_runtime_and_discrepancy(self):
        self.assertEqual(set(self.provenance["javap_signatures"]), set(CORPUS.GUARD_CLASSES))
        ki_sig = self.provenance["javap_signatures"]["ki"]
        for needle in ("public static ki a(int)",
                       "public static ki a(java.io.DataInputStream, boolean)",
                       "public static void a(ki, java.io.DataOutputStream)",
                       "private static java.util.Set c;",
                       "private static java.util.Set d;"):
            self.assertIn(needle, ki_sig)
        self.assertTrue(self.provenance["java_runtime"]["java"])
        self.assertTrue(self.provenance["java_runtime"]["javac"])
        self.assertEqual(len(self.provenance["discrepancies"]), 1)
        self.assertIn("0x08 eu", self.provenance["discrepancies"][0])
        self.assertIn("i16", self.provenance["discrepancies"][0])
        self.assertEqual(self.provenance["packet_classes"]["33"], "ef")
        self.assertEqual(self.audit["counts"], self.result["counts"])

    def test_oracle_uses_only_native_construction_and_suppresses_stdout(self):
        source = CORPUS.ORACLE.read_text(encoding="utf-8")
        for needle in ("ki.a(id)", "ki.a(packet, out)", "ki.a(in, sideBoolean",
                       "System.setOut(new PrintStream(new ByteArrayOutputStream()))",
                       '"c"', '"d"', CORPUS.JAR_SHA):
            self.assertIn(needle, source)
        for forbidden in ("new lz(", "new nz(", "new ef(", ".newInstance("):
            self.assertNotIn(forbidden, source)
        self.assertNotIn("Reached end of stream", source)

    def test_crate_wiring_and_manifest(self):
        # The C01 skeleton guard ("no implementation before A01") was retired
        # after NET-001-A01 landed the real registry, codec and packet types;
        # the module wiring and manifest pins still have to hold.
        crate = ROOT / "crates/beta-protocol"
        lib = (crate / "src/lib.rs").read_text(encoding="utf-8")
        for module in ("codec", "connection", "packet", "registry"):
            self.assertIn("pub mod %s;" % module, lib)
        manifest = (crate / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn("flate2.workspace = true", manifest)
        root_manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn('"crates/beta-protocol"', root_manifest)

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
                 os.pathsep.join((str(classes), str(jar))), "NetworkCodecOracle",
                 "registry", str(wrong_jar)],
                capture_output=True, timeout=120)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"SHA-256 mismatch", result.stderr)


if __name__ == "__main__":
    unittest.main()
