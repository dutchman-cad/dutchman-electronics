# Nanometer placement and union measurements

We measured the right-justified `0.1uF` on our CC0 `text-strings` board with
KiCad 10.0.8 as a tool. The text anchor is (136, 184) mm in the file,
height 1.5 mm, pen 0.2 mm. Coordinates below are integer nanometers in
KiCad's file frame (Y down), rather than the neutral model's Y-up frame.
No KiCad source was consulted. The initial observations below precede the placement fix described in
"Placement follow-up". They do not establish an exact integer union.

## Stroke ends

`GetEffectiveTextShape().GetSubshapes()` gives the dot's five segments:

| Start | End |
|---|---|
| (131439850, 184540671) | (131511279, 184612100) |
| (131511279, 184612100) | (131439850, 184683528) |
| (131439850, 184683528) | (131368422, 184612100) |
| (131368422, 184612100) | (131439850, 184540671) |
| (131439850, 184540671) | (131439850, 184683528) |

Before the placement fix, the formulas gave the first point as
(131439071.42857143, 184540671.42857143). Rounding it once gives
(131439071, 184540671), still 779 nm left of KiCad. The baseline point's
Y is 184683528.57142857: nearest-integer rounding gives 184683529,
where KiCad gives 184683528. On the centered size-1 version, the old top dot
point's Y is 136359580.95238096; KiCad gives 136359580. These cases rule
out simply rounding the existing placement once at the end. They do not
by themselves establish a universal truncation rule, particularly after
rotation or mirroring.

## Caps and union

We made five graphic segments with exactly the measured ends and pen,
converted each to a polygon with 0.005 mm error, appended them to a polygon
set and simplified it. Each segment has 20 vertices; the united dot has 36.
The actual text layer's united dot also has 36 vertices, but some of its
intermediate straight-edge vertices differ from the five-segment union.
Thus a matching vertex count alone does not establish the matching ring.

Examples from the text layer's ring include:

- (131495407, 184457523) and (131495412, 184457528), 7.071 nm apart;
- (131459359, 184781607) and (131459358, 184781607), 1 nm apart;
- (131469916, 184446965), partway along a cap edge.

The harness reference STEP has edge ends at (131495412, 184457528),
(131469916, 184446965), (131594427, 184556543), and
(131459358, 184781607). This confirms that those tiny crossings survive
into the writer's choice of edges; they are not merely display tessellation.

Sampling caps directly in board coordinates and rounding once matches all
20 vertices of the first measured segment, but leaves errors of 1 nm in
other segments. Rounding canonical cap offsets before rotating them matches
four segments exactly; the third still has 1 nm coordinate differences.
We did not adopt either incomplete rule.

## Full comparison

The `union-snap-0812` experiment rounded the existing stroke ends and cap
vertices to whole nanometers before the existing union. It did not implement
an integer-nanometer union. In that experiment we restored the renderer because rounding alone did not
resolve the target rows. The established
baseline is **336 PASS / 6 FAIL over 342 rows**; the three target rows
remain unresolved. The full experiment also finished at **336 PASS / 6 FAIL**, with the same
six failing rows and no new failing row. Results are frozen under
`LAYERS-union-snap-0812.md` and `results-union-snap-0812/` in the harness. We added no dependency.

## Placement follow-up

We isolated placement from cap and union geometry by measuring
`GetEffectiveTextShape()` directly on our CC0 `text-strings`, `text-justify`,
`text-justify-probe`, `k10-text-upright`, and `k10-text-vars` boards. We also
varied H, HH and 0.1uF at 1 and 1.5 mm, left/center/right and top/center/bottom,
0/30/90/150 degrees, mirrored and ordinary, and italic and ordinary.
The reproducible controlled sweep contains 1,728 texts, including bold with
explicit thickness. Its endpoints agree
with the following rule in an independent arithmetic reconstruction.

For each glyph, we round its library advance times size/1050 to the nearest
whole nanometer. We add those integer advances, rather than rounding the
sum of fractional advances. Center justification uses the integer half-width
(truncated toward zero); left uses minus trunc(file thickness in nm / 1.52),
and right uses width plus that same integer offset. Bold with an explicit
thickness leaves placement unchanged. Italic adds the existing shear before
rotation; mirroring negates local X. The baseline retains its fractional
nanometers through rotation. We translate to board coordinates and truncate
each final coordinate toward zero, including at negative board coordinates.
We do not round individual stroke coordinates before rotation.

The side offset at 1.5 mm / 0.2 mm is 131578 nm, rather than the previous
fitted 132357.143 nm. Together with the per-glyph advances this puts the first
dot point at (131439850, 184540671), and its baseline at Y=184683528.
No ink-bounds width or new glyph shape is needed. Merely computing in mm
and multiplying back to nm introduces 1 nm errors at integer boundaries;
we calculate the KiCad path in nm and convert only the finished points to mm.

