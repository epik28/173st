"""Audit the original GUI cube renderer through recording GL/tessellator stubs."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT.parent / '.local/minecraft/client-b1.7.3.jar'
FIXTURE = ROOT / 'tests/fixtures/inventory_cube/native.tsv'
BLOCK_FIXTURE = ROOT / 'tests/fixtures/inventory_cube/chest_furnace.tsv'
GRAVEL_FIXTURE = ROOT / 'tests/fixtures/inventory_cube/gravel.tsv'


class InventoryCubeOracleTests(unittest.TestCase):
    def test_fixture_has_six_quads_per_case(self):
        lines = FIXTURE.read_text().splitlines()
        cases = [line for line in lines if line.startswith('case\t')]
        self.assertEqual(len(cases), 7)
        self.assertEqual(sum(line.startswith('vertex\t') for line in lines), 7 * 24)
        self.assertEqual(sum(line.startswith('normal\t') for line in lines), 7 * 6)
        self.assertEqual(sum(line.startswith('color\t') for line in lines), 7 * 2)

    def test_block_icon_capture_has_native_cube_and_stack_limits(self):
        lines = BLOCK_FIXTURE.read_text().splitlines()
        cases = [line for line in lines if line.startswith('case\t')]
        self.assertEqual([line.split('\t')[1] for line in cases], ['54', '61'])
        self.assertEqual(sum(line.startswith('vertex\t') for line in lines), 2 * 24)
        self.assertIn('stack_limit\t54\t64', lines)
        self.assertIn('stack_limit\t61\t64', lines)

    def test_gravel_icon_capture_has_native_cube_and_stack_limit(self):
        lines = GRAVEL_FIXTURE.read_text().splitlines()
        self.assertIn('case\t13\t0\t10\t20', lines)
        self.assertEqual(sum(line.startswith('vertex\t') for line in lines), 24)
        self.assertEqual(sum(line.startswith('normal\t') for line in lines), 6)
        self.assertIn('stack_limit\t13\t64', lines)

    def test_reproduce_native_block_icon_capture(self):
        if not JAR.is_file() or not shutil.which('java') or not shutil.which('javac'):
            self.skipTest('pinned local client JAR and Java toolchain required')
        stub = ROOT / 'tools/oracle/inventory_cube_stub'
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(['javac', '-cp', str(JAR), '-d', directory,
                            str(stub / 'nw.java'), str(stub / 'ji.java'),
                            str(stub / 'org/lwjgl/opengl/GL11.java'),
                            str(ROOT / 'tools/oracle/src/ViewOracle.java'),
                            str(ROOT / 'tools/oracle/src/InventoryCubeOracle.java')], check=True)
            command = ['java', '-cp', f'{directory}:{JAR}', 'InventoryCubeOracle', str(JAR), '--block-icons']
            for _ in range(2):
                self.assertEqual(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout,
                                 BLOCK_FIXTURE.read_bytes())

    def test_reproduce_native_gravel_icon_capture(self):
        if not JAR.is_file() or not shutil.which('java') or not shutil.which('javac'):
            self.skipTest('pinned local client JAR and Java toolchain required')
        stub = ROOT / 'tools/oracle/inventory_cube_stub'
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(['javac', '-cp', str(JAR), '-d', directory,
                            str(stub / 'nw.java'), str(stub / 'ji.java'),
                            str(stub / 'org/lwjgl/opengl/GL11.java'),
                            str(ROOT / 'tools/oracle/src/ViewOracle.java'),
                            str(ROOT / 'tools/oracle/src/InventoryCubeOracle.java')], check=True)
            command = ['java', '-cp', f'{directory}:{JAR}', 'InventoryCubeOracle', str(JAR), '--gravel']
            for _ in range(2):
                self.assertEqual(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout,
                                 GRAVEL_FIXTURE.read_bytes())

    def test_reproduce_native_cube_capture(self):
        if not JAR.is_file() or not shutil.which('java') or not shutil.which('javac'):
            self.skipTest('pinned local client JAR and Java toolchain required')
        stub = ROOT / 'tools/oracle/inventory_cube_stub'
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(['javac', '-cp', str(JAR), '-d', directory,
                            str(stub / 'nw.java'), str(stub / 'ji.java'),
                            str(stub / 'org/lwjgl/opengl/GL11.java'),
                            str(ROOT / 'tools/oracle/src/ViewOracle.java'),
                            str(ROOT / 'tools/oracle/src/InventoryCubeOracle.java')], check=True)
            command = ['java', '-cp', f'{directory}:{JAR}', 'InventoryCubeOracle', str(JAR)]
            for _ in range(2):
                self.assertEqual(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout, FIXTURE.read_bytes())


if __name__ == '__main__':
    unittest.main()
