#!/bin/sh
# Makes crates/gerber/tests/fab-set from the board that build_k10_fab_set.py writes. KiCad runs only
# as a program, in its own container image, without a network. Run it in an empty folder:
#
#     python3 REPO/fixtures/kicad/build_k10_fab_set.py k10-fab-set.kicad_pcb
#     sh REPO/fixtures/kicad/export_k10_fab_set.sh
set -eu
image=docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793
mkdir -p full plain placements
podman run --rm -i --network none --memory 4g --user 0 -v "$PWD:/w:z" -w /w "$image" sh -eu <<'IN'
b=k10-fab-set
kicad-cli pcb export gerbers -o full/ $b.kicad_pcb
kicad-cli pcb export drill --format excellon --excellon-separate-th --generate-map --map-format gerberx2 -o full/ $b.kicad_pcb
kicad-cli pcb export pos --format gerber --side front -o full/$b-top-pos.gbr $b.kicad_pcb
kicad-cli pcb export pos --format gerber --side back -o full/$b-bottom-pos.gbr $b.kicad_pcb
kicad-cli pcb export gerbers --no-x2 --no-netlist -o plain/ $b.kicad_pcb
kicad-cli pcb export drill --format excellon --excellon-separate-th -o plain/ $b.kicad_pcb
kicad-cli pcb export ipcd356 -o plain/$b.d356 $b.kicad_pcb
pos() { out=$1; shift; kicad-cli pcb export pos -o "$out" "$@" $b.kicad_pcb; }
pos plain/$b.pos --units mm
pos placements/$b-in.pos --units in
pos placements/$b-neg.pos --units mm --bottom-negate-x
pos placements/$b-origin.pos --units mm --use-drill-file-origin
pos placements/$b-mm.csv --format csv --units mm
pos placements/$b-in.csv --format csv --units in
pos placements/$b-neg.csv --format csv --units mm --bottom-negate-x
IN
# A set without any attribute: KiCad still writes them as comments.
rm -f plain/*.gbrjob
for file in plain/*.g* plain/*.drl; do
    sed -i -e '/^G04 #@! /d' -e '/^; #@! /d' "$file"
done