`fixtures/kicad/stroke_ends_probe.py` reproduces the observations using the
installed program. The committed endpoint JSON contains 1,945 observations (64,384 endpoints): the
complete controlled sweep, single-line observations from
all five boards, and signed-anchor probes. Multiline placement remains outside this exactness claim. Tests use
the measured integer endpoints directly; no existing expected coordinates
were changed or regenerated from our renderer. We consulted no KiCad source.

For signed anchors near zero we evaluate a single-line Y coordinate from
its box origin: in the file frame it is `(glyph_y + 1100) * size_nm / 1050
- vertical_share * 1.17 * size_nm - 0.052 * thickness_nm`, where share is
0, 0.5 or 1. Multiplication precedes division. Separating this expression
into a baseline and a glyph displacement introduces cancellation at exact
integer coordinates, such as Y=-387900 nm. The signed-anchor tests cover
this arithmetic ordering as well as truncation toward zero.

The effective-shape comparison excludes adjacent identical points: the CC0
slash glyph ends with a repeated point, while the program's effective shape
contains only its nonzero segment. This normalization changes no position
or glyph advance.

## Follow-up union comparison

We tested a direct integer-nanometer union using the integer interface of
`i_overlay` (the solver already used transitively by `geo`), with raw caps
sampled in board coordinates and rounded to nm. This differs from the old
`union-snap-0812` experiment: intersections were computed on the integer grid,
without the floating interface's adaptive coordinate conversion. We removed
this experiment and its direct dependency because it still failed all three
targets. The whole-layer run was stopped after the target result was known.

| Target | Placement only, worst mm | Integer union, worst mm | Result |
|---|---:|---:|---|
| text-strings, silk top | 0.011537412 | 0.011343890 | FAIL |
| k10-text-vars, silk top | 0.011581050 | 0.011580674 | FAIL |
| k10-text-vars, silk bottom | 0.011488450 | 0.011487743 | FAIL |

Target outputs are frozen separately under `targets-union-nm-1202c` and
`targets-placement-nm-1202d` in the comparison harness. The remaining target
errors are polygon/cap/STEP-outline geometry; an integer grid alone does not
reproduce the tiny union crossings and the writer's edge selection described
above. We retain no cap or union change.

The Rust regression test initially exposed 1 nm errors in an intermediate
implementation that computed through mm. The final test suite could not
start within the lane's queue allowance and was canceled. The independent
arithmetic reconstruction matches all recorded endpoints; final Rust tests
and clippy still require dispatcher CI. Direct formatting of the changed
Rust files and the whitespace check pass. We do not claim a final Rust test
pass or an exact multiline placement rule.

The full `placement-nm-1202d` snapshot finishes at **336 PASS / 6 FAIL over
342 rows**, with identical row keys and **no baseline PASS lost** compared
with `union-snap-0812`. The same six rows fail. We therefore keep the
placement fix alone. Frozen outputs: `LAYERS-placement-nm-1202d.md` and
`results-placement-nm-1202d/` in the harness.

The separate rim-count metric worsens from 77 to 78 failures:
`text-knockout` silk top exports 743 arcs versus the baseline's 745. That
row still passes the area/distance comparison. We report this remaining
geometry limitation rather than treating the unchanged PASS total as an
improvement in every metric.

The frozen binary predates the final arithmetic-order refinement for signed
anchors near zero and the expanded endpoint test data. The direct endpoint
reconstruction covers that refinement; final Rust execution remains for CI.

## H geometry verification

We verified the disputed STEP-derived H readings against KiCad 10.0.8's
`GetEffectiveTextShape()` at sizes 1 and 2 mm, pens 0.15 and 0.3 mm,
left and center anchors, for H, Hg, HH and HHHH. The program agrees with
our placement: size 1/pen 0.3 has first-stem X=0.435463 mm, rather than
the older STEP estimate 0.4379 mm. We correct the test expectations and
add 656 measured endpoints without changing the original 64,384.
[The derivation](kicad-h-geometry-derivation.md) records the raw stem ends,
reproduction command and pen coverage. It also qualifies the earlier sweep:
setting bold changed its stored pen from 0.15 to 0.2 or 0.3 mm; it was not
an independent pen-width sweep with explicit thickness held constant.

## Canonical-capsule retry after endpoint placement

We re-evaluated the five previously measured dot segments above, using their
integer endpoints and the 100 recorded graphic-segment polygon vertices.
A canonical-capsule reconstruction matches **20/20 vertices on each of the
five segments (100/100 total)**, compared as unordered integer coordinate
pairs. This is an arithmetic comparison with the existing observations, not
an additional successful run of the installed program.

The candidate construction, in the file frame (Y down), is:

1. Order the endpoints lexicographically by X, then Y; call them A and B.
2. Set the canonical length to `round(hypot(B.x - A.x, B.y - A.y))` nm.
3. Construct the horizontal capsule from `(0, 0)` to `(length, 0)`, using
   the existing half-step cap sampling and tangent points. Round each cap
   offset to integer nm **before** adding the canonical center's X.
4. Rotate each complete canonical vertex by `atan2(B.y - A.y, B.x - A.x)`,
   round each resulting coordinate to integer nm, then translate by A.

The rounded lengths, in the segment order above, are 101016, 101015,
101014, 101015 and 142857 nm. For the third segment, A is
(131368422, 184612100), B is (131439850, 184683528), and the unrounded
length is 101014.446333185435 nm. Rounding the complete capsule and
ordering its ends resolves the earlier 1 nm residue in this example;
rotating independently rounded cap offsets about the original endpoints
had left that residue. Translating a rotated rounded length alone still
recovers B exactly in all five examples, so checking only the endpoints
would not distinguish these constructions.

This does **not** establish a general cap rule. The observations cover one
pen width (200000 nm) and five segments, including repeated directions.
Odd pen widths, signed coordinates, other angles, endpoint reversal and
zero-length strokes still need controlled observations. We prepared a
1,680-case angle/width/reversal sweep plus the five dot segments, but the
build queue started no lane job during approximately five minutes of
waiting overall; we canceled the pending probe under the lane queue rule.
The candidate renderer and its unexecuted regression test were removed.

At the first handoff we retained only this reconstruction because the queue
allowance expired. The executable follow-up below supersedes that handoff.


## Executable canonical-cap comparison

We implemented the canonical reconstruction in the KiCad raw text-stroke
path and ran its Rust regression against the recorded segment polygons.
All **100/100 cap vertices match**. Reversing the measured endpoints keeps
the same capsule. Other drawing paths, including Altium, keep their existing
stroke construction; we do not change the chord or circle passes.

We also implemented a direct integer-nanometer union with `i_overlay` 4.5.2,
the MIT/Apache-2.0 solver already used transitively by `geo`. We preserved
input and output collinear points and translated coordinates into a bounded
integer frame. The fast Rust dot check failed: **39 vertices versus KiCad's
36**, with only 28 coordinate pairs shared. Examples are (131495413,
184457529) versus (131495412, 184457528), and (131469917, 184446965)
versus (131469916, 184446965). Matching the capsule inputs does not establish
matching intersection rounding or edge splitting. We do not change the
recorded expected ring to make this check pass.

The immutable full comparison snapshots are `unionr-caps-1912` (canonical
caps plus integer union) and `unionr-caps-only-1914` (canonical caps with the
existing union). Both build directly in the comparison harness.

The integer-union snapshot completed with DONE status 0: **336 PASS / 6 FAIL
across 342 identical row keys**, no baseline PASS lost or gained, and 77
rim-count failures. Its target distances are 0.011343521 mm (`text-strings`
top), 0.200000000 mm (`k10-text-vars` top), and 0.011487743 mm
(`k10-text-vars` bottom). The top variables row's area difference increases
to 0.507867%; the unchanged PASS count therefore hides a substantial
regression inside an already failing row. We removed the integer-union
implementation and its direct dependency.

We compared complete output-file SHA-256 maps against the frozen
`union-final-1008` binary for our CC0 Altium `all-features`, `stroke-fonts`
and `dense-board` fixtures. All **72 files are byte-identical** (37, 2 and
33 files respectively), including manifests and STEP files. This check is
limited to those three boards. The remote work job obtained no slot, so we
used one local process at low CPU priority with a 4 GB memory limit.

The caps-only snapshot also completed with DONE status 0: **336 PASS /
6 FAIL over 342 identical row keys**, no baseline PASS lost or gained,
and 77 rim-count failures (the baseline count). We retain the exact measured
cap construction and its regression tests, with the existing union and no
new dependency. All three target distances improve slightly, but remain
above the 0.01 mm limit:

| Target | Baseline worst mm | Caps only worst mm | Caps only area difference % | Result |
|---|---:|---:|---:|---|
| text-strings, silk top | 0.011537412 | 0.011343521 | 0.004386900 | FAIL |
| k10-text-vars, silk top | 0.011581050 | 0.011580297 | 0.015650224 | FAIL |
| k10-text-vars, silk bottom | 0.011488450 | 0.011487743 | 0.010721728 | FAIL |

This is the best measured non-regressing state from these two variants,
not completion of the three target rows. The missing piece remains exact
polygon intersection/splitting behavior; we have not reproduced KiCad's
36-vertex ring. Frozen reports and row data are `LAYERS-unionr-caps-1912.md`,
`results-unionr-caps-1912/`, `LAYERS-unionr-caps-only-1914.md` and
`results-unionr-caps-only-1914/` in the comparison harness. The caps-only
release snapshot precedes an additional test-only reversal/invalid-input
check; the production Rust code is identical.

