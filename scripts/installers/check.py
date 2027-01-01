#!/usr/bin/env python3
"""Exercise the finished installers in scratch folders, against the archive of the same system."""
import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tarfile
import time
import zipfile

APP = "Install Dutchman Electronics.app"
NAME = "dutchman-electronics"
# Files of the archive that the installers leave out.
NOT_INSTALLED = ("README.md", "INSTALL.md")
OLD = b"an older copy"


def run(*args, **kwargs):
    return subprocess.run(list(map(str, args)), check=True, timeout=180, **kwargs)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def archive_files(archive):
    """The files of a release archive, by name without its one folder."""
    if archive.name.endswith(".zip"):
        with zipfile.ZipFile(archive) as package:
            return {n.partition("/")[2]: package.read(n) for n in package.namelist() if not n.endswith("/")}
    with tarfile.open(archive) as package:
        return {m.name.partition("/")[2]: package.extractfile(m).read()
                for m in package.getmembers() if m.isfile()}


def same_program(installed, program):
    require(installed.is_file(), f"{installed} was not installed")
    require(installed.read_bytes() == program, f"{installed} differs from the program in the archive")


def only(folder, names):
    found = sorted(p.name for p in folder.iterdir())
    require(found == sorted(names), f"{folder} holds {found}, expected {sorted(names)}")


def check_windows(installer, archive, scratch):
    import winreg

    files = archive_files(archive)
    program = files[NAME + ".exe"]
    licenses = {n: data for n, data in files.items() if n != NAME + ".exe" and n not in NOT_INSTALLED}
    require("LICENSE" in licenses, "the archive holds no LICENSE")
    version = archive.name.removeprefix(NAME + "-").removesuffix("-x86_64-pc-windows-msvc.zip")
    key_name = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DutchmanElectronics_is1"
    user, app = scratch / "user folder", scratch / "app folder"
    modules = user / "modules"
    target = modules / (NAME + ".exe")
    env = dict(os.environ, DUTCHMAN_USER_DIR=str(user))
    flags = ("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-")

    def install(label, folder=app, environment=env):
        args = [installer, *flags, "/LOG=" + str(scratch / (label + ".log"))]
        if folder is not None:
            args.append("/DIR=" + str(folder))
        run(*args, env=environment)

    def entry_exists():
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_name):
                return True
        except FileNotFoundError:
            return False

    def uninstall(label, folder=app):
        run("powershell", "-NoProfile", "-File", Path(__file__).with_name("uninstall.ps1"),
            "-Program", folder / "unins000.exe", "-Log", scratch / (label + ".log"), env=env)
        # The uninstaller removes itself from a temporary copy, a moment later.
        for _ in range(50):
            if not folder.exists():
                break
            time.sleep(0.2)
        require(not folder.exists(), "uninstall left the program folder")
        require(not entry_exists(), "uninstall left the Installed apps entry")

    install("fresh")
    same_program(target, program)
    only(modules, [target.name])
    for name, data in licenses.items():
        require((app / name).is_file() and (app / name).read_bytes() == data, f"{name} was not installed")
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_name) as key:
        def value(name):
            return winreg.QueryValueEx(key, name)[0]
        size = len(program) + sum(map(len, licenses.values()))
        require(value("Publisher") == "Dutchman contributors" and value("DisplayVersion") == version
                and value("DisplayName") == "Dutchman Electronics"
                and value("EstimatedSize") * 1024 >= size
                and Path(value("DisplayIcon").strip('"')).is_file(), "the Installed apps entry is incomplete")
    uninstall("uninstall")
    require(not modules.exists(), "uninstall left the empty modules folder")

    # Over a program copied there by hand, beside someone else's file.
    modules.mkdir(parents=True)
    target.write_bytes(OLD)
    (modules / "keep.txt").write_bytes(b"another file")
    install("hand-copy")
    same_program(target, program)
    # Over an earlier setup.
    target.write_bytes(OLD)
    install("upgrade")
    same_program(target, program)
    only(modules, [target.name, "keep.txt"])
    # A copy in use is left alone, and setup says so.
    target.write_bytes(OLD)
    with target.open("rb"):
        busy = subprocess.run([str(installer), *flags, "/DIR=" + str(app),
                               "/LOG=" + str(scratch / "in-use.log")], env=env, timeout=180)
    require(busy.returncode != 0 and target.read_bytes() == OLD, "setup did not stop at a program in use")
    install("after-in-use")
    same_program(target, program)
    uninstall("second-uninstall")
    only(modules, ["keep.txt"])

    # The real folders, only on a disposable build machine.
    real = Path(os.environ["LOCALAPPDATA"]) / "Dutchman/modules" / (NAME + ".exe")
    if os.environ.get("GITHUB_ACTIONS") == "true" and not real.exists():
        plain = {k: v for k, v in os.environ.items() if k != "DUTCHMAN_USER_DIR"}
        install("default-folders", folder=None, environment=plain)
        same_program(real, program)
        default_app = Path(os.environ["LOCALAPPDATA"]) / "Programs/Dutchman Electronics"
        require((default_app / "unins000.exe").is_file(), "the program folder is not the default one")
        uninstall("default-uninstall", default_app)
        require(not real.exists(), "uninstall left the program in the default folder")


