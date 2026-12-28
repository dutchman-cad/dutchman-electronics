#!/usr/bin/env python3
"""Seed single-file readers, whole Gerber sets and ODB++ jobs, the neutral format, and the record
streams of Altium boards from repository fixtures. docs/fuzz-seeds.md says which board reaches which
record."""
import gzip
import io
import json
from pathlib import Path
import struct
import sys
import tarfile
import zipfile


# The streams of the target `altium_records`: the list `STREAMS` there, in the same order.
ALTIUM_STREAMS = (
    "/FileHeader",
    "/Board6/Data",
    "/BoardRegions/Data",
    "/Nets6/Data",
    "/Classes6/Data",
    "/Rules6/Data",
    "/DifferentialPairs6/Header",
    "/DifferentialPairs6/Data",
    "/Dimensions6/Data",
    "/Components6/Data",
    "/ComponentBodies6/Data",
    "/ShapeBasedComponentBodies6/Data",
    "/Models/Data",
    "/Models/0",
    "/Models/1",
    "/ModelsNoEmbed/Data",
    "/EmbeddedFonts6/Header",
    "/EmbeddedFonts6/Data",
    "/Texts6/Data",
    "/WideStrings6/Data",
    "/Pads6/Data",
    "/Vias6/Data",
    "/Tracks6/Data",
    "/Arcs6/Data",
    "/Fills6/Data",
    "/Polygons6/Data",
    "/Regions6/Data",
    "/ShapeBasedRegions6/Data",
)


def altium_streams(data):
    """The streams of a compound file by path. Layout: MS-CFB 2.2 to 2.6
    (https://learn.microsoft.com/openspecs/windows_protocols/ms-cfb), for our own small boards."""
    size = 1 << struct.unpack_from("<H", data, 30)[0]
    free = 0xFFFFFFFA  # From here on, a sector number is a marker.

    def sector(number):
        return data[(number + 1) * size:(number + 2) * size]

    def numbers(raw):
        return struct.unpack(f"<{len(raw) // 4}I", raw)

    # The header lists the first 109 sectors of the allocation table: enough for 6 MB.
    if struct.unpack_from("<I", data, 72)[0]:
        raise ValueError("a compound file with more allocation sectors than its header lists")
    table = [n for s in struct.unpack_from("<109I", data, 76) if s < free for n in numbers(sector(s))]

    def chain(number, table, read):
        parts = []
        while number < free:
            if len(parts) > len(table):
                raise ValueError("a chain of sectors that does not end")
            parts.append(read(number))
            number = table[number]
        return b"".join(parts)

    folder = chain(struct.unpack_from("<I", data, 48)[0], table, sector)
    small_table = numbers(chain(struct.unpack_from("<I", data, 60)[0], table, sector))
    entries = []
    for at in range(0, len(folder), 128):
        name_size, kind = struct.unpack_from("<HB", folder, at + 64)
        name = folder[at:at + max(0, name_size - 2)].decode("utf-16le")
        left, right, child = struct.unpack_from("<III", folder, at + 68)
        first, length = struct.unpack_from("<II", folder, at + 116)
        entries.append((name, kind, left, right, child, first, length))
    small = chain(entries[0][5], table, sector)
    streams = {}
    todo = [(entries[0][4], "")]
    while todo:
        number, parent = todo.pop()
        if number >= free:
            continue
        name, kind, left, right, child, first, length = entries[number]
        todo += [(left, parent), (right, parent)]
        path = f"{parent}/{name}"
        if kind == 1:
            todo.append((child, path))
        elif length < 4096:
            streams[path] = chain(first, small_table, lambda n: small[n * 64:n * 64 + 64])[:length]
        else:
            streams[path] = chain(first, table, sector)[:length]
    return streams


def altium_frame(streams):
    """The streams that the reader opens, in the form that `altium_records` takes them."""
    framed = bytearray()
    for number, path in enumerate(ALTIUM_STREAMS):
        if path in streams:
            framed += struct.pack("<BI", number, len(streams[path])) + streams[path]
    return bytes(framed)


