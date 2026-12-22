"""Check that fuzz seeds preserve whole fixtures and honor the byte cap."""
import gzip
import importlib.util
import io
import json
from pathlib import Path
import re
import struct
import tempfile
import unittest
import tarfile

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("seed_readers", ROOT / "fuzz/seed_readers.py")
SEEDS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SEEDS)


class FuzzSeeds(unittest.TestCase):
    def test_recursive_seeds_and_complete_jobs(self):
        (ROOT / ".lane").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / ".lane") as scratch:
            root = Path(scratch)
            fixtures = {
                "eagle-brd/tests/boards/fusion/a/board.brd": b"fusion",
                "eagle-brd/tests/boards/b/board.brd": b"eagle",
                "ipc2581/tests/boards/board.xml": b"ipc",
                "odbpp/tests/boards/job/misc/info": b"info",
                "odbpp/tests/boards/job/matrix/matrix": b"matrix",
                "odbpp/tests/boards/job/steps/pcb/profile": b"profile",
                "odbpp/tests/boards/archive.tgz": b"archive bytes",
            }
            for name, data in fixtures.items():
                path = root / "crates" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            out = root / "corpus"
            SEEDS.seed(root, out, 200000)
            self.assertEqual(len(list((out / "eagle_brd").iterdir())), 2)
            self.assertEqual((out / "ipc2581/boards_board.xml").read_bytes(), b"ipc")
            self.assertEqual((out / "odbpp/boards_archive.tgz").read_bytes(), b"archive bytes")
            frame = (out / "odbpp/boards_job.files").read_bytes()
            count, = struct.unpack_from("<H", frame)
            self.assertEqual(count, 3)
            offset = 2
            files = {}
            for _ in range(count):
                name_len, size = struct.unpack_from("<HI", frame, offset)
                offset += 6
                name = frame[offset:offset + name_len].decode()
                offset += name_len
                files[name] = frame[offset:offset + size]
                offset += size
            self.assertEqual(offset, len(frame))
            self.assertEqual(files, {"misc/info": b"info", "matrix/matrix": b"matrix", "steps/pcb/profile": b"profile"})
            tar = (out / "odbpp/boards_job.tar").read_bytes()
            self.assertEqual(gzip.decompress((out / "odbpp/boards_job.tar.gz").read_bytes()), tar)
            with tarfile.open(fileobj=io.BytesIO(tar)) as archive:
                self.assertEqual({entry.name: archive.extractfile(entry).read() for entry in archive}, files)
            # The framing overhead counts toward the cap; skip a whole job,
            # rather than silently omitting files or truncating their bytes.
            small = root / "small"
            SEEDS.seed(root, small, len(frame) - 1)
            self.assertFalse((small / "odbpp/boards_job.files").exists())
            self.assertTrue(all(p.stat().st_size < len(frame) for p in small.rglob("*") if p.is_file()))
            exact = root / "exact"
            SEEDS.seed(root, exact, len(frame))
            self.assertEqual((exact / "odbpp/boards_job.files").read_bytes(), frame)

    def test_neutral_seeds(self):
        seeded = {}
        SEEDS.seed_neutral(ROOT, lambda *seed: seeded.update({seed[:2]: seed[2]}), 200000)
        examples = ROOT / "board-format/examples"
        cases = json.loads((examples / "invalid-cases.json").read_text(encoding="utf-8"))
        valid = sorted((examples / "valid").glob("*.json"))
        documents = {key: data for (target, key), data in seeded.items() if target == "neutral_document"}
        self.assertEqual(len(documents), len(cases) + len(valid))
        for path in valid:
            self.assertEqual(documents[path.name], path.read_bytes())
        empty_id = json.loads(documents["invalid-project-id-empty.json"])
        self.assertEqual(empty_id["project"]["id"], "")
        # The target decodes at most 32 KiB, so a larger seed would never get past that.
        self.assertTrue(all(len(data) <= 32 * 1024 for data in documents.values()))
        for selector, name in (
            (b"\0", "kicad-pcb/tests/boards/one-resistor.kicad_pcb"),
            (b"\1", "tscircuit-json/tests/boards/traces-vias.circuit.json"),
        ):
            path = ROOT / "crates" / name
            self.assertEqual(seeded["neutral_convert", path.name], selector + path.read_bytes())

    def test_edits_of_invalid_cases(self):
        document = {"a/b": [1, 2], "c": {"d": 3}}
        SEEDS.edit(document["c"], [{"op": "replace", "path": "/d", "value": 4}])
        SEEDS.edit(document, [
            {"op": "add", "path": "/c/e", "value": [5]},
            {"op": "add", "path": "/c/e/-", "value": 7},
            {"op": "add", "path": "/c/e/1", "value": 6},
            {"op": "remove", "path": "/c/d"},
            {"op": "remove", "path": "/c/e/0"},
        ])
        self.assertEqual(document, {"a/b": [1, 2], "c": {"e": [6, 7]}})

    def test_every_target_is_built_and_run(self):
        sources = {p.stem for p in (ROOT / "fuzz/fuzz_targets").glob("*.rs")}
        manifest = (ROOT / "fuzz/Cargo.toml").read_text(encoding="utf-8")
        workflow = (ROOT / ".github/workflows/fuzz.yml").read_text(encoding="utf-8")
        built = set(re.findall(r'^path = "fuzz_targets/(\w+)\.rs"$', manifest, re.M))
        run = set(re.search(r"target: \[([^\]]+)\]", workflow).group(1).split(", "))
        self.assertEqual(built, sources)
        self.assertEqual(run, sources)


if __name__ == "__main__":
    unittest.main()
