#!/bin/sh
# Exports our own CC0 boards as GenCAD into crates/gencad/tests/boards, with KiCad 10.0.9 run as a
# program. README.txt in that folder describes the files. Needs podman.
# Usage: fixtures/gencad/export.sh <new empty work folder>
set -eu
work=$1
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$root/crates/gencad/tests/boards
image=docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793
mkdir -p "$work"
[ -z "$(ls -A "$work")" ] || { echo "$work is not empty" >&2; exit 1; }

for board in k10-all-features k10-bare-openings k10-buried-via k10-copper-nets k10-empty-outline \
    k10-four-layer k10-mask-faces k10-one-bottom-resistor k10-one-resistor k10-one-thru-hole-pads \
    k10-one-track-arc-via k10-one-zone k10-outline-shapes k10-oval-drills k10-pad-shapes \
    k10-pad-shapes-turned k10-padstack k10-round-drill-offset; do
    cp "$root/crates/kicad-pcb/tests/boards/$board.kicad_pcb" "$work/"
done
cp "$out"/sources/*.kicad_pcb "$work/"

cat > "$work/run.sh" <<'EOF'
set -eu
for f in *.kicad_pcb; do
    kicad-cli pcb export gencad -o "${f%.kicad_pcb}.cad" "$f"
done
for b in k10-one-bottom-resistor k10-oval-drills; do
    kicad-cli pcb export gencad --flip-bottom-pads -o "$b.flip.cad" "$b.kicad_pcb"
done
b=k10-bare-openings
kicad-cli pcb export gencad --unique-pins -o "$b.pins.cad" "$b.kicad_pcb"
b=k10-one-bottom-resistor
kicad-cli pcb export gencad --unique-footprints -o "$b.shapes.cad" "$b.kicad_pcb"
b=gencad-origin
kicad-cli pcb export gencad --use-drill-origin -o "$b.used.cad" "$b.kicad_pcb"
kicad-cli pcb export gencad --use-drill-origin --store-origin-coord -o "$b.stored.cad" "$b.kicad_pcb"
EOF
podman run --rm --network none --memory 4g --user 0 -v "$work":/w:z -w /w "$image" sh run.sh
cp "$work"/*.cad "$out/"
