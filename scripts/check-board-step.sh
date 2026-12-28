#!/usr/bin/env bash
# Opens every test board's STEP with the readers people will use: SolidCraft's STEP import and
# cadmpeg. The boards are the Altium ones (crates/altium-pcbdoc/tests/boards/*.PcbDoc), the KiCad
# CC0 ones (crates/kicad-pcb/tests/boards/*.kicad_pcb) and the open-hardware KiCad boards by others
# (crates/kicad-pcb/tests/open-hardware/*/*.kicad_pcb). For each it builds the parts package, then
# requires: cadmpeg `check` OK, and SolidCraft, both on importing the STEP and on reopening the
# design it saved from it, sees one closed body whose box is the board's outline size by its
# thickness to 0.001 mm, with no feature error. The CC0 boards of both formats share a 50 x 30 mm
# outline (see their README.txt) of 1.6 mm thickness (Altium four-layer, four-layer-planes,
# plane-polygon-connect, all-features and vias-blind-buried: 1.8122 mm; Altium flex: 0.19 mm, the
# flex stack; KiCad four-layer: 1.2 mm), except Altium offset-pads, 100 x 60 mm; the
# open-hardware boards have the sizes KiCad gives, in their README.txt.
# Each component model the package writes (model-*.step) must pass cadmpeg `check` and, on import
# and on reopening its saved design, be as many closed bodies with a volume as the file has solids
# (one for an extruded body; a STEP model the board embeds may hold several).
#   usage: scripts/check-board-step.sh <dutchman-electronics> <solidcraft-cli> <cadmpeg>
set -euo pipefail
module="$1"; solidcraft="$2"; cadmpeg="$3"
work=$(mktemp -d)
failed=0
# A board written here, by hand from KiCad's published file-format documentation: two plated holes
# of 1.000 mm at x = 24.6 and 25.4 (0.8 apart, so they overlap), and a chain of three at x = 10,
# 10.8 and 11.6 (neighbors overlap, the outer two do not). Each group must be cut as one opening
# and lined with one tube, so the plating holds 2 tubes.
cat > "$work/overlapping-holes.kicad_pcb" <<'KICAD'
(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
  (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
  (net 0 "")
  (footprint "test:Holes" (layer "F.Cu") (at 100 100)
    (pad "1" thru_hole circle (at 24.6 15) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (pad "2" thru_hole circle (at 25.4 15) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (pad "3" thru_hole circle (at 10 15) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (pad "4" thru_hole circle (at 10.8 15) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (pad "5" thru_hole circle (at 11.6 15) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
  )
  (gr_rect (start 100 100) (end 150 130) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts"))
)
KICAD
boards=(crates/altium-pcbdoc/tests/boards/*.PcbDoc crates/kicad-pcb/tests/boards/*.kicad_pcb
        crates/kicad-pcb/tests/open-hardware/*/*.kicad_pcb "$work/overlapping-holes.kicad_pcb")
# Fail loudly if a pattern matched nothing (an unmatched glob stays as its own text).
for board in "${boards[@]}"; do
  [ -e "$board" ] || { echo "::error::no test board at $board"; exit 1; }
done
check_models() {
  local name="$1" dir="$2" model m solids report
  # Each component model the package wrote: cadmpeg check OK, and SolidCraft sees as many bodies
  # as the file has solids, each closed with a volume.
  for model in "$dir"/model-*.step; do
    [ -e "$model" ] || continue
    m=$(basename "$model" .step)
    # Imported models may use BREP_WITH_VOIDS for a solid with internal cavities.
    solids=$(grep -Ec '=[[:space:]]*(MANIFOLD_SOLID_BREP|BREP_WITH_VOIDS|FACETED_BREP)[[:space:]]*\(' "$model" || true)
    if "$cadmpeg" check --json "$model" > "$work/$name.$m.check.json" 2> "$work/$name.$m.check.log" \
      && python3 -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])).get("status") != "ok")' \
        "$work/$name.$m.check.json"; then
      echo "cadmpeg check $m: ok"
    else
      echo "::error::cadmpeg check failed on $name $m"; cat "$work/$name.$m.check.log"; failed=1
    fi
    if ! { "$solidcraft" eval --in "$model" --json-out "$work/$name.$m.solidcraft.json" \
      && "$solidcraft" run --in "$model" --save "$dir/$m.sc" --quiet \
      && "$solidcraft" eval --in "$dir/$m.sc" --json-out "$work/$name.$m.reopened.json"; }; then
      echo "::error::SolidCraft could not open $name $m"; failed=1; continue
    fi
    for report in "$work/$name.$m.solidcraft.json" "$work/$name.$m.reopened.json"; do
    if ! python3 - "$report" "$name $m" "$solids" <<'PY'
import json, sys
report, name, solids = json.load(open(sys.argv[1])), sys.argv[2], int(sys.argv[3])
errors = [t.get("error") for t in report.get("timeline", []) if t.get("error")]
bodies = report.get("bodies", [])
problems = [f"feature error: {e}" for e in errors]
if solids < 1:
    problems.append("the file holds no solid")
if len(bodies) != solids:
    problems.append(f"{len(bodies)} bodies, expected {solids}")
for b in bodies:
    if not b.get("closed"):
        problems.append("a body is not closed")
    if not b.get("volume_mm3", 0) > 0:
        problems.append("a body has no volume")
    print(f"SolidCraft {name} ({sys.argv[1].rsplit('.', 2)[-2]}): closed={b.get('closed')} faces={b.get('faces')} volume={b.get('volume_mm3', 0):.4f} mm3")
if problems:
    print(f"::error::SolidCraft on {name}: " + "; ".join(problems))
    sys.exit(1)
PY
    then failed=1; fi
    done
  done
}
for board in "${boards[@]}"; do
  stem=$(basename "${board%.*}")
  case "$board" in
    *.PcbDoc) name="altium-$stem" ;;
    */open-hardware/*) name="open-$stem" ;;
    *) name="kicad-$stem" ;;
  esac
  dir="$work/$name"
  echo "== $name"
  # The outline's width and height, and the board body's thickness, in mm. A KiCad body is the core
  # KiCad itself exports (docs/kicad-stackup.md): the stack-up's dielectrics and inner copper, or the
  # board thickness less 0.07 mm and 0.01 mm per mask layer present when there is no stack-up.
  # Mixed groups take the core from kicad-step-sizes.json: it depends on each board's mask layers.
  z_from_sizes() { python3 scripts/kicad-step-size.py "$1" | awk '{print $3}'; }
  # A file with several boards names the size of each further one in `more`, as "width height".
  more=()
  case "$name" in
    altium-four-layer|altium-four-layer-planes|altium-plane-polygon-connect|altium-all-features|altium-vias-blind-buried) width=50; height=30; thickness=1.8122 ;;
    altium-flex) width=50; height=30; thickness=0.19 ;;
    altium-offset-pads) width=100; height=60; thickness=1.6 ;;
    kicad-four-layer|kicad-k10-four-layer) width=50; height=30; thickness=1.11 ;;
    kicad-k10-two-boards) width=40; height=30; more=("20 15"); thickness=1.51 ;;
    kicad-text-justify) width=96; height=432; thickness=1.51 ;;
    kicad-text-strings) width=96; height=144; thickness=1.51 ;;
    kicad-text-justify-probe) width=72; height=168; thickness=1.53 ;;
    kicad-text-knockout) width=30; height=20; thickness=1.53 ;;
    kicad-k10-dims-tables) width=180; height=100; thickness=1.51 ;;
    kicad-k10-qr-mask-probes) width=100; height=360; thickness=1.51 ;;
    kicad-k10-qr-small) width=36; height=30; thickness=1.52 ;;
    kicad-k10-qr-encoder) width=156; height=180; thickness=1.52 ;;
    kicad-k10-text-vars) width=100; height=80; thickness=1.51 ;;
    kicad-k10-feature-sweep) width=60; height=40; thickness=1.51 ;;
    kicad-bezier-step) width=80; height=150; thickness=1.51 ;;
    kicad-bezier-circle-threshold) width=60; height=120; thickness=1.51 ;;
    kicad-k10-all-features) width=100; height=70; thickness=1.51 ;;
    kicad-k10-holes-overlap|kicad-k10-holes-turned-overlap|kicad-k10-holes-edge-touch|kicad-k10-holes-point-touch) width=50; height=30; thickness=1.51 ;;
    kicad-k10-text-box) width=90; height=60; thickness=1.51 ;;
    kicad-k10-castellated) width=50; height=30; thickness=1.51 ;;
    kicad-k10-text-upright) width=50; height=30; thickness=1.51 ;;
    kicad-k10-windows-stock) width=40; height=25; thickness=1.51 ;;
    kicad-zone-owner-*) width=50; height=30; thickness=$(z_from_sizes "$stem") ;;
    kicad-rim-glyph-*) width=50; height=30; thickness=$(z_from_sizes "$stem") ;;
    kicad-ring-fit-*) width=50; height=30; thickness=$(z_from_sizes "$stem") ;;
    kicad-rims-*) width=20; height=20; thickness=$(z_from_sizes "$stem") ;;
    kicad-silk-via-*) width=20; height=20; thickness=$(z_from_sizes "$stem") ;;
    kicad-embedded-font-probe) width=120; height=320; thickness=1.51 ;;
    kicad-copper-rule-*) width=20; height=20; thickness=$(z_from_sizes "$stem") ;;
    kicad-silk-*) width=50; height=40; thickness=$(z_from_sizes "$stem") ;;
    kicad-older-*) width=20; height=10; thickness=$(z_from_sizes "$stem") ;;
    kicad-stackup-*-0p8|kicad-stackup-*-0p8-resaved) width=50; height=30; thickness=0.64 ;;
    kicad-stackup-*-2p4|kicad-stackup-*-2p4-resaved) width=50; height=30; thickness=2.24 ;;
    kicad-overlapping-holes) width=50; height=30; thickness=1.51 ;;
    kicad-*)
      if ! size=$(python3 scripts/kicad-step-size.py "$stem"); then failed=1; continue; fi
      read -r width height thickness <<< "$size" ;;
    open-GB-CARTPP-XC) width=80; height=55; thickness=0.91 ;;
    open-Franzininho-DIY) width=51.0675; height=30.03; thickness=1.51 ;;
    # SAVITAR V2 draws two boards: 83.602 x 45.9903, and a long one of 128.8341 x 24.8336, both from
    # their lines and arcs. Four layers with a stack-up: 0.1 + 0.035 + 1.24 + 0.035 + 0.1.
    open-SAVITAR_V2) width=83.602; height=45.9903; more=("128.8341 24.8336"); thickness=1.51 ;;
    # Six copper layers with a stack-up: five dielectrics (0.1, 0.535, 0.1, 0.535, 0.1) and four
    # inner copper layers of 0.035.
    open-tuxkeychain) width=50; height=60; thickness=1.51 ;;
    open-*) echo "::error::no expected size for $name"; failed=1; continue ;;
    *) width=50; height=30; thickness=1.6 ;;
  esac
  "$module" read "$board" --out "$dir" --json > "$work/$name.manifest.json"
  if "$cadmpeg" check --json "$dir/board.step" > "$work/$name.check.json" 2> "$work/$name.check.log" \
    && python3 -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])).get("status") != "ok")' \
      "$work/$name.check.json"; then
    echo "cadmpeg check: ok"
  else
    echo "::error::cadmpeg check failed on $name"; cat "$work/$name.check.log"; failed=1
  fi
  "$solidcraft" eval --in "$dir/board.step" --json-out "$work/$name.solidcraft.json"
  "$solidcraft" run --in "$dir/board.step" --save "$dir/board.sc" --quiet
  "$solidcraft" eval --in "$dir/board.sc" --json-out "$work/$name.reopened.json"
  for report in "$work/$name.solidcraft.json" "$work/$name.reopened.json"; do
  if ! python3 - "$report" "$name" "$thickness" "$width $height" "${more[@]}" <<'PY'
import json, sys
report, name = json.load(open(sys.argv[1])), sys.argv[2]
thickness = float(sys.argv[3])
wanted = [[float(v) for v in size.split()] + [thickness] for size in sys.argv[4:]]
errors = [t.get("error") for t in report.get("timeline", []) if t.get("error")]
bodies = report.get("bodies", [])
problems = [f"feature error: {e}" for e in errors]
if len(bodies) != len(wanted):
    problems.append(f"{len(bodies)} bodies, expected {len(wanted)}")
for b in bodies:
    if not b.get("closed"):
        problems.append("the body is not closed")
    lo, hi = b["bbox"]["min"], b["bbox"]["max"]
    box = [hi[i] - lo[i] for i in range(3)]
    # Each body takes the size nearest to its own, and each size serves one body.
    want = min(wanted, key=lambda w: sum(abs(a - c) for a, c in zip(box, w)), default=None)
    if want is None:
        continue
    wanted.remove(want)
    for axis, size, expected in zip("xyz", box, want):
        if abs(size - expected) > 0.001:
            problems.append(f"{axis} size {size:.4f} mm, expected {expected}")
    print(f"SolidCraft ({sys.argv[1].rsplit('.', 2)[-2]}): closed={b.get('closed')} faces={b.get('faces')} volume={b.get('volume_mm3', 0):.3f} mm3")
if problems:
    print(f"::error::SolidCraft on {name}: " + "; ".join(problems))
    sys.exit(1)
PY
  then failed=1; fi
  done
  check_models "$name" "$dir"
  # The plating (plating.step, when the board has plated holes) holds one tube per hole: cadmpeg
  # check OK, and SolidCraft sees as many bodies as the file has solids, each closed with a volume.
  # altium-one-via and altium-one-plated-pad each have one plated hole, so they must have the file, with 1 tube.
  plating="$dir/plating.step"
  case "$name" in
    altium-one-via|altium-one-plated-pad)
      if [ ! -e "$plating" ]; then
        echo "::error::$name has a plated hole but no plating.step"; failed=1
      elif [ "$(grep -c 'MANIFOLD_SOLID_BREP' "$plating" || true)" != 1 ]; then
        echo "::error::$name plating.step does not hold exactly 1 tube"; failed=1
      fi ;;
    kicad-overlapping-holes)
      # Two groups of overlapping plated holes: one tube round each union.
      if [ ! -e "$plating" ]; then
        echo "::error::$name has plated holes but no plating.step"; failed=1
      elif [ "$(grep -c 'MANIFOLD_SOLID_BREP' "$plating" || true)" != 2 ]; then
        echo "::error::$name plating.step does not hold exactly 2 tubes"; failed=1
      fi ;;
  esac
  if [ -e "$plating" ]; then
    tubes=$(grep -c 'MANIFOLD_SOLID_BREP' "$plating" || true)
    if "$cadmpeg" check --json "$plating" > "$work/$name.plating.check.json" 2> "$work/$name.plating.check.log" \
      && python3 -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])).get("status") != "ok")' \
        "$work/$name.plating.check.json"; then
      echo "cadmpeg check plating: ok"
    else
      echo "::error::cadmpeg check failed on $name plating"; cat "$work/$name.plating.check.log"; failed=1
    fi
    if ! { "$solidcraft" eval --in "$plating" --json-out "$work/$name.plating.solidcraft.json" \
      && "$solidcraft" run --in "$plating" --save "$dir/plating.sc" --quiet \
      && "$solidcraft" eval --in "$dir/plating.sc" --json-out "$work/$name.plating.reopened.json"; }; then
      echo "::error::SolidCraft could not open $name plating"; failed=1; continue
    fi
    for report in "$work/$name.plating.solidcraft.json" "$work/$name.plating.reopened.json"; do
    if ! python3 - "$report" "$name plating" "$tubes" <<'PY'
import json, sys
report, name, tubes = json.load(open(sys.argv[1])), sys.argv[2], int(sys.argv[3])
errors = [t.get("error") for t in report.get("timeline", []) if t.get("error")]
bodies = report.get("bodies", [])
problems = [f"feature error: {e}" for e in errors]
if len(bodies) != tubes:
    problems.append(f"{len(bodies)} bodies, expected {tubes}")
if name == "kicad-overlapping-holes plating":
    # Pair: r=0.5, d=0.8, t=0.025 mm. Each exposed arc sweeps theta =
    # 2*pi - 2*acos(d/(2*r)); its annular band is theta*t*(r-t/2).
    # The two inward bends each add phi*t*t/2, phi=2*atan(0.4/0.3).
    # Pair area = 2*theta*t*(r-t/2) + phi*t*t = 0.1229410818 mm2;
    # The lining spans the KiCad core D = 1.6 - 0.07 - 2*0.01 = 1.51 mm (no stack-up, both mask
    # layers; docs/kicad-stackup.md),
    # so volume = area*1.51 = 0.1856410335 mm3. Check the pair by its x range.
    import math
    theta = 2 * math.pi - 2 * math.acos(0.8)
    phi = 2 * math.atan(0.4 / 0.3)
    want = (2 * theta * 0.025 * (0.5 - 0.025 / 2) + phi * 0.025**2) * 1.51
    pair = [b for b in bodies if abs(b["bbox"]["min"][0] - 124.1) < 0.001]
    if len(pair) != 1 or abs(pair[0].get("volume_mm3", 0) - want) > want * 0.005:
        problems.append(f"merged pair plating volume differs from {want:.9f} mm3")
if name == "kicad-k10-castellated plating":
    import math
    # Four half annuli: each pi*(R^2-r^2)/2, extruded through the 1.51 mm core.
    want = math.pi * (0.5**2 - 0.475**2) / 2 * 1.51
    if len(bodies) != 4:
        problems.append(f"{len(bodies)} partial tubes, expected 4")
    for b in bodies:
        if abs(b.get("volume_mm3", 0) - want) > want * 0.005:
            problems.append(f"partial tube volume differs from {want:.9f} mm3")
for b in bodies:
    if not b.get("closed"):
        problems.append("a body is not closed")
    if not b.get("volume_mm3", 0) > 0:
        problems.append("a body has no volume")
    print(f"SolidCraft {name} ({sys.argv[1].rsplit('.', 2)[-2]}): closed={b.get('closed')} faces={b.get('faces')} volume={b.get('volume_mm3', 0):.6f} mm3")
if problems:
    print(f"::error::SolidCraft on {name}: " + "; ".join(problems))
    sys.exit(1)
PY
    then failed=1; fi
    done
  fi
done
# The standard bodies (`--bodies standard`): the dense board has chip resistors and capacitors,
# SOT-23, SOIC-8, TQFP-32 and 1x4 headers, so the models written for them (a body and its
# leads each) must open as closed solids too, and the package must hold at least one of each kind.
dense="crates/altium-pcbdoc/tests/boards/dense-board.PcbDoc"
dir="$work/altium-dense-board-standard"
echo "== altium-dense-board --bodies standard"
"$module" read "$dense" --bodies standard --out "$dir" --json > "$work/dense-standard.manifest.json"
python3 - "$work/dense-standard.manifest.json" <<'PY' || failed=1
import json, sys
m = json.load(open(sys.argv[1]))
infos = " ".join(n["message"] for n in m["notes"] if n["severity"] == "Info")
leads = [p for p in m["parts"] if p["name"].endswith(" leads")]
missing = [w for w in ("chip resistor", "SOT-23", "SOIC-8", "TQFP-32", "pin header") if w not in infos]
if not leads or missing:
    print(f"::error::dense-board --bodies standard: {len(leads)} lead parts, no note for {missing}")
    sys.exit(1)
print(f"standard bodies: {len(leads)} parts with leads")
PY
check_models "altium-dense-board-standard" "$dir"
# A sphere (an exact SPHERICAL_SURFACE, two hemispherical faces on one closed shell): of radius 1.25 mm it
# must open as one closed body with volume 4/3 pi r^3 = 8.18123 mm3 and a box of 2.5 mm each way
# (to 0.5 percent and 0.001 mm), in SolidCraft on import and on reopening, and pass cadmpeg check.
echo "== generated sphere"
dir="$work/generated-sphere"
mkdir -p "$dir"
cargo run --quiet --release -p board-step --example sphere -- "$dir/model-sphere.step" 1.25
check_models "generated-sphere" "$dir"
for report in "$work/generated-sphere.model-sphere.solidcraft.json" "$work/generated-sphere.model-sphere.reopened.json"; do
  python3 - "$report" <<'PY' || failed=1
import json, math, sys
report = json.load(open(sys.argv[1]))
problems = []
bodies = report.get("bodies", [])
if len(bodies) != 1:
    problems.append(f"{len(bodies)} bodies, expected 1")
else:
    body = bodies[0]
    want = 4 / 3 * math.pi * 1.25 ** 3
    if abs(body.get("volume_mm3", 0) - want) > want * 0.005:
        problems.append(f"volume {body.get('volume_mm3')} mm3, expected {want:.5f}")
    lo, hi = body["bbox"]["min"], body["bbox"]["max"]
    for i, axis in enumerate("xyz"):
        if abs(hi[i] - lo[i] - 2.5) > 0.001:
            problems.append(f"{axis} size {hi[i] - lo[i]:.4f} mm, expected 2.5")
if problems:
    print("::error::SolidCraft on the generated sphere: " + "; ".join(problems))
    sys.exit(1)
print(f"sphere {sys.argv[1].rsplit('.', 2)[-2]}: volume and box as expected")
PY
done
exit $failed
