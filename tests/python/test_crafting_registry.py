"""Integrity tests for the native crafting registry contract."""
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import types
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'tools/oracle/crafting_registry_check.py'

spec = importlib.util.spec_from_file_location('crafting_registry_check', SCRIPT)
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return checksum(Path(path).read_bytes())


class CraftingRegistryTests(unittest.TestCase):
    def test_pins_match_committed_files(self):
        manifest = json.loads(checker.FIXTURE.joinpath('audit.json').read_text())
        native = checker.FIXTURE.joinpath('native.tsv').read_bytes()
        limits = checker.FIXTURE.joinpath('limits.tsv').read_bytes()
        provenance = checker.FIXTURE.joinpath('provenance.md').read_bytes()
        self.assertEqual(sha(checker.JAR), checker.JAR_SHA)
        self.assertEqual(sha(checker.SOURCE), manifest['source_sha256']['RecipeRegistryOracle.java'])
        self.assertEqual(manifest['output_sha256'], checksum(native))
        self.assertEqual(manifest['limits_output_sha256'], checksum(limits))
        self.assertEqual(manifest['capture_output_sha256'], [checksum(native), checksum(native)])
        self.assertEqual(len(manifest['class_sha256']), len(checker.CLASS_NAMES))
        self.assertEqual(manifest['class_sha256'], checker.class_hashes(checker.JAR))
        self.assertEqual(provenance, checker.provenance(manifest))

    def test_fixture_shape_and_native_semantics(self):
        native = checker.FIXTURE.joinpath('native.tsv').read_bytes()
        limits = checker.FIXTURE.joinpath('limits.tsv').read_bytes()
        rows = checker.parse_native(native)
        self.assertEqual(len(rows), 151)
        counts = checker.summarize(rows)
        self.assertEqual(counts['class_counts'], {'is': 120, 'tt': 31})
        self.assertEqual(counts['distinct_item_ids'], 143)
        self.assertEqual([row[0] for row in rows], list(range(151)))
        for index, kind, width, height, ingredients, result in rows:
            if kind == 'is':
                self.assertEqual(len(ingredients), width * height)
            else:
                self.assertEqual((width, height), (0, 0))
                self.assertTrue(ingredients)
            self.assertGreater(result[0], 0)
            self.assertGreaterEqual(result[1], 1)
            self.assertGreaterEqual(result[2], 0)
        wildcards = [stack for row in rows for stack in row[4]
                     if stack is not None and stack[2] == -1]
        self.assertTrue(wildcards)
        preserved_counts = [stack for row in rows for stack in row[4]
                            if stack is not None and stack[1] != 1]
        self.assertTrue(preserved_counts)
        parsed_limits = checker.parse_limits(limits, rows)
        self.assertEqual(len(parsed_limits), 143)
        self.assertTrue(all(count >= 1 and damage >= 0
                            for count, damage in parsed_limits.values()))

    def test_malformed_rows_and_headers_are_rejected(self):
        native = checker.FIXTURE.joinpath('native.tsv').read_text(encoding='ascii')
        with self.assertRaisesRegex(ValueError, 'exactly 151'):
            checker.parse_native(('\n'.join(native.splitlines()[:-1]) + '\n').encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'exactly 151'):
            checker.parse_native((native + native.splitlines()[12] + '\n').encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'index must be ordered exactly once'):
            lines = native.splitlines()
            lines[12], lines[13] = lines[13], lines[12]
            checker.parse_native(('\n'.join(lines) + '\n').encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'eight tab-separated fields'):
            checker.parse_native(native.replace('\t270\t1\t0\n', '\t270\t1\n', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'unknown recipe kind'):
            checker.parse_native(native.replace('\tis\t', '\tzz\t', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'width\\*height'):
            checker.parse_native(native.replace('\tis\t3\t3\t', '\tis\t3\t2\t', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'non-canonical decimal'):
            checker.parse_native(native.replace('\t270\t1\t0\n', '\t270\t01\t0\n', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'native stack fields out of domain'):
            checker.parse_native(native.replace('5:1:-1', '5:1:-2', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'cannot be a wildcard'):
            checker.parse_native(native.replace('\t270\t1\t0\n', '\t270\t1\t-1\n', 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'header or JAR hash mismatch'):
            checker.parse_native(native.replace(checker.JAR_SHA, '0' * 64, 1).encode('ascii'))
        with self.assertRaisesRegex(ValueError, 'malformed or reordered'):
            lines = native.splitlines()
            lines[1], lines[2] = lines[2], lines[1]
            checker.parse_native(('\n'.join(lines) + '\n').encode('ascii'))

    def test_wrong_jar_and_failed_process_are_rejected(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / 'wrong.jar'
            wrong.write_bytes(b'not the pinned client jar')
            with self.assertRaisesRegex(ValueError, 'wrong or missing pinned client JAR'):
                checker.pinned_jar(wrong)
        with tempfile.TemporaryDirectory() as local:
            compiled = types.SimpleNamespace(returncode=0, stdout=b'', stderr=b'')
            failed = types.SimpleNamespace(returncode=1, stdout=b'', stderr=b'oracle exploded')
            with mock.patch.object(checker.subprocess, 'run', side_effect=[compiled, failed]):
                with self.assertRaisesRegex(ValueError, 'native oracle failed'):
                    checker.capture(checker.JAR, Path(local))

    def test_write_flag_is_explicit_and_recaptures_from_java_only(self):
        native = checker.FIXTURE.joinpath('native.tsv').read_bytes()
        limits_bytes = checker.FIXTURE.joinpath('limits.tsv').read_bytes()
        rows = checker.parse_native(native)
        expected = checker.expected_audit(checker.JAR, checker.class_hashes(checker.JAR), rows)
        stderr = b''.join(
            f'AUDIT {key} {value}\n'.encode('ascii')
            for key, values in expected.items() for value in values
        )
        calls = []

        def fake_capture(jar, build, limits=False):
            calls.append(limits)
            return (limits_bytes, stderr) if limits else (native, stderr)

        with tempfile.TemporaryDirectory() as local:
            fixture = Path(local) / 'fixture'
            with mock.patch.object(checker, 'FIXTURE', fixture), \
                    mock.patch.object(checker, 'capture', side_effect=fake_capture), \
                    mock.patch('builtins.print'):
                checker.run(checker.JAR, True)
                self.assertEqual(sorted(p.name for p in fixture.iterdir()),
                                 ['audit.json', 'limits.tsv', 'native.tsv', 'provenance.md'])
                self.assertEqual(calls, [False, False, True])
                self.assertEqual(fixture.joinpath('native.tsv').read_bytes(), native)
                self.assertEqual(fixture.joinpath('limits.tsv').read_bytes(), limits_bytes)

                checker.run(checker.JAR, False)
                mutated = native.replace(b'\t270\t1\t0\n', b'\t271\t1\t0\n', 1)
                fixture.joinpath('native.tsv').write_bytes(mutated)
                with self.assertRaisesRegex(ValueError, 'differs from committed native.tsv'):
                    checker.run(checker.JAR, False)
                fixture.joinpath('native.tsv').write_bytes(native)

                manifest = json.loads(fixture.joinpath('audit.json').read_text())
                manifest['recipe_count'] = 150
                fixture.joinpath('audit.json').write_text(json.dumps(manifest))
                with self.assertRaisesRegex(ValueError, 'audit manifest .* mismatch'):
                    checker.run(checker.JAR, False)

                calls.clear()
                checker.run(checker.JAR, True)
                self.assertEqual(calls, [False, False, True])
                checker.run(checker.JAR, False)

    def test_limits_mutation_is_rejected(self):
        native = checker.FIXTURE.joinpath('native.tsv').read_bytes()
        limits_bytes = checker.FIXTURE.joinpath('limits.tsv').read_bytes()
        rows = checker.parse_native(native)
        expected = checker.expected_audit(checker.JAR, checker.class_hashes(checker.JAR), rows)
        stderr = b''.join(
            f'AUDIT {key} {value}\n'.encode('ascii')
            for key, values in expected.items() for value in values
        )

        def fake_capture(jar, build, limits=False):
            return (limits_bytes, stderr) if limits else (native, stderr)

        with tempfile.TemporaryDirectory() as local:
            fixture = Path(local) / 'fixture'
            with mock.patch.object(checker, 'FIXTURE', fixture), \
                    mock.patch.object(checker, 'capture', side_effect=fake_capture), \
                    mock.patch('builtins.print'):
                checker.run(checker.JAR, True)
                changed = limits_bytes.replace(b'\t64\t0\n', b'\t64\t1\n', 1)
                self.assertNotEqual(changed, limits_bytes)
                fixture.joinpath('limits.tsv').write_bytes(changed)
                with self.assertRaisesRegex(ValueError, 'differs from committed limits.tsv'):
                    checker.run(checker.JAR, False)

    def test_write_never_accepts_a_wrong_jar(self):
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / 'wrong.jar'
            wrong.write_bytes(b'bad jar')
            fixture = Path(local) / 'fixture'
            with mock.patch.object(checker, 'FIXTURE', fixture), \
                    mock.patch.object(checker, 'capture') as capture, \
                    mock.patch('builtins.print'):
                with self.assertRaisesRegex(ValueError, 'wrong or missing pinned client JAR'):
                    checker.run(wrong, True)
                capture.assert_not_called()
                self.assertFalse(fixture.exists())

    def test_main_parses_write_flag_and_reports_failures(self):
        with mock.patch.object(checker, 'run') as runner, \
                mock.patch.object(sys, 'argv', ['crafting_registry_check.py']):
            self.assertEqual(checker.main(), 0)
            runner.assert_called_once_with(checker.JAR, False)
        with mock.patch.object(checker, 'run') as runner, \
                mock.patch.object(sys, 'argv', ['crafting_registry_check.py', '--write']):
            self.assertEqual(checker.main(), 0)
            runner.assert_called_once_with(checker.JAR, True)
        with tempfile.TemporaryDirectory() as local:
            wrong = Path(local) / 'wrong.jar'
            wrong.write_bytes(b'bad jar')
            with mock.patch.object(sys, 'argv', ['crafting_registry_check.py', '--jar', str(wrong)]), \
                    mock.patch('builtins.print'):
                self.assertEqual(checker.main(), 1)


if __name__ == '__main__':
    unittest.main()
