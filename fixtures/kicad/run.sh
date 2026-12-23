#!/bin/sh
# Rebuilds the test boards in crates/kicad-pcb/tests/boards with KiCad (needs podman): the KiCad 9
# boards under their own names, and the same boards made with KiCad 10 as k10-<name>.
set -e
cd "$(dirname "$0")/../.."
out=crates/kicad-pcb/tests/boards
for v in 9.0 10.0; do
  dir=$out
  [ "$v" = 10.0 ] && dir=$out/k10-work && mkdir -p "$dir"
  podman run --rm --userns=keep-id -v "$PWD:/work:Z" docker.io/kicad/kicad:$v sh -c "
    python3 /work/fixtures/kicad/build_boards.py /work/$dir &&
    python3 /work/fixtures/kicad/fill_zones.py /work/$dir/one-zone.kicad_pcb &&
    python3 /work/fixtures/kicad/fill_zones.py /work/$dir/zone-thermal.kicad_pcb &&
    python3 /work/fixtures/kicad/add_pad_arcs.py /work/$dir/pad-arcs.kicad_pcb &&
    python3 /work/fixtures/kicad/embed_fonts.py /work/$dir/embedded-font.kicad_pcb \"Regular 123=DejaVu Sans Mono\" \"Bold 456=DejaVu Sans Mono\" &&
    python3 /work/fixtures/kicad/add_stackup.py /work/$dir/four-layer-stackup.kicad_pcb /work/fixtures/kicad/stackup-four-layer.sexp"
done
# The boards made only with KiCad 10 (already named k10-<name>).
podman run --rm --userns=keep-id -v "$PWD:/work:Z" docker.io/kicad/kicad:10.0 sh -c "
  python3 /work/fixtures/kicad/build_k10_boards.py /work/$out &&
  python3 /work/fixtures/kicad/fill_zones.py /work/$out/k10-zone-cutout.kicad_pcb &&
  python3 /work/fixtures/kicad/fill_zones.py /work/$out/k10-all-features.kicad_pcb &&
  python3 /work/fixtures/kicad/add_stackup.py /work/$out/k10-all-features.kicad_pcb /work/fixtures/kicad/stackup-all-features.sexp &&
  python3 /work/fixtures/kicad/add_pad_arcs.py /work/$out/k10-all-features.kicad_pcb 1 &&
  python3 /work/fixtures/kicad/embed_fonts.py /work/$out/k10-all-features.kicad_pcb \"TrueType 789=DejaVu Sans Mono\" &&
  python3 /work/fixtures/kicad/build_k10_copper_boards.py /work/$out &&
  python3 /work/fixtures/kicad/build_k10_copper_nets.py /work/$out &&
  python3 /work/fixtures/kicad/fill_zones.py /work/$out/k10-footprint-zone.kicad_pcb &&
  python3 /work/fixtures/kicad/build_k10_drill_boards.py /work/$out &&
  python3 /work/fixtures/kicad/build_k10_zone_settings.py /work/$out &&
  python3 /work/fixtures/kicad/build_k10_zone_unfilled.py /work/$out &&
  python3 /work/fixtures/kicad/build_k10_text_upright.py /work/$out"
# One via of each kind; this board was saved by KiCad 10.0.9, so the image is pinned.
podman run --rm --network none --userns=keep-id -v "$PWD:/work:Z" \
  docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793 \
  python3 /work/fixtures/kicad/build_k10_buried_via.py /work/$out
# The project files KiCad writes beside each board are not needed, except k10-text-vars's and
# k10-all-features's, which hold the project's text variables (written afterwards by
# add_text_vars.py).
rm -f "$out"/*.kicad_pro "$out"/*.kicad_prl "$out"/k10-work/*.kicad_pro "$out"/k10-work/*.kicad_prl
python3 fixtures/kicad/add_text_vars.py "$out"/k10-text-vars.kicad_pro
python3 fixtures/kicad/add_text_vars.py "$out"/k10-all-features.kicad_pro PCB_NUMBER=DN-0100
for f in "$out"/k10-work/*.kicad_pcb; do
  mv "$f" "$out/k10-$(basename "$f")"
done
rmdir "$out"/k10-work

# KiCad's own Gerber export of the pad boards (KiCad 9), and the polygon pad outlines read from
# it: the reader's pad corners are checked against these.
mkdir -p crates/kicad-pcb/tests/gerber
for b in pad-shapes pad-shapes-turned pad-arcs; do
  podman run --rm --userns=keep-id -v "$PWD:/work:Z" docker.io/kicad/kicad:9.0 \
    kicad-cli pcb export gerbers --layers F.Cu,B.Cu --no-protel-ext -o /work/crates/kicad-pcb/tests/gerber/ /work/$out/$b.kicad_pcb
  rm -f crates/kicad-pcb/tests/gerber/*.gbrjob
  for l in F_Cu B_Cu; do
    python3 fixtures/kicad/gerber_corners.py crates/kicad-pcb/tests/gerber/$b-$l.gbr > crates/kicad-pcb/tests/gerber/$b-$l.corners.txt
  done
done

# The ink boxes of the texts on the two text boards, read from KiCad's own Gerber export of their
# silkscreens (only these extents are kept, not the Gerber files, which hold KiCad's letter shapes).
tmp=$(mktemp -d)
for b in text-justify text-strings; do
  podman run --rm --userns=keep-id -v "$PWD:/work:Z" -v "$tmp:/out:Z" docker.io/kicad/kicad:9.0 \
    kicad-cli pcb export gerbers --layers F.SilkS,B.SilkS --no-protel-ext -o /out/ /work/$out/$b.kicad_pcb
  for s in F B; do
    ext=$(python3 fixtures/kicad/gerber_text_extents.py "$tmp/$b-${s}_Silkscreen.gbr")
    # A silkscreen with no text has no extents file.
    [ -n "$ext" ] && echo "$ext" > crates/kicad-pcb/tests/gerber/$b-${s}_Silkscreen.extents.txt
  done
done
true