def altium_extras(streams):
    """Seeds for the records that no board of ours holds, by name. The texts are those that
    crates/altium-pcbdoc/tests/design_rules.rs and dimensions.rs build."""
    pair = (b"|SELECTION=FALSE|LAYER=TOP|POSITIVENETNAME=SIG|NEGATIVENETNAME=N2|NAME=PAIR"
            b"|GATHERCONTROL=FALSE|UNIQUEID=ABCDEFGH\0")
    dimension = (b"|LAYER=MECHANICAL1|DIMENSIONKIND=1|USETTFONTS=FALSE|FONT=DEFAULT|TEXT1MIRROR=FALSE"
                 b"|TEXTDIMENSIONUNIT=Millimeters|TEXTPRECISION=2"
                 b"|REFERENCE0POINTX=2000mil|REFERENCE0POINTY=500mil"
                 b"|REFERENCE1POINTX=1000mil|REFERENCE1POINTY=700mil"
                 b"|ANGLE= 1.80000000000000E+0002|TEXT1X=1200mil|TEXT1Y=800mil"
                 b"|TEXT1ANGLE= 9.00000000000000E+0001|TEXTHEIGHT=60mil|TEXTLINEWIDTH=6mil\0")
    number = "25.40\0".encode("utf-16le")
    return {
        "differential-pair": streams | {
            "/DifferentialPairs6/Header": struct.pack("<I", 1),
            "/DifferentialPairs6/Data": struct.pack("<I", len(pair)) + pair,
        },
        "dimension": streams | {
            "/Texts6/Data": b"",
            "/WideStrings6/Data": struct.pack("<II", 0, len(number)) + number,
            "/Dimensions6/Data": b"\x01\x00" + struct.pack("<I", len(dimension)) + dimension,
        },
    }


def circuit_json_extras():
    """Elements that `convert` reads and no board of ours holds. The fields are those that
    crates/tscircuit-json/src/design.rs and keepout.rs read (third_party/circuit-json)."""
    at = {"x": 0, "y": 0}
    size = {"center": at, "width": 2, "height": 1}
    route = [{"x": 0, "y": 0}, {"x": 1, "y": 0}, {"x": 1, "y": 1}]
    return [
        {"type": "pcb_keepout", "shape": "rect", "layers": ["top"], "allow_traces": True, **size},
        {"type": "pcb_keepout", "shape": "circle", "layers": ["bottom"], "center": at, "radius": 1},
        {"type": "pcb_note_rect", "stroke_width": 0.1, "is_filled": True, "corner_radius": 0.2, **size},
        {"type": "pcb_note_path", "route": route, "stroke_width": 0.1},
        {"type": "pcb_note_line", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "stroke_width": 0.1},
        {"type": "pcb_note_text", "text": "Note", "anchor_position": at, "font_size": 1},
        {"type": "pcb_copper_text", "text": "Cu", "layer": "top", "anchor_position": at, "font_size": 1},
    ]


def ipc2581_extras(boards):
    """Two of our exports, changed to hold what none of them does, by name. The entries are those
    that crates/ipc2581/tests/part_data.rs and reader.rs build."""
    def put_in(text, mark, new):
        if mark not in text:
            raise ValueError(f"the export no longer holds {mark}")
        return text.replace(mark, new, 1)

    parts = (boards / "k10-one-resistor.xml").read_text(encoding="utf-8")
    parts = put_in(parts, "<Person ",
                   '<Enterprise id="VENDOR_0" name="Maker A" code="NONE"/>'
                   '<Enterprise id="VENDOR_1" name="DistName" code="NONE"/><Person ')
    listed = "".join(
        f'<AvlVmpn qualified="false" chosen="false"><AvlMpn name="{number}"/>'
        f'<AvlVendor enterpriseRef="{company}"/></AvlVmpn>'
        for number, company in (("RC0603-10K", "VENDOR_0"), ("DIST-10K", "VENDOR_1")))
    parts = put_in(parts, '<AvlItem OEMDesignNumber="test_R_0603_10k"/>',
                   f'<AvlItem OEMDesignNumber="test_R_0603_10k">{listed}</AvlItem>')
    # One curved step on the edge of the pour, and one in a drawn line.
    layer = '<LayerFeature layerRef="F.Cu">'
    head, found, tail = (boards / "k10-one-zone.xml").read_text(encoding="utf-8").partition(layer)
    tail = put_in(tail, "<PolyStepSegment", "<PolyStepCurve")
    line = ('<Set><Features><Polyline><PolyBegin x="110" y="-110"/>'
            '<PolyStepCurve x="112" y="-112" centerX="110" centerY="-112" clockwise="true"/>'
            '<LineDesc lineWidth="0.2" lineEnd="ROUND"/></Polyline></Features></Set>')
    return {"vendor-list": parts, "curved-steps": head + found + line + tail}


