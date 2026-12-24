#!/usr/bin/env python3
"""Seed single-file readers, ODB++ jobs, and the neutral format from repository fixtures."""
import gzip
import io
import json
from pathlib import Path
import struct
import sys
import tarfile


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
            if path.stat().st_size < cap:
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
        ("ipc2581", "ipc2581", "*.xml"),
    ):
        base = root / "crates" / crate / "tests"
        for path in sorted(base.rglob(pattern)):
            if path.stat().st_size <= cap:
                put(target, path.relative_to(base).as_posix().replace("/", "_"), path.read_bytes())

    seed_neutral(root, put, cap)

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


if __name__ == "__main__":
    seed(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
