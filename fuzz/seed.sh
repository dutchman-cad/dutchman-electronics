#!/bin/sh
# Fills fuzz/corpus/<target>/ with our own test boards, so the fuzzers start from valid files.
# Usage: fuzz/seed.sh [largest-seed-in-bytes]   (default 200000: a mutated big file is slow)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
max=${1:-200000}
corpus=${FUZZ_CORPUS_DIR:-"$here/corpus"}

put() { # target file
    mkdir -p "$corpus/$1"
    size=$(wc -c < "$2")
    [ "$size" -le "$max" ] || return 0
    cp "$2" "$corpus/$1/$(basename "$2")"
}

# A few boards larger than the cap are the only ones of ours with a kind of record (see
# docs/fuzz-seeds.md). They fit in three times the cap.
put_large() { # target file
    small=$max
    max=$((max * 3))
    put "$1" "$2"
    max=$small
}

for f in "$root"/crates/altium-pcbdoc/tests/boards/*.PcbDoc \
         "$root"/crates/altium-pcbdoc/tests/boards/*/*.PcbDoc; do
    [ -f "$f" ] || continue
    put altium_pcbdoc "$f"
    put package_build "$f"
done
put_large altium_pcbdoc "$root/crates/altium-pcbdoc/tests/boards/one-dejavu-italic-text.PcbDoc"
for f in "$root"/crates/altium-pcbdoc/tests/boards/*.PrjPcb \
         "$root"/crates/altium-pcbdoc/tests/boards/*/*.PrjPcb; do
    [ -f "$f" ] && put altium_project "$f"
done
for f in "$root"/crates/kicad-pcb/tests/boards/*.kicad_pcb \
         "$root"/crates/kicad-pcb/tests/open-hardware/*/*.kicad_pcb; do
    put kicad_pcb "$f"
    # A small file, but its 168 QR codes come close to our work limit on purpose: with the fuzzer's
    # memory checks, drawing it twice takes longer than the 10 seconds that count as a hang.
    case "$f" in
        */k10-qr-encoder.kicad_pcb) continue ;;
    esac
    put package_build "$f"
done
put_large kicad_pcb "$root/crates/kicad-pcb/tests/boards/embedded-font-probe.kicad_pcb"
# The target reads the same bytes as a board and as the project file beside one.
for f in "$root"/crates/kicad-pcb/tests/boards/*.kicad_pro; do
    [ -f "$f" ] && put kicad_pcb "$f"
done

# Schematics: one file each, which stands for the first file and for every sheet it names.
find "$root/crates/kicad-sch/tests/schematics" -name '*.kicad_sch' | sort | while read -r f; do
    put kicad_sch "$f"
done

for f in "$root"/crates/tscircuit-json/tests/boards/*.json \
         "$root"/crates/tscircuit-json/tests/boards/feature-sweep/*.json; do
    [ -f "$f" ] && put tscircuit_json "$f"
done

# Fonts: the TrueType files we ship for the social images (all open-licensed).
mkdir -p "$corpus/truetype_text"
for f in "$root"/assets/social/fonts/*.ttf; do
    [ -f "$f" ] && cp "$f" "$corpus/truetype_text/"
done

# Gerber sets have a framing header; copying raw files would consume their first
# bytes as names and lengths. Keep each fixture intact as the last (only) file.
# Use a relative-path seed name so equal basenames in different sets do not collide.
mkdir -p "$corpus/gerber_set"
seed_gerber() {
    [ -f "$1" ] || return 0
    case "$1" in
        *.txt|*.md) return 0 ;;
    esac
    size=$(wc -c < "$1")
    [ "$size" -le "$max" ] || return 0
    name=$(basename "$1")
    [ "${#name}" -le 255 ] || return 0
    key=$(printf '%s' "${1#"$root/crates/gerber/tests/"}" | tr '/' '_')
    {
        printf '\000\011\000\000\000'
        printf '%b' "\\$(printf '%03o' "${#name}")"
        printf '%s' "$name"
        cat "$1"
    } > "$corpus/gerber_set/$key"
}
for f in "$root"/crates/gerber/tests/design-set/* \
         "$root"/crates/gerber/tests/boards/* \
         "$root"/crates/gerber/tests/boards/*/* \
         "$root"/crates/gerber/tests/boards/*/*/*; do
    seed_gerber "$f"
done

# Recursive single-file readers, complete ODB++ and LibrePCB projects and archives, whole Gerber
# sets in archives, neutral format examples, our boards for neutral conversion, and the record
# streams of the Altium boards.
python3 "$here/seed_readers.py" "$root" "$corpus" "$max"
