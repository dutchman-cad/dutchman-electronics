"""Cheap tests: the classifier and report need only Python's standard library."""
import unittest
import layers


class ClassifierTests(unittest.TestCase):
    def test_bottom_and_top_coats_and_finish(self):
        manifest = {"overlays": [dict(kind="mask", side=side, name=side, z=z,
                                     thickness=.01, areas=[{}])
                                 for side, z in [("top", 1.635), ("bottom", -.035)]]}
        manifest["overlays"].append(dict(kind="copper", side="top", name="finish",
                                         finish="gold", z=1.645, thickness=.001, areas=[{}]))
        bands = layers.band_layers(manifest)
        self.assertEqual(len(bands), 2)
        self.assertEqual(layers.classify_band(1.635, 1.645, bands), ("mask", "top", 0))
        self.assertEqual(layers.classify_band(-.045, -.035, bands), ("mask", "bottom", 0))
        self.assertIsNone(layers.classify_band(0, 1.6, bands))
        self.assertIsNone(layers.classify_band(1.645, 1.655, bands))
        self.assertIsNone(layers.classify_band(1.635, 1.635, bands))

    def test_top_origin_requires_body_mode(self):
        from unittest.mock import patch
        import contextlib
        import io
        with patch('sys.argv', ['layers.py', '--altium-top-origin']), contextlib.redirect_stderr(io.StringIO()) as error:
            with self.assertRaises(SystemExit) as exit_code:
                layers.main()
        self.assertEqual(exit_code.exception.code, 2)
        self.assertIn('--altium-top-origin requires --mode body', error.getvalue())

    def test_ambiguous_bands_fail(self):
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            layers.classify_band(0, .01, [(("mask", "top", 0), 0, .01),
                                         (("copper", "top", 0), 0, .01)])

    def test_inner_and_split_coats(self):
        bands = [(("copper", "inner", "L2"), .8, .835),
                 (("silkscreen", "top", 0), 1.645, 1.660),
                 (("silkscreen", "top", 0), 1.615, 1.630)]
        self.assertEqual(layers.classify_band(.8, .835, bands), ("copper", "inner", "L2"))
        for lo, hi in [(1.645, 1.660), (1.615, 1.630)]:
            self.assertEqual(layers.classify_band(lo, hi, bands), ("silkscreen", "top", 0))

    def test_table_missing_errors_empty_and_escaping(self):
        text = layers.table([{"board": "test|board", "rows": [
            {"layer": "mask top", "result": "FAIL", "cause": "missing\nlayer"}]} ,
            {"board": "absent", "error": "no STEP", "rows": []},
            {"board": "empty", "rows": []}])
        self.assertIn("test\\|board", text)
        self.assertIn("missing layer", text)
        self.assertIn("ERROR | no STEP", text)
        self.assertIn("EMPTY", text)
        self.assertTrue(all(len(line.split(" | ")) == 8 for line in text.splitlines()[2:]))


if __name__ == "__main__":
    unittest.main()
