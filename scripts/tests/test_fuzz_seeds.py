"""Check that fuzz seeds preserve whole fixtures and honor the byte cap."""
import base64
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import re
import struct
import tempfile
import unittest
import tarfile
from xml.etree import ElementTree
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
                "odbpp/tests/boards/job/misc/info": b"info",
                "odbpp/tests/boards/job/matrix/matrix": b"matrix",
                "odbpp/tests/boards/job/steps/pcb/profile": b"profile",
                "odbpp/tests/boards/archive.tgz": b"archive bytes",
                "librepcb/tests/boards/one/.librepcb-project": b"2",
                "librepcb/tests/boards/one/boards/a/board.lp": b"(librepcb_board)",
                "tscircuit-json/tests/boards/outline-only.circuit.json": b'[{"type": "pcb_board"}]',
                "gerber/tests/boards/set/README.txt": b"not in the archive",
                "gerber/tests/boards/set/a.gtl": b"top",
                "gerber/tests/boards/set/b.drl": b"holes",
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
            elements = json.loads((out / "tscircuit_json/design-elements.json").read_bytes())
            self.assertEqual(elements, [{"type": "pcb_board"}] + SEEDS.circuit_json_extras())
            members = {"a.gtl": b"top", "b.drl": b"holes"}
            packed = (out / "design_archive/boards_set.zip").read_bytes()
            with zipfile.ZipFile(io.BytesIO(packed)) as archive:
                self.assertEqual({name: archive.read(name) for name in archive.namelist()}, members)
            packed = (out / "design_archive/boards_set.tar.gz").read_bytes()
            self.assertEqual(gzip.decompress(packed), (out / "design_archive/boards_set.tar").read_bytes())
            with tarfile.open(fileobj=io.BytesIO(packed)) as archive:
                self.assertEqual({entry.name: archive.extractfile(entry).read() for entry in archive}, members)
            # The framing overhead counts toward the cap; skip a whole job,
            # rather than silently omitting files or truncating their bytes.
            small = root / "small"
            SEEDS.seed(root, small, len(frame) - 1)
            self.assertFalse((small / "odbpp/boards_job.files").exists())
            self.assertTrue(all(p.stat().st_size < len(frame) for p in small.rglob("*") if p.is_file()))
            exact = root / "exact"
            SEEDS.seed(root, exact, len(frame))
            self.assertEqual((exact / "odbpp/boards_job.files").read_bytes(), frame)

    def test_altium_streams_and_frame(self):
        boards = ROOT / "crates/altium-pcbdoc/tests/boards"
        streams = SEEDS.altium_streams((boards / "small-board.PcbDoc").read_bytes())
        # The nets of small-board, by its README.txt.
        names = set(re.findall(rb"\|NAME=([^|\0]+)", streams["/Nets6/Data"]))
        self.assertEqual(names, {b"GND", b"SIG", b"N2"})
        linked = SEEDS.altium_streams(
            (boards / "linked-model/one-linked-step-resistor.PcbDoc").read_bytes())
        self.assertIn(b"EMBED=FALSE", linked["/ModelsNoEmbed/Data"])
        extras = SEEDS.altium_extras(streams)
        for name, path in (("differential-pair", "/DifferentialPairs6/Data"), ("dimension", "/Dimensions6/Data")):
            self.assertEqual(streams[path], b"", "a board holds one now: use it as the seed")
            frame = SEEDS.altium_frame(extras[name])
            found, offset = {}, 0
            while offset < len(frame):
                number, size = struct.unpack_from("<BI", frame, offset)
                offset += 5
                found[SEEDS.ALTIUM_STREAMS[number]] = frame[offset:offset + size]
                offset += size
            self.assertEqual(offset, len(frame))
            self.assertEqual(found[path], extras[name][path])
            self.assertEqual(found["/Board6/Data"], streams["/Board6/Data"])
            # The seeds reach the fuzzer: the default cap keeps them.
            self.assertLessEqual(len(frame), 200000)

    def test_the_ipc2581_and_gerber_seeds_hold_the_records_no_board_has(self):
        boards = ROOT / "crates/ipc2581/tests/boards"
        extras = SEEDS.ipc2581_extras(boards)
        for name, tags in (("vendor-list", {"AvlVmpn": 2, "AvlMpn": 2, "AvlVendor": 2}),
                           ("curved-steps", {"PolyStepCurve": 2, "Polyline": 1})):
            found = [node.tag.rpartition("}")[2] for node in ElementTree.fromstring(extras[name].encode()).iter()]
            for tag, count in tags.items():
                self.assertEqual(found.count(tag), count, f"{tag} in {name}")
                self.assertLessEqual(len(extras[name]), 200000)
        frame = SEEDS.gerber_step_and_repeat()
        # The last file of a set: its name after the length at byte 5, then all bytes left.
        self.assertEqual(frame[:5], b"\0\x09\0\0\0")
        self.assertEqual(frame[6:6 + frame[5]], b"x-F_Cu.gtl")
        self.assertTrue(frame[6 + frame[5]:].startswith(b"%FSLAX24Y24*%\n"))
        self.assertIn(b"%SRX3Y2I5J4*%", frame)
        # `gerber_set` counts its own names from 0, so 9 stands for a name in the input.
        target = (ROOT / "fuzz/fuzz_targets/gerber_set.rs").read_text()
        names = target.split("const NAMES", 1)[1].split("];", 1)[0]
        self.assertEqual(len(re.findall(r'"[^"]+"', names)), 9)

    def test_neutral_seeds(self):
        seeded = {}
        SEEDS.seed_neutral(ROOT, lambda *seed: seeded.update({seed[:2]: seed[2]}), 200000)
        examples = ROOT / "board-format/examples"
        cases = json.loads((examples / "invalid-cases.json").read_text(encoding="utf-8"))
        features = json.loads((examples / "feature-cases.json").read_text(encoding="utf-8"))
        valid = sorted((examples / "valid").glob("*.json"))
        documents = {key: data for (target, key), data in seeded.items() if target == "neutral_document"}
        self.assertEqual(len(documents), len(cases) + len(features) + len(valid))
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

    def test_neutral_seeds_reach_each_feature(self):
        seeded = {}
        SEEDS.seed_neutral(ROOT, lambda *seed: seeded.update({seed[:2]: seed[2]}), 200000)

        def seed(name):
            document = json.loads(seeded["neutral_document", f"feature-{name}.json"])
            board, = document["boards"].values()
            return document, board

        _, board = seed("part-fields")
        part = board["components"]["c1"]
        for field in ("value", "properties", "exclude_from_bom", "board_only", "schematic"):
            self.assertTrue(part[field], field)

        _, board = seed("component-classes")
        kinds = [g.get("attributes", {}).get("kind") for g in board["groups"].values()]
        self.assertEqual(kinds.count("component_class"), 2)

        # A record is used only while its lines are the ones that the document draws.
        document, board = seed("dimensions")
        records = document["extensions"]["board_neutral.dimensions"]["value"]["dimensions"]
        self.assertEqual([r["kind"] for r in records], ["aligned", "center"])
        for record in records:
            for name, line in zip(record["graphics"], record["lines"], strict=True):
                drawn, = board["graphics"][name]["geometry"]["path"]
                ends = [drawn["curve"][end][axis] for end in ("start", "end") for axis in "xy"]
                self.assertEqual(ends, line)

        _, board = seed("layer-stack")
        strata = board["stackup"]["strata"]
        self.assertAlmostEqual(sum(s["thickness"] for s in strata), board["stackup"]["nominal_thickness"])
        for field in ("finish", "dielectric_type", "loss_tangent", "locked", "attributes"):
            self.assertTrue(any(field in s for s in strata), field)

        _, board = seed("mask-and-paste-margins")
        stacks = [p["padstack"] for f in board["footprints"].values() for p in f["pads"].values()]
        stacks += [via["padstack"] for via in board["vias"].values()]
        shared = {
            board["layers"][layer]["kind"]
            for stack in stacks
            for layer, margin in stack.get("margins", {}).items()
            if margin.get("inherited_from") == "board_rule"
        }
        self.assertEqual(shared, {"solder_mask", "paste"})

        document, board = seed("models-of-no-part")
        free = [c for c in board["components"].values() if c.get("attributes") == {"holds": "bodies_of_no_part"}]
        self.assertEqual([len(c["models"]) for c in free], [2])
        step = document["resources"]["res_step"]
        data = base64.b64decode(step["data"]["base64"])
        self.assertEqual((len(data), hashlib.sha256(data).hexdigest()), (step["byte_length"], step["sha256"]))

        _, board = seed("zones-without-a-fill")
        self.assertEqual([z for z in board["zones"].values() if "fill" in z], [])
        self.assertEqual(len(board["zones"]), 2)

        document, board = seed("pairs-and-class-rules")
        self.assertEqual(len(board["differential_pairs"]), 3)
        scopes = {(r["scope"][0]["type"], "priority" in r) for r in board["rules"].values()}
        self.assertLessEqual({("net_class", True), ("net", True), ("net", False)}, scopes)
        self.assertIn("kicad.design_rules", document["extensions"])

        # The same features as boards, for the conversion.
        boards = {key for target, key in seeded if target == "neutral_convert"}
        for name in (
            "component-classes",
            "k10-dimension-arrows",
            "k10-fab-stackup",
            "k10-marks",
            "k10-mask-faces",
            "k10-model-placements",
            "k10-zone-unfilled",
            "k9-paste-ratio",
        ):
            self.assertIn(name + ".kicad_pcb", boards)
        # This one takes too long for the fuzzer. Smaller boards with QR codes stay.
        self.assertTrue((ROOT / "crates/kicad-pcb/tests/boards/k10-qr-encoder.kicad_pcb").is_file())
        self.assertNotIn("k10-qr-encoder.kicad_pcb", boards)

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
        records = (ROOT / "fuzz/fuzz_targets/altium_records.rs").read_text(encoding="utf-8")
        listed = records.split("const STREAMS", 1)[1].split("];", 1)[0]
        self.assertEqual(tuple(re.findall(r'"(/[^"]+)"', listed)), SEEDS.ALTIUM_STREAMS)


if __name__ == "__main__":
    unittest.main()
