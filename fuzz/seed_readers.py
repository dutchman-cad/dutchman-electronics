#!/usr/bin/env python3
"""Seed single-file readers and complete ODB++ jobs from repository fixtures."""
import gzip
import io
from pathlib import Path
import struct
import sys
import tarfile
import zipfile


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
        ("diptrace", "diptrace", "*.dipxml"),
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


if __name__ == "__main__":
    seed(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
