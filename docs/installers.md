# Building the release installers

The release workflow builds the six archives and `release.json` as before. Dutchman and other
updaters read those, so their names and contents stay as they are, and `release.json` lists the
archives only. Beside them, each release has installers for people:

- `dutchman-electronics-<version>-windows-setup.exe`
- `dutchman-electronics-<version>-macos.dmg`
- `dutchman-electronics-<version>-x86_64.AppImage` and `-aarch64.AppImage`, each with a `.zsync`

Each of them has its own `.sha256`. Every installer puts one program, taken from the finished
archive of its system, into Dutchman's per-user modules folder:

| System | File |
|---|---|
| Windows | `%LOCALAPPDATA%\Dutchman\modules\dutchman-electronics.exe` |
| macOS | `~/Library/Application Support/Dutchman/modules/dutchman-electronics` |
| Linux | `${XDG_DATA_HOME:-$HOME/.local/share}/dutchman/modules/dutchman-electronics` |

If `DUTCHMAN_USER_DIR` holds an absolute path, the folder is `modules` inside it, as in Dutchman.
Dutchman compares this copy with the one it includes and runs the newer one. No installer changes PATH.

The publish job runs `scripts/release.py check-set`, which requires exactly the expected file names.
Pull requests that touch the installers build and check everything without publishing.

## Windows

`scripts/installers/windows.ps1` unpacks the Windows zip and compiles `windows.iss` with the Inno
Setup 6 that the build machine has; nothing is downloaded. The Inno Setup License permits free use,
and compiled installers may be distributed without royalties (https://github.com/jrsoftware/issrc).
The compiler version is printed in the build log.

Setup runs as the current user. License texts, the icon, and the uninstaller go to
`%LOCALAPPDATA%\Programs\Dutchman Electronics`. If the installed program is in use, setup retries,
then names the file and asks to close Dutchman. Uninstalling removes our files, and the modules
folder only when it is empty. The wizard is in English and German. With Inno Setup 6.6 or later it
follows the system's light or dark mode.

## Mac

`scripts/installers/macos.py` takes the universal program from `macos-universal.tar.gz` into
**Install Dutchman Electronics.app**, a small universal app (`Install.swift`), signed ad hoc. The app
copies the program under a temporary name, makes it executable, removes the download mark from that
copy, runs it with `--version`, and renames it over the old one. A failed step leaves the old copy.
`--modules-dir DIR` does the same into another folder, without dialogs, for the checks.

The disk image holds only that app. Its layout is made with dmgbuild, which needs no Finder, and a
missing layout fails the build. The window has no Applications link, because there is nothing to drag.
Its background gives the first-open steps.

### Pinned tools

`scripts/installers/install-dmgbuild.py` installs dmgbuild, ds-store, and mac-alias (all MIT
license) into a virtual environment of the build. The exact versions and SHA256 sums of their wheels
are in [scripts/installers/dmgbuild-lock.json](../scripts/installers/dmgbuild-lock.json); pip refuses
any other file and resolves nothing else.

## Linux

`scripts/installers/package-appimage.sh` packages the program of a Linux tarball with
`scripts/installers/AppRun`. appimagetool and the AppImage runtime are pinned by version and SHA256.
The update information points at the latest release's `.zsync` of the same processor.

Without arguments the AppImage installs the module and shows the result with zenity, kdialog,
xmessage, or notify-send, whichever is there first. `--install` and `--uninstall` do the same from a
terminal. Any other arguments go to the module unchanged.

## Checks and pictures

`scripts/installers/check.py` runs each finished installer in scratch folders: a fresh install,
over an older copy, and removal where there is an uninstaller. The installed program must equal the
one in the archive byte for byte. A failed check fails the build.

On Windows, `scripts/installers/with-dutchman.ps1` also installs the published Dutchman and the last
release of this module, runs setup over it, and lets Dutchman read a board with the new module.

Pictures are saved in the `installer-report-*` artifacts: the Windows wizard pages (English light,
English dark, German), the disk image window (light and dark), and the Linux dialog on a virtual
screen (English and German). A machine without a usable desktop records why in `screenshots.txt`.
Look at the pictures before a release, and try first opening on a real Windows PC and a real Mac.

The artwork sources are in [assets/installers](../assets/installers/README.md).
