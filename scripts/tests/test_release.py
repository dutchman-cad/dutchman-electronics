"""We check tag validation and archive contents without compiling a binary."""

import hashlib
import importlib.util
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile


SCRIPT = Path(__file__).resolve().parents[1] / "release.py"
SPEC = importlib.util.spec_from_file_location("release", SCRIPT)
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


def windows_program(imports, delayed=()):
    """A minimal 64-bit Windows program image whose import tables name these DLLs."""
    section_rva, raw = 0x1000, 0x200
    body = bytearray(0x400)
    names_at = 0x200
    rvas = {}
    for dll in [*imports, *delayed]:
        rvas[dll] = section_rva + names_at
        body[names_at:names_at + len(dll) + 1] = dll.encode() + b"\0"
        names_at += len(dll) + 1
    for k, dll in enumerate(imports):
        body[20 * k + 12:20 * k + 16] = rvas[dll].to_bytes(4, "little")
    delay_at = 0x100
    for k, dll in enumerate(delayed):
        at = delay_at + 32 * k
        body[at:at + 4] = (1).to_bytes(4, "little")
        body[at + 4:at + 8] = rvas[dll].to_bytes(4, "little")
    head = bytearray(raw)
    head[:2] = b"MZ"
    pe = 0x40
    head[0x3C:0x40] = pe.to_bytes(4, "little")
    head[pe:pe + 4] = b"PE\0\0"
    head[pe + 6:pe + 8] = (1).to_bytes(2, "little")
    optional_size = 240
    head[pe + 20:pe + 22] = optional_size.to_bytes(2, "little")
    optional = pe + 24
    head[optional:optional + 2] = (0x20B).to_bytes(2, "little")
    directories = optional + 112
    head[directories + 8:directories + 12] = section_rva.to_bytes(4, "little")
    if delayed:
        head[directories + 104:directories + 108] = (section_rva + delay_at).to_bytes(4, "little")
    table = optional + optional_size
    head[table:table + 8] = b".idata\0\0"
    head[table + 8:table + 12] = len(body).to_bytes(4, "little")
    head[table + 12:table + 16] = section_rva.to_bytes(4, "little")
    head[table + 16:table + 20] = len(body).to_bytes(4, "little")
    head[table + 20:table + 24] = raw.to_bytes(4, "little")
    return bytes(head + body)


