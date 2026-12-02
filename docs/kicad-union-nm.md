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
