#!/bin/sh
# Rebuilds the test schematics in crates/kicad-sch/tests/schematics and the netlist KiCad 10.0.9
# writes for each (needs python3 and podman). KiCad runs only as a program, without a network.
set -e
cd "$(dirname "$0")/../.."
out=crates/kicad-sch/tests/schematics
image=docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793
python3 fixtures/kicad-sch/build.py "$out"
podman run --rm --network none --memory 4g --user 0 -v "$PWD/$out:/w:z" -w /w "$image" sh -ec '
  for f in saved-by-kicad/*.kicad_sch; do
    kicad-cli sch upgrade --force "$f"
  done
  for folder in */; do
    name=${folder%/}
    (cd "$name" && kicad-cli sch export netlist "$name.kicad_sch" -o "$name.net")
  done
  find . -name "*.kicad_prl" -delete'