def require_both_processors(binary):
    archs = run("lipo", "-archs", binary, capture_output=True, text=True).stdout.split()
    require(sorted(archs) == ["arm64", "x86_64"], f"{binary.name} runs on {archs}, not on arm64 and x86_64")


def check_macos(installer, archive, scratch):
    program = archive_files(archive)[NAME]
    run("hdiutil", "verify", installer)
    # Mounted where Finder mounts it: only there does the window find its background.
    attached = plistlib.loads(run("hdiutil", "attach", "-readonly", "-plist", installer, capture_output=True).stdout)
    mount, = (Path(entry["mount-point"]) for entry in attached["system-entities"] if "mount-point" in entry)
    try:
        visible = sorted(p.name for p in mount.iterdir() if not p.name.startswith("."))
        require(visible == [APP], f"the image must contain one visible installer app, not {visible}")
        require((mount / ".VolumeIcon.icns").is_file(), "missing volume icon")
        # Verify the actual DS_Store rather than accepting a successful hdiutil invocation.
        from ds_store import DSStore
        with DSStore.open(str(mount / ".DS_Store"), "r") as store:
            require(tuple(store[APP]["Iloc"]) == (360, 190), "disk image icon layout is missing")
            require(store["."]["icvp"].get("backgroundImageAlias"), "disk image background layout is missing")
        app = mount / APP
        run("codesign", "--verify", "--deep", "--strict", app)
        with (app / "Contents/Info.plist").open("rb") as file:
            info = plistlib.load(file)
        executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
        helper = app / "Contents/Helpers" / NAME
        for binary in (helper, executable):
            require_both_processors(binary)
        modules = scratch / "scratch modules"
        target = modules / NAME
        run(executable, "--modules-dir", modules)
        same_program(target, program)
        target.write_bytes(OLD)
        run(executable, "--modules-dir", modules)
        same_program(target, program)
        only(modules, [NAME])
        require(os.access(target, os.X_OK), "the installed program cannot be run")

        # A copy of the app whose program carries the download mark.
        marked = scratch / "marked" / APP
        shutil.copytree(app, marked, symlinks=True)
        run("xattr", "-w", "com.apple.quarantine", "0081;00000000;Safari;", marked / "Contents/Helpers" / NAME)
        run(marked / "Contents/MacOS" / info["CFBundleExecutable"], "--modules-dir", modules)
        attributes = run("xattr", target, capture_output=True, text=True).stdout
        require("com.apple.quarantine" not in attributes, "the installed program kept the download mark")

        # A step that fails leaves the old copy and names the file.
        target.write_bytes(OLD)
        modules.chmod(0o555)
        try:
            failed = subprocess.run([str(executable), "--modules-dir", str(modules)],
                                    capture_output=True, text=True, timeout=180)
        finally:
            modules.chmod(0o755)
        require(failed.returncode != 0 and str(target) in failed.stderr and target.read_bytes() == OLD,
                "a failed install must keep the old copy and name the file")
        only(modules, [NAME])

        # Capture if a desktop is present; a denied capture is reported, never passed off as evidence.
        report = scratch / "screenshots.txt"
        try:
            script = ('on run argv\ntell application "Finder"\nactivate\n'
                      'set imageFolder to (POSIX file (item 1 of argv)) as alias\n'
                      'open imageFolder\nreturn id of container window of imageFolder\nend tell\nend run')
            window = run("osascript", "-e", script, mount, capture_output=True, text=True).stdout.strip()
            require(window.isdigit(), "Finder did not return a window id")
            for look, dark in (("light", "false"), ("dark", "true")):
                run("osascript", "-e", 'tell application "System Events" to tell appearance preferences to set dark mode to ' + dark)
                time.sleep(3)
                picture = scratch / f"dmg-window-{look}.png"
                run("screencapture", "-x", "-l", window, picture)
                require(picture.is_file(), "capture did not produce a picture")
            report.write_text("DMG window: captured in light and dark; inspect both pictures. A build machine's Finder may leave out the background: look at the image on a real Mac, too.\n")
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            report.write_text("DMG window screenshot unavailable on this runner: " + str(error) + "\n")
            print("::warning::DMG window screenshot unavailable: " + str(error))
    finally:
        run("hdiutil", "detach", mount)


