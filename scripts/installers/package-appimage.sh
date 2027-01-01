#!/usr/bin/env bash
# Packages one Linux release archive as an AppImage with update information:
#
#   scripts/installers/package-appimage.sh <target> <version> <archive.tar.gz> <icon-256.png>
#
# Takes the program and the license texts from the finished archive and writes, in dist/:
#   dutchman-electronics-<version>-<arch>.AppImage         (<arch> is x86_64 or aarch64)
#   dutchman-electronics-<version>-<arch>.AppImage.zsync   for delta updates
#   each with its .sha256
# scripts/installers/AppRun says what the AppImage does when started. Prints its file name.
#
# appimagetool and its runtime are downloaded from their official releases, pinned by version and
# SHA-256, into $APPIMAGE_TOOLS (default target/appimage-tools). Needs curl, squashfs-tools,
# zsyncmake (the zsync package) and file.
set -euo pipefail

if [[ $# -ne 4 ]]; then
  sed -n '2,15p' "$0" >&2
  exit 2
fi
target=$1 version=$2
archive=$(readlink -f "$3")
icon=$(readlink -f "$4")
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

APPIMAGETOOL_VERSION=1.9.1
RUNTIME_VERSION=20251108
case "$target" in
  x86_64-unknown-linux-gnu)
    arch=x86_64
    tool_sha=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64-unknown-linux-gnu)
    arch=aarch64
    tool_sha=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_sha=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *) echo "No AppImage for $target" >&2; exit 2 ;;
esac
for program in curl zsyncmake file mksquashfs; do
  command -v "$program" > /dev/null || { echo "$program is needed" >&2; exit 1; }
done

tools=$(mkdir -p "${APPIMAGE_TOOLS:-target/appimage-tools}" && cd "${APPIMAGE_TOOLS:-target/appimage-tools}" && pwd)
fetch() { # <url> <file> <sha256>
  if [[ ! -f $tools/$2 ]]; then
    curl -fsSL --retry 3 -o "$tools/$2.part" "$1"
    mv "$tools/$2.part" "$tools/$2"
  fi
  echo "$3  $tools/$2" | sha256sum --check --strict - >&2
}
fetch "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$arch.AppImage" \
  "appimagetool-$APPIMAGETOOL_VERSION-$arch.AppImage" "$tool_sha"
fetch "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-$arch" \
  "runtime-$RUNTIME_VERSION-$arch" "$runtime_sha"
chmod +x "$tools/appimagetool-$APPIMAGETOOL_VERSION-$arch.AppImage"

work="dist/appimage-$arch"
appdir="$work/DutchmanElectronics.AppDir"
rm -rf "$work"
mkdir -p "$work/archive" "$appdir/usr/bin" "$appdir/usr/share/applications" \
  "$appdir/usr/share/icons/hicolor/256x256/apps" "$appdir/usr/share/licenses/dutchman-electronics"
tar -xzf "$archive" -C "$work/archive" --strip-components=1
install -m755 "$work/archive/dutchman-electronics" "$appdir/usr/bin/dutchman-electronics"
rm "$work/archive/dutchman-electronics" "$work/archive/README.md"
rm -f "$work/archive/INSTALL.md"
cp "$work"/archive/* "$appdir/usr/share/licenses/dutchman-electronics/"
desktop=scripts/installers/dutchman-electronics.desktop
install -m755 scripts/installers/AppRun "$appdir/AppRun"
install -m644 "$desktop" "$appdir/dutchman-electronics.desktop"
install -m644 "$desktop" "$appdir/usr/share/applications/dutchman-electronics.desktop"
install -m644 "$icon" "$appdir/dutchman-electronics.png"
install -m644 "$icon" "$appdir/usr/share/icons/hicolor/256x256/apps/dutchman-electronics.png"
ln -s dutchman-electronics.png "$appdir/.DirIcon"

name="dutchman-electronics-$version-$arch.AppImage"
rm -f "dist/$name" "dist/$name.zsync"
# Update information: AppImageUpdate fetches only the changed blocks of the newest published
# release, through the .zsync attached beside each AppImage. Extract-and-run needs no FUSE (CI
# containers); appimagetool writes the .zsync into its working directory.
update="gh-releases-zsync|dutchman-cad|dutchman-electronics|latest|dutchman-electronics-*-$arch.AppImage.zsync"
(cd dist && ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 \
  "$tools/appimagetool-$APPIMAGETOOL_VERSION-$arch.AppImage" --no-appstream \
  --runtime-file "$tools/runtime-$RUNTIME_VERSION-$arch" -u "$update" "../$appdir" "$name" >&2)
[[ -s dist/$name.zsync ]] || { echo "appimagetool wrote no $name.zsync" >&2; exit 1; }
rm -rf "$work"

python3 scripts/release.py checksum "dist/$name" "dist/$name.zsync"
echo "$name"