def gerber_step_and_repeat():
    """A set of one copper file that repeats a square, in the form that `gerber_set` takes it. The
    commands are those of crates/gerber/tests/conformance.rs."""
    name = b"x-F_Cu.gtl"
    commands = (b"%FSLAX24Y24*%\n%MOMM*%\n%TF.FileFunction,Copper,L1,Top*%\n%ADD10R,1X1*%\nD10*\n"
                b"%SRX3Y2I5J4*%\nX10000Y10000D03*\n%SR*%\nX200000Y200000D03*\nM02*\n")
    # One file, a name of its own, no role, and no size: the last file takes what is left.
    return bytes((0, 9, 0, 0, 0, len(name))) + name + commands


def edit(document, ops):
    """Apply the add, replace, and remove edits of one invalid example, by JSON pointer."""
    for op in ops:
        *parents, key = op["path"].split("/")[1:]
        at = document
        for name in parents:
            at = at[int(name)] if isinstance(at, list) else at[name]
        if isinstance(at, list):
            if op["op"] == "add":
                at.insert(len(at) if key == "-" else int(key), op["value"])
                continue
            key = int(key)
        if op["op"] == "remove":
            del at[key]
        else:
            at[key] = op["value"]


# A small file, but its 168 QR codes come close to our work limit on purpose: with the fuzzer's
# memory checks, converting it takes longer than the 10 seconds that count as a hang.
HEAVY = {"k10-qr-encoder.kicad_pcb"}


def seed_neutral(root, put, cap):
    # Neutral documents: the valid examples, each invalid case as the document it describes, and
    # examples with one more feature each, so that every part of the writers has a small seed.
    base = root / "board-format/examples"
    for path in sorted(base.glob("valid/*.json")):
        put("neutral_document", path.name, path.read_bytes())
    for kind, cases in (
        ("invalid", base / "invalid-cases.json"),
        ("feature", base / "feature-cases.json"),
    ):
        for case in json.loads(cases.read_bytes()) if cases.is_file() else []:
            document = json.loads((base / "valid" / (case["base"] + ".json")).read_bytes())
            edit(document, case["ops"])
            text = json.dumps(document, ensure_ascii=False, separators=(",", ":"))
            put("neutral_document", kind + "-" + case["name"] + ".json", text.encode())

    # Our own boards for the conversion: the first byte chooses the reader. The open-hardware
    # boards of others stay out.
    for crate, pattern, selector in (
        ("kicad-pcb", "*.kicad_pcb", b"\0"),
        ("tscircuit-json", "*.circuit.json", b"\1"),
    ):
        base = root / "crates" / crate / "tests/boards"
        for path in sorted(base.rglob(pattern)):
            if path.stat().st_size < cap and path.name not in HEAVY:
                key = path.relative_to(base).as_posix().replace("/", "_")
                put("neutral_convert", key, selector + path.read_bytes())