def check_linux(installer, archive, scratch):
    program = archive_files(archive)[NAME]
    version = archive.name.removeprefix(NAME + "-").rsplit("-", 4)[0]
    with installer.open("rb") as file:
        require(b"gh-releases-zsync|dutchman-cad|dutchman-electronics|latest|" in file.read(3_000_000),
                "the AppImage carries no update information")
    require(installer.with_name(installer.name + ".zsync").is_file(), "missing .zsync")
    unset = ("DUTCHMAN_USER_DIR", "XDG_DATA_HOME", "DISPLAY", "WAYLAND_DISPLAY", "LC_ALL", "LC_MESSAGES")
    base = {k: v for k, v in os.environ.items() if k not in unset}
    base.update(APPIMAGE_EXTRACT_AND_RUN="1", LANG="C.UTF-8")

    reported = run(installer, "--version", env=base, capture_output=True, text=True).stdout
    require(reported.splitlines() == [f"{NAME} {version}"], f"--version through the AppImage says {reported!r}")

    home, data, user = scratch / "home folder", scratch / "data folder", scratch / "user folder"
    cases = [
        ("default", {"HOME": str(home)}, home / ".local/share/dutchman/modules"),
        ("xdg", {"HOME": str(home), "XDG_DATA_HOME": str(data)}, data / "dutchman/modules"),
        ("user-dir", {"HOME": str(home), "DUTCHMAN_USER_DIR": str(user)}, user / "modules"),
    ]
    for label, extra, modules in cases:
        env = dict(base, **extra)
        target = modules / NAME
        # Without arguments, as after a double-click; there is no display, so no dialog.
        run(installer, env=env)
        same_program(target, program)
        require(os.access(target, os.X_OK), "the installed program cannot be run")
        target.write_bytes(OLD)
        run(installer, "--install", env=env)
        same_program(target, program)
        only(modules, [NAME])
        run(installer, "--uninstall", env=env)
        require(not modules.exists(), f"{label}: uninstall left the empty modules folder")
        modules.mkdir(parents=True)
        (modules / "keep.txt").write_bytes(b"another file")
        run(installer, "--install", env=env)
        run(installer, "--uninstall", env=env)
        only(modules, ["keep.txt"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--installer", type=Path, required=True)
    p.add_argument("--archive", type=Path, required=True)
    p.add_argument("--scratch", type=Path, required=True)
    args = p.parse_args()
    args.scratch = args.scratch.resolve()
    args.scratch.mkdir(parents=True, exist_ok=False)
    check = {"win32": check_windows, "darwin": check_macos}.get(sys.platform, check_linux)
    try:
        check(args.installer.resolve(), args.archive.resolve(), args.scratch)
    except Exception as error:
        (args.scratch / "checks.txt").write_text("Installer checks failed: " + str(error) + "\n")
        raise
    digest = hashlib.sha256(args.installer.read_bytes()).hexdigest()
    (args.scratch / "checks.txt").write_text(
        f"{args.installer.name} ({digest}): the installed program matches the archive; all checks passed.\n")


if __name__ == "__main__":
    main()
