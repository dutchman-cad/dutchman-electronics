# Gerber crosscheck

We have prepared a reproducible comparison of Gerber fabrication outputs with
an independent KiCad 10.0.8 STEP export and with our KiCad-reader package.
**Measurements are pending. We have no measured PASS/FAIL results or confirmed
reader bugs from this comparison yet.**

We use only our original CC0 fixtures and KiCad as an executable; we do not use
its source code. We retain companion project settings, export origins, X2 job
files, Excellon drills, and reader notes. Both package reads use the same drawing
options. We compare copper per layer, mask, silkscreen, and substrate caps
(including cutouts and drills). PASS requires boundary Hausdorff ≤ 0.01 mm and
absolute net union-area difference ≤ 0.5% of the reference area. Missing geometry
fails; unavailable measurements remain explicit errors.

## Selected fixtures

| Board | Coverage | Measurement status |
|---|---|---|
| k10-empty-outline | Substrate and empty layers | Not measured |
| k10-one-track-arc-via | Tracks, circular arcs, vias | Not measured |
| k10-one-zone | Filled zone | Not measured |
| k10-zone-cutout | Zone cutouts | Not measured |
| k10-zone-thermal | Thermal connections | Not measured |
| k10-pad-shapes | Pad shapes | Not measured |
| k10-pad-shapes-turned | Rotated pad shapes | Not measured |
| k10-oval-drills | Slots | Not measured |
| k10-castellated | Edge holes | Not measured |
| k10-silkscreen | Text and strokes | Not measured |
| k10-silk-filled | Filled ink | Not measured |
| k10-text-box | Text boxes | Not measured |
| k10-text-vars | Project text variables | Not measured |
| k10-four-layer | Inner copper | Not measured |
| k10-four-layer-stackup | Stackup | Not measured |
| k10-mask-shapes | Mask openings | Not measured |
| k10-copper-shapes | Copper graphics | Not measured |
| k10-outline-shapes | Outline shapes | Not measured |
| k10-all-features | Combined features | Not measured |
| bezier-step | Cubic curves and drawing budget | Not measured |

## Reproduce

With the comparison dependencies installed as described in
[the comparison guide](../tools/layer-compare/README.md):

```sh
python3 tools/layer-compare/gerber_crosscheck.py path/to/dutchman-electronics --output gerber-results
```

We can replace this status document with `gerber-results/results.md` after
reviewing the measurements. That report contains one row per measured board and
layer for both references, with area percentages and Hausdorff distances. The
JSON retains additional body checks and signed difference polygon summaries.
Each failure still needs a cause established from those artifacts; a geometry
mismatch alone does not prove a reader bug.

## Drawing budget investigation

A prior observation reports that `bezier-step` exhausted the package writer's
200,000-point drawing budget, dropping 1,475 drawn areas. We have not reproduced
that observation here. The cap is in the shared package drawing code, rather
than the Gerber parser. The Gerber reader currently represents circular-aperture
straight draws as individual stadium areas; the shared writer charges flattened
boundary points for each area before union. This can charge overlapping round
ends repeatedly. Export draw counts and reader notes are retained to support
investigation. We have not yet measured the required point count or established
whether a path representation would remove the budget failure. We leave the
budget and reader behavior unchanged until those measurements are available.