def seed(root, corpus, cap):
    def put(target, key, data):
        if len(data) <= cap:
            dest = corpus / target / key
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)

    for crate, target, pattern in (
        ("eagle-brd", "eagle_brd", "*.brd"),
        ("fritzing", "fritzing", "*.fz"),
        ("ipc2581", "ipc2581", "*.xml"),
        ("gencad", "gencad", "*.cad"),
    ):
        base = root / "crates" / crate / "tests"
        for path in sorted(base.rglob(pattern)):
            if path.stat().st_size <= cap:
                put(target, path.relative_to(base).as_posix().replace("/", "_"), path.read_bytes())

    # A sketch with its parts is one archive, which the repository keeps unpacked.
    base = root / "crates/fritzing/tests/boards"
    for sketch in sorted(base.glob("*/sketch.fz")):
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
            for path in sorted(sketch.parent.iterdir()):
                if path.suffix in (".fz", ".fzp", ".svg"):
                    out.writestr(zipfile.ZipInfo(path.name), path.read_bytes())
        put("fritzing", sketch.parent.name + ".fzz", archive.getvalue())
    seed_neutral(root, put, cap)
    boards = root / "crates/ipc2581/tests/boards"
    if (boards / "k10-one-resistor.xml").is_file():
        for name, text in ipc2581_extras(boards).items():
            put("ipc2581", name + ".xml", text.encode())
    put("gerber_set", "step-and-repeat", gerber_step_and_repeat())

    base = root / "crates/odbpp/tests"
    for path in sorted(base.rglob("*")):
        if path.is_file() and path.name.endswith((".tar", ".tgz", ".tar.gz", ".zip")):
            if path.stat().st_size <= cap:
                put("odbpp", path.relative_to(base).as_posix().replace("/", "_"), path.read_bytes())
    for matrix in sorted(base.rglob("matrix/matrix")):
        job = matrix.parent.parent
        if not (job / "misc/info").is_file():
            continue
        paths = sorted(p for p in job.rglob("*") if p.is_file())
        if len(paths) > 1024:
            continue
        # Bound memory before reading. Never seed an incomplete job.
        size = 2 + sum(6 + len(p.relative_to(job).as_posix().encode()) + p.stat().st_size for p in paths)
        if size > cap:
            continue
        files = [(p.relative_to(job).as_posix(), p.read_bytes()) for p in paths]
        framed = bytearray(struct.pack("<H", len(files)))
        archive = io.BytesIO()
        with tarfile.open(fileobj=archive, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for name, data in files:
                encoded = name.encode()
                framed.extend(struct.pack("<HI", len(encoded), len(data)))
                framed.extend(encoded)
                framed.extend(data)
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                tar.addfile(entry, io.BytesIO(data))
        key = job.relative_to(base).as_posix().replace("/", "_")
        put("odbpp", key + ".files", framed)
        put("odbpp", key + ".tar", archive.getvalue())
        put("odbpp", key + ".tar.gz", gzip.compress(archive.getvalue(), mtime=0))

    base = root / "crates/librepcb/tests/boards"
    for version in sorted(base.glob("*/.librepcb-project")):
        project = version.parent
        paths = sorted(p for p in project.rglob("*") if p.is_file())
        size = 2 + sum(6 + len(p.relative_to(project).as_posix().encode()) + p.stat().st_size for p in paths)
        if len(paths) > 1024 or size > cap:
            continue
        framed = bytearray(struct.pack("<H", len(paths)))
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as packed:
            for path in paths:
                name = path.relative_to(project).as_posix()
                data = path.read_bytes()
                framed.extend(struct.pack("<HI", len(name.encode()), len(data)))
                framed.extend(name.encode())
                framed.extend(data)
                # A fixed date, so that the seeds do not change from run to run.
                packed.writestr(zipfile.ZipInfo(name), data)
        put("librepcb", project.name + ".files", framed)
        if archive.tell() <= cap:
            put("librepcb", project.name + ".lppz", archive.getvalue())

    # Whole Gerber sets: `gerber_set` takes six files at most, and only an archive holds more.
    base = root / "crates/gerber/tests"
    for folder in sorted(p for p in base.rglob("*") if p.is_dir()):
        paths = sorted(p for p in folder.iterdir() if p.is_file() and not p.name.startswith("README"))
        # Bound memory before reading. An archive that does not fit is left out whole.
        if not paths or sum(p.stat().st_size for p in paths) > 32 * cap:
            continue
        packed, plain = io.BytesIO(), io.BytesIO()
        with zipfile.ZipFile(packed, "w", zipfile.ZIP_DEFLATED) as archive, \
                tarfile.open(fileobj=plain, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for path in paths:
                data = path.read_bytes()
                entry = zipfile.ZipInfo(path.name, (1980, 1, 1, 0, 0, 0))
                entry.compress_type = zipfile.ZIP_DEFLATED
                archive.writestr(entry, data)
                entry = tarfile.TarInfo(path.name)
                entry.size = len(data)
                tar.addfile(entry, io.BytesIO(data))
        key = folder.relative_to(base).as_posix().replace("/", "_")
        put("design_archive", key + ".zip", packed.getvalue())
        put("design_archive", key + ".tar", plain.getvalue())
        put("design_archive", key + ".tar.gz", gzip.compress(plain.getvalue(), mtime=0))

    path = root / "crates/tscircuit-json/tests/boards/outline-only.circuit.json"
    if path.is_file():
        elements = json.loads(path.read_bytes()) + circuit_json_extras()
        put("tscircuit_json", "design-elements.json", json.dumps(elements).encode())

    base = root / "crates/altium-pcbdoc/tests/boards"
    for path in sorted(base.rglob("*.PcbDoc")):
        if path.stat().st_size > cap:
            continue
        streams = altium_streams(path.read_bytes())
        key = path.relative_to(base).as_posix().replace("/", "_")
        put("altium_records", key + ".streams", altium_frame(streams))
        if path.name == "small-board.PcbDoc":
            for name, changed in altium_extras(streams).items():
                put("altium_records", name + ".streams", altium_frame(changed))


if __name__ == "__main__":
    seed(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
