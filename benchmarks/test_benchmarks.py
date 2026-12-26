import runpy
import unittest
import wave
from pathlib import Path

scripts = Path(__file__).resolve().parents[1] / "scripts"
desktop = runpy.run_path(str(scripts / "bench-desktop.py"))
voice = runpy.run_path(str(scripts / "bench-voice.py"))
from metrics import summarize


class Benchmarks(unittest.TestCase):
    def test_nearest_rank(self):
        self.assertEqual(summarize([3]), {"median": 3, "p95": 3})
        self.assertEqual(summarize(range(20, 0, -1)), {"median": 10.5, "p95": 19})

    def test_fixture_control(self):
        view = {"untrusted_elements": ['#1 text "Count"', '#2 button "Count"']}
        self.assertEqual(desktop["control"](view, 'button "Count".*'), 2)
        view["untrusted_elements"].append('#3 button "Count"')
        with self.assertRaises(RuntimeError):
            desktop["control"](view, 'button "Count".*')

    def test_fixed_wav(self):
        source = voice["tone"]()
        self.assertEqual(source.getvalue(), voice["tone"]().getvalue())
        with wave.open(source) as wav:
            self.assertEqual(wav.getparams()[:4], (1, 2, 48000, 48000))