Final validation: clippy over all targets with warnings denied passes through
the build queue, and direct Rust formatting checks pass for the whole changed
crate (library, binary, tests and examples). The full crate test job obtained
no slot during 60 minutes and was canceled. The earlier measured-cap Rust
test did execute and pass; all test targets compile under clippy, but we do
not claim execution of the final full suite. No existing test expectation
was changed.

## Frozen-overlay follow-up

We checked the CI mismatch on `one-thru-hole-pads` overlay by overlay.
The byte window ends the `Finish top` object and begins the `Silkscreen top`
object: the changed ring belongs to the footprint's `J1` reference text.
All eight other overlays, including both finishes and both copper/pad
pairs, remain byte-identical. All five `via-default-open` overlays also
remain byte-identical. The canonical capsule function is already reached
only for KiCad silkscreen stroke text, so we retain the copper path.

We update only the J1 silkscreen expectation. Its two rings change from
80/55 to 79/54 vertices; the first now starts at
(124.019298, -115.565094) mm. The recorded KiCad 10.0.8 STEP comparison
for this board passes, with silkscreen area difference 0.011814506% and
worst outline distance 0.000478469 mm. This supports the text update;
it does not establish a new track or pad cap rule. The regression compares
each overlay separately so its failure names the geometry that changed.

We also remeasure the board directly with KiCad 10.0.8 using
`fixtures/kicad/stroke_caps_probe.py <path-to-one-thru-hole-pads.kicad_pcb>`
inside its Python environment. The probe holds the effective text shape
alive while reading its segments. J1 has ten segments at 150000 nm pen
width, each with 20 polygon vertices at 5000 nm inside error. We freeze
those 200 vertices in `kicad-caps-nm-j1.json` and include them alongside
the original dot observations in the exact-cap regression. The probe
also records the three pad copper polygons (33, 33 and 36 vertices).
We observe the installed program's results without consulting its source.

The baseline J1 comparison had area 0.6044951244529854 mm² and worst
outline distance 0.000480677 mm. Summing the updated frozen rings gives
0.6044821113009675 mm², agreeing with the retained caps-only comparison
to floating precision. Both area and distance move toward the KiCad
reference. An independent arithmetic reconstruction also matches all
200 newly recorded J1 cap vertices.

## Exact-intersection counterexample after the cap fixes

We retried the recorded five dot capsules after the endpoint and cap fixes,
using exact rational arithmetic rather than another integer solver. The
100 input vertices match the earlier recorded input coordinates exactly.
We split each input edge at every exact intersection, keep pieces whose
midpoints are outside every other capsule's strict interior, and compare
their endpoint sets. We retain collinear splits. This measures a vertex set,
not an ordered writer ring.

`python3 fixtures/kicad/stroke_union_exact.py` reproduces the calculation
using only Python's standard library. Its `--test` mode checks signed
rounding, containment, winding, fractional intersections and the recorded
counterexample. The reference ring in `fixtures/kicad/stroke_union_dot.json`
is the existing 36-vertex KiCad 10.0.8 observation described above, retained
from the original probe output; it is not a newly executed KiCad measurement.
The inputs remain in `crates/dutchman-electronics/tests/kicad-caps-nm.json`.
We consulted no KiCad source.

| Construction | Distinct vertices | Shared with the 36-vertex reference |
|---|---:|---:|
| Exact exposed-edge endpoints, before rounding | 39 | Not compared on the integer grid |
| Nearest nm, ties away from zero | 39 | 28 |
| Truncation toward zero | 39 | 34 |

For example, an exact intersection is
(131495412.5754231, 184457528.5754231) nm. Nearest rounding gives
(131495413, 184457529), while truncation gives the recorded
(131495412, 184457528). Truncation fixes this example but leaves five
extra vertices and misses these two reference vertices:

- (131283768, 184560180) nm;
- (131595933, 184560180) nm.

The exact calculation instead exposes crossings near
(131274716.27759905, 184582033.27759907) and
(131604984.72240095, 184582033.27759907) nm, respectively.
This rules out obtaining the measured ring by rounding or truncating
only the final exact boundary intersections. Intermediate intersection
or edge-splitting operations remain to be measured; these observations
do not establish their rule. We do not retain a renderer change or a
new geometry dependency.

The comparison host was occupied when checked, so we did not start the
full measurement harness or wait for a slot. We have no new STEP result,
no reproduction of the earlier 1-nm sensitivity probe, and no new results
for the two variables-board worst points. The established main baseline
remains **337 PASS / 5 FAIL**; we claim no target PASS gain. Production
Rust is unchanged, so this retry introduces no Altium output change.
