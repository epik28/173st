"""Run the native game-over button/respawn dispatch capture without a GUI."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
JAR = ROOT.parent / '.local/minecraft/client-b1.7.3.jar'
ORACLE = ROOT / 'tools/oracle/src/GameOverButtonsOracle.java'
STUB = ROOT / 'tools/oracle/game_over_stub/org/lwjgl/LWJGLException.java'
FIXTURE = ROOT / 'tests/fixtures/game_over/native.tsv'


class GameOverOracleTests(unittest.TestCase):
    def test_native_button_and_respawn_dispatch_capture(self):
        if not JAR.is_file() or not shutil.which('java') or not shutil.which('javac'):
            self.skipTest('pinned local client JAR and Java toolchain required')
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(['javac', '-cp', str(JAR), '-d', directory,
                            str(STUB), str(ORACLE)], check=True)
            command = ['java', '-cp', f'{directory}:{JAR}', 'GameOverButtonsOracle', str(JAR)]
            expected = FIXTURE.read_bytes()
            for _ in range(2):
                self.assertEqual(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout,
                                 expected)


if __name__ == '__main__':
    unittest.main()