class ReleaseTests(unittest.TestCase):
    def test_qrcodegen_notice_is_in_bundle_and_archive(self):
        import json
        meta = {"workspace_members": [], "resolve": {"nodes": []}, "packages": []}
        with patch.object(release.subprocess, "check_output", return_value=json.dumps(meta)):
            notice = release.third_party("x86_64-unknown-linux-gnu")
        self.assertIn("Copyright (c) Project Nayuki.", notice)
        self.assertIn("Permission is hereby granted", notice)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in ["binary", "README.md"]:
                (root / name).write_text(name)
            (root / "LICENSE-qrcodegen.txt").write_text((release.ROOT / "LICENSE-qrcodegen.txt").read_text())
            archive = release.package(root / "binary", "x86_64-unknown-linux-gnu", root, notices=notice)
            with tarfile.open(archive) as contents:
                texts = {Path(n).name: contents.extractfile(n).read().decode() for n in contents.getnames()}
            self.assertIn("Project Nayuki", texts["LICENSE-qrcodegen.txt"])
            self.assertIn("Project Nayuki", texts["THIRD-PARTY-LICENSES.txt"])

    def test_tags_name_the_cargo_version_exactly(self):
        release.check_tag("v0.1.0", "0.1.0")
        release.check_tag("v0.2.0-rc.1", "0.2.0-rc.1")
        release.check_tag("v0.2.0-rc.12", "0.2.0-rc.12")
        # A candidate's version says -rc.N, so its tag and the final's are never mixed up.
        for tag, version in [("v0.1.0-rc.1", "0.1.0"), ("v0.1.0", "0.1.0-rc.1"),
                             ("v0.2.0-rc.2", "0.2.0-rc.1"), ("v0.2.0", "0.1.0"),
                             ("0.1.0", "0.1.0"), ("v0.1.0-beta.1", "0.1.0-beta.1"),
                             ("v0.1.0-rc.x", "0.1.0-rc.x"), ("v0.1.0-rc.1-extra", "0.1.0-rc.1-extra")]:
            with self.subTest(tag=tag, version=version), self.assertRaises(ValueError):
                release.check_tag(tag, version)

    def test_windows_program_needs_no_runtime_dlls(self):
        clean = windows_program(["KERNEL32.dll", "ntdll.dll"], delayed=["bcrypt.dll"])
        self.assertEqual(release.windows_imports(clean),
                         ["KERNEL32.dll", "ntdll.dll", "bcrypt.dll"])
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "clean.exe"
            path.write_bytes(clean)
            release.check_windows_runtime(path)
            for imports, delayed in [(["KERNEL32.dll", "VCRUNTIME140.dll"], []),
                                     (["api-ms-win-crt-runtime-l1-1-0.dll"], []),
                                     (["KERNEL32.dll"], ["MSVCP140.dll"])]:
                with self.subTest(imports=imports, delayed=delayed):
                    path.write_bytes(windows_program(imports, delayed))
                    with self.assertRaises(ValueError):
                        release.check_windows_runtime(path)
        with self.assertRaises(ValueError):
            release.windows_imports(b"\x7fELF" + bytes(100))

    def test_smoke_requires_version_interface_extension_and_manifest(self):
        good_version = f"dutchman-electronics {release.version()}\n"
        good_info = '{"interface": 1, "extensions": ["pcbdoc"]}'
        cases = [
            (good_version, good_info, True, True),
            (good_version + "extra line\n", good_info, True, False),
            (good_version, '{"interface": 2, "extensions": ["pcbdoc"]}', True, False),
            (good_version, '{"interface": 1, "extensions": []}', True, False),
            (good_version, good_info, False, False),
        ]
        for banner, info, manifest, valid in cases:
            def read_board(args, check):
                self.assertTrue(check)
                self.assertEqual(args[-2:], ["--accept-overlay", "laminate"])
                self.assertTrue(Path(args[2]).is_file())
                if manifest:
                    (Path(args[4]) / "manifest.json").write_text("{}")

            with self.subTest(banner=banner, info=info, manifest=manifest), patch.object(
                release.subprocess, "check_output", side_effect=[banner, info]
            ), patch.object(release.subprocess, "run", side_effect=read_board):
                if valid:
                    release.smoke("binary")
                else:
                    with self.assertRaises(ValueError):
                        release.smoke("binary")

    def test_all_six_archives_have_one_folder_and_a_valid_checksum(self):
        targets = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
                   "x86_64-pc-windows-msvc", "aarch64-apple-darwin",
                   "x86_64-apple-darwin", "macos-universal"]
        for target in targets:
            for install in [False, True]:
                with self.subTest(target=target, install=install), tempfile.TemporaryDirectory() as folder:
                    root = Path(folder)
                    binary = root / "binary"
                    binary.write_bytes(b"test binary")
                    binary.chmod(0o755)
                    for name in ["README.md", "LICENSE", "LICENSE-MIT"]:
                        (root / name).write_text(name)
                    if install:
                        (root / "INSTALL.md").write_text("installation")
                    archive = release.package(binary, target, root)
                    prefix = f"dutchman-electronics-{release.version()}-{target}"
                    windows = target == "x86_64-pc-windows-msvc"
                    self.assertEqual(archive.name, prefix + (".zip" if windows else ".tar.gz"))
                    expected = {f"{prefix}/{name}" for name in [
                        "dutchman-electronics.exe" if windows else "dutchman-electronics",
                        "README.md", "LICENSE", "LICENSE-MIT",
                    ]}
                    if install:
                        expected.add(f"{prefix}/INSTALL.md")
                    if windows:
                        with zipfile.ZipFile(archive) as contents:
                            names = contents.namelist()
                            self.assertEqual(contents.read(f"{prefix}/dutchman-electronics.exe"), b"test binary")
                    else:
                        with tarfile.open(archive) as contents:
                            names = contents.getnames()
                            self.assertEqual(contents.getmember(f"{prefix}/dutchman-electronics").mode & 0o111, 0o111)
                    self.assertEqual(set(names), expected)
                    checksum = archive.with_name(archive.name + ".sha256").read_text()
                    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
                    self.assertEqual(checksum, f"{digest}  {archive.name}\n")

    def test_newstroke_attribution_travels_in_archive(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in ["binary", "README.md"]:
                (root / name).write_text(name)
            font = root / "crates/dutchman-electronics/fonts/newstroke"
            font.mkdir(parents=True)
            for name in ["README.txt", "SOURCE.txt", "AUTHOR-README.txt"]:
                (font / name).write_text("Vladimir Uryvaev (vovanium), CC0")
            archive = release.package(root / "binary", "x86_64-unknown-linux-gnu", root)
            with tarfile.open(archive) as contents:
                names = {Path(n).name for n in contents.getnames()}
                self.assertTrue({"LICENSE-newstroke-fonts.txt", "SOURCE-newstroke-fonts.txt",
                                 "AUTHOR-newstroke-fonts.txt"}.issubset(names))

    def test_release_json_lists_every_archive_with_its_digest(self):
        import json
        with tempfile.TemporaryDirectory() as folder:
            dist = Path(folder)
            for target, ext in [("x86_64-pc-windows-msvc", ".zip"),
                                ("macos-universal", ".tar.gz")]:
                name = f"dutchman-electronics-0.1.0-{target}{ext}"
                (dist / (name + ".sha256")).write_text(f"{'a' * 64}  {name}\n")
            data = json.loads(release.manifest(dist, "0.1.0").read_text())
            self.assertEqual(data["version"], "0.1.0")
            self.assertEqual(data["interface"], 1)
            self.assertEqual(
                data["assets"]["macos-universal"],
                {"file": "dutchman-electronics-0.1.0-macos-universal.tar.gz", "sha256": "a" * 64},
            )
            self.assertEqual(sorted(data["assets"]), ["macos-universal", "x86_64-pc-windows-msvc"])


if __name__ == "__main__":
    unittest.main()
