"""Check that fuzz seeds preserve whole fixtures and honor the byte cap."""
import gzip
import importlib.util
import io
from pathlib import Path
import struct
import tempfile
import unittest
import tarfile
import zipfile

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
                "fritzing/tests/boards/one/sketch.fz": b"sketch",
                "fritzing/tests/boards/one/part.a.fzp": b"part",
                "fritzing/tests/boards/one/README.txt": b"words",
                "ipc2581/tests/boards/board.xml": b"ipc",
                "gencad/tests/boards/board.cad": b"cad",
                "diptrace/tests/boards/a/board.dipxml": b"dip",
                "odbpp/tests/boards/job/misc/info": b"info",
                "odbpp/tests/boards/job/matrix/matrix": b"matrix",
                "odbpp/tests/boards/job/steps/pcb/profile": b"profile",
                "odbpp/tests/boards/archive.tgz": b"archive bytes",
                "librepcb/tests/boards/one/.librepcb-project": b"2",
                "librepcb/tests/boards/one/boards/a/board.lp": b"(librepcb_board)",
            }
            for name, data in fixtures.items():
                path = root / "crates" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            out = root / "corpus"
            SEEDS.seed(root, out, 200000)
            self.assertEqual(len(list((out / "eagle_brd").iterdir())), 2)
            self.assertEqual((out / "fritzing/boards_one_sketch.fz").read_bytes(), b"sketch")
            with zipfile.ZipFile(out / "fritzing/one.fzz") as archive:
                packed = {name: archive.read(name) for name in archive.namelist()}
            self.assertEqual(packed, {"part.a.fzp": b"part", "sketch.fz": b"sketch"})
            self.assertEqual((out / "ipc2581/boards_board.xml").read_bytes(), b"ipc")
            self.assertEqual((out / "gencad/boards_board.cad").read_bytes(), b"cad")
            self.assertEqual((out / "diptrace/boards_a_board.dipxml").read_bytes(), b"dip")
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
            frame_of_project = (out / "librepcb/one.files").read_bytes()
            self.assertEqual(struct.unpack_from("<H", frame_of_project), (2,))
            self.assertTrue(frame_of_project.endswith(b"(librepcb_board)"))
            with zipfile.ZipFile(out / "librepcb/one.lppz") as packed:
                self.assertEqual({name: packed.read(name) for name in packed.namelist()},
                                 {".librepcb-project": b"2", "boards/a/board.lp": b"(librepcb_board)"})
            # The framing overhead counts toward the cap; skip a whole job,
            # rather than silently omitting files or truncating their bytes.
            small = root / "small"
            SEEDS.seed(root, small, len(frame) - 1)
            self.assertFalse((small / "odbpp/boards_job.files").exists())
            self.assertTrue(all(p.stat().st_size < len(frame) for p in small.rglob("*") if p.is_file()))
            exact = root / "exact"
            SEEDS.seed(root, exact, len(frame))
            self.assertEqual((exact / "odbpp/boards_job.files").read_bytes(), frame)


if __name__ == "__main__":
    unittest.main()
