# Embedded-font outline probes

We measure KiCad 10.0.8 as a tool on our own CC0 `embedded-font-probe` board.
Its README lists 105 texts: five glyphs (`l`, `H`, `o`, `x`, `.`), seven sizes
(0.5, 0.75, 1, 1.333333, 2, 5, and 10 mm), and regular, bold, and italic
requests. The generator removes the original fixture's texts and rectangle,
including forms whose name is followed by a newline. It supplies one board
rectangle, (100,100)–(220,420), and no saved render caches.

The regular and bold fonts are the original fixture's embedded DejaVu Sans
Mono files. They retain the Bitstream Vera license in `LICENSE-DejaVu.txt`,
not CC0. The board does not embed an italic face. We preserve the italic
request and use the matching embedded upright face with the synthetic
transform measured below. Exact embedded italic faces still take precedence.

## The resolved regular and bold rule

We find these steps from the sweep:

1. Render at a fixed **358-pixel em**, using the font's embedded TrueType
   instructions and normal smooth hinting. Horizontal points use 26.6 fixed
   point coordinates. Vertical hints adjust stems and align heights.
2. Flatten quadratics at this nominal size with adaptive sampling at a
   **0.5-pixel tolerance**. Requested size changes do not change the vertices:
   regular l has 22 boundary vertices at every measured size.
3. Multiply nominal pixel coordinates by `height * 1.4 / 358.25` for
   millimeters. The centered baseline is `0.415 * height` below the text
   position, as measured previously.

We use Fontations' `skrifa` 0.44 interpreter (MIT or Apache-2.0), and adapt
Kurbo 0.11.3's quadratic sampler (MIT; copyright and license retained in
`LICENSE-kurbo.txt`, which the existing release packager includes). Sources:
[Fontations](https://github.com/googlefonts/fontations) and
[Kurbo](https://github.com/linebender/kurbo). We do not consult KiCad source.
We retain our composite and output-point limits; the interpreter also bounds
its instruction count. Failed glyphs follow existing counted notes. Altium
keeps its existing unhinted outline path.

## Derivation

`TransformShapeToPolygon` returns text boxes rather than glyph vertices.
Across all seven sizes, upright regular boxes give these nominal coordinates:

| Glyph | Left | Right | Bottom | Top |
|---|---:|---:|---:|---:|
| l | 27.96875 | 180.75 | 0 | 272 |
| H | 23.953125 | 191.59375 | 0 | 261 |
| o | 23.953125 | 191.59375 | -5 | 201 |
| x | 13.28125 | 202.25 | 0 | 196 |
| . | 85.484375 | 129.53125 | 0 | 53 |

We subtract the text position and centered baseline. The 10 mm H box is
10.199582 mm high; dividing by 261 gives 0.0390788582 mm per nominal pixel,
consistent with `10 * 1.4 / 358.25` to one nanometer at the measured endpoints.
Horizontal extrema fit raw font points scaled to 358 pixels and rounded to
1/64 pixel. Vertical rounding alone cannot explain regular l: its raw
1567-unit top would reach about 274 pixels rather than 272. Normal smooth
hinting reproduces all five boxes exactly; monochrome changes the widths.
An ascender clamp cannot explain the adjustments to H, x, and period.

The original fixture also fixes spacing independently of glyph shape.
Subtracting measured nominal bearings from the saved polygons gives pen
positions 215.5, 431, 646.5, 862, 1077.5, and 1293 pixels for e, g, u, l, a,
and r in `Regular 123`. Its raw advance would be 215.5341796875 pixels.
We use half-pixel nominal advances for this measured layout. At height 2 mm,
the difference accumulates to 0.001069 mm after four characters.

We capture `GetEffectiveTextShape` triangles with
`fixtures/kicad/measure_embedded_font.py`. Canceling shared edges recovers
boundaries saved in `embedded-font-probe-effective.json`. The parent shape
must stay alive while reading subshapes. Rust regression checks cover the
70 resolved regular/bold boundaries in both directions at a 0.001 mm limit;
their final cargo run remains blocked by the queue. The completed package
comparison against all 70 effective boundaries has a maximum difference of
**0.0000570742 mm**. The 35 italic records remain available for further work.

## STEP and package results

The full comparison changes from **336 PASS / 6 FAIL** to **337 PASS / 5 FAIL**
over the same 342 rows, without losing a passing row. Embedded-font top
silkscreen passes: its maximum boundary distance falls from 0.014991318 to
**0.004013722 mm**, its symmetric ink difference from 1.366702% to 0.117895%,
and its net area difference is 0.079875%. The circular-rim failure count stays
78. A before/after CLI package audit matches every file byte for byte in all
**321 Altium fixture/mode cases**. No reference hashes or limits change.

On the parent branch, the stricter all-probe goal was incomplete. Of the 70 resolved
regular/bold cases, **20 STEP boundaries exceed 0.001 mm**, with a maximum
of **0.007900956 mm**. Matching the effective polygon does not reproduce
KiCad's later chord/circle fitting. The 35 italic cases also needed verified
face resolution. Final library tests and Clippy each waited 60 minutes
without a buildq slot and were canceled under the lane's queue limit; the
remaining format job was canceled at handoff. Direct rustfmt checks pass.

## Synthetic oblique follow-up

We distinguish the candidates by their exported geometry, rather than a font
lookup alone. At 10 mm, italic H bounds relative to its pen and centered
baseline are x = 0.915300 to 9.444260 mm, y = 0 to 10.199582 mm. Rendering
the installed DejaVu Sans Mono Oblique instead gives x = -0.054955 to
8.477669 mm. Its l reaches 10.707606 mm above baseline, whereas KiCad's
italic l retains regular's 10.629449 mm. The installed oblique face is not
the face used for this embedded-family request.

The italic H, x and period vertices instead reproduce the regular hinted
outline with this nominal-pixel transform:

```
x' = round64(x * 64103 / 65536) + round64(y * 13626 / 65536)
y' = y
```

Here round64 rounds to the nearest 1/64 pixel. The coefficients are the
16.16 representation of cos(12 degrees) and sin(12 degrees). Rounding the
sum instead of each product moves H's upper-left point and the period's
upper-left point by one nominal 1/64 pixel. Flattening follows this transform:
the italic o has 63 boundary edges instead of regular's 60. We use the same
upright weight for synthetic bold italic, and report synthesis in a note.
No installed font is required for these embedded-family requests.

We found that the package bypassed the STEP chord/circle writer for all
TrueType outlines. Sending KiCad silkscreen outlines through that existing
writer reduces the 20 upright STEP misses to four (small bold o cases),
maximum 0.002863161 mm, before the midpoint follow-up. The full harness run
`efont3-fit-1637` retains 337 PASS / 5 FAIL and 45 circular-rim failures.
Altium does not enter this KiCad-only branch.

We retain all 105 sampled reference STEP rings in
`crates/dutchman-electronics/tests/data/fonts/embedded-font-probe-step.json`.
The ordinary Rust probe regression compares both effective and STEP
boundaries; `fixtures/kicad/compare_font_step.py` independently compares a
written package to the saved STEP rings using Shapely. The harness samples
reference circles to a 0.0005 mm chord tolerance. We retain the 0.001 mm
probe limit and the original layer-comparison limits.

### Results before the closed-curve follow-up

All 105 raw effective boundaries pass 0.001 mm; the worst is 0.000611001 mm.
We verify the raw outlines separately by placing the probe ink on F.Cu in a
measurement copy, where it bypasses the silkscreen STEP fitter. The source
probe board and its reference coordinates remain unchanged.

Before the closed-curve follow-up below, against STEP, 97 of 105 cases passed the unchanged 0.001 mm probe limit. Four
upright cases remain: bold o at 0.5, 0.75, 1 and 1.333333 mm, respectively
0.001084312, 0.001626055, 0.002168547 and 0.002863161 mm. Four italic o
cases remain: 0.75, 1, 1.333333 and 5 mm, respectively 0.001122515,
0.001533510, 0.002044816 and 0.002435058 mm. Their small counters selected
different fitted circles. The closed-curve follow-up below establishes the seam rule.
Rounding implicit quadratic endpoints to 26.6 pixels did not improve the
result and we do not retain that hypothesis in the implementation.

The earlier regression classified those eight cases above 0.001 mm as
unresolved. It separately bounded their error at 0.0034 mm (the
0.002864 mm worst residual plus the reference's 0.0005 mm sampling budget,
rounded upward); that bound was not a new probe pass limit. The closed-curve follow-up removes
those exceptions and requires every case to meet the original 0.001 mm limit.

The before/after Altium audit matches every file byte for byte in all 321
fixture/mode cases. No Altium reader, unhinted outline path, reference hash,
or comparison pass limit changes. Strict Clippy and final Rust tests remain
for CI because their buildq jobs did not start within the lane's two-minute
queue limit. Direct rustfmt and diff whitespace checks pass.

## Closed-curve circle stops

We investigate the eight remaining `o` cases by measuring the saved effective
polygons against the same KiCad 10.0.8 STEP rings. The exclusive circle stops
resolve seven rendered cases; the counter bridge follow-up below resolves the
last one. The chord tolerance
(0.003 mm), circle tolerance (0.001 mm), chord ratio (5), turn limits
(46 degrees, or 30 degrees beside a chord at least 0.1 mm), and circle-pass
start remain as in the stroke-text measurements. Changing the start or
loosening the circle tolerance does not explain the counters.

The difference is at the seam. A TrueType circle can cross the circle-pass
start over initial straight edges, but its last vertex must be **before**
both the first circle's start and the chord-pass start. The stroke path's
inclusive stops let the final circle consume the separating straight edge.
We retain inclusive stops for stroke text and use exclusive stops only for
TrueType ink, including its knockout shapes.

For a concrete derivation, we number the 24 kept vertices of the bold 1 mm
`o` counter from the chord-pass start, counter-clockwise. Vertex 0 is
(150.376347, -235.800660) mm, vertex 23 is the top,
(150.420769, -235.793646) mm. The circle pass starts at vertex 21.
KiCad writes circles 23–2 (through 0) and 8–14 (through 11), and straight
edges from 14 back to 23. The inclusive stop also accepts 20–23, which
would meet the first circle directly. Stopping before its start removes
that extra circle without changing any tolerance.

At 1.333333 mm the same counter instead has circles 11–14 and 20–23.
The inclusive chord-seam stop grows the latter to vertex 0; stopping at
23 retains the straight edge 23–0. Both examples are separate assertions
in the circle-writer regression. The full font regression now requires
all 105 effective and STEP boundaries to meet 0.001 mm, removing the
list of eight exceptions and its separate 0.0034 mm residual bound.
No saved reference coordinate or pass limit changes.

An independent geometric replay on all 21 measured `o` polygons gives:

| Stops over the seam | Cases above 0.001 mm | Maximum distance |
|---|---:|---:|
| Both inclusive | 7 | 0.003085486 mm |
| Before the first circle only | 1 | 0.003085486 mm |
| Before both stops | 0 | 0.000549410 mm |

This replay starts with KiCad's measured effective polygon, rather than
our rendered glyph, and samples fitted circles at a finer tolerance than
the retained STEP rings. It isolates the fitting rule from the remaining
submicron differences in glyph sampling. The STEP reference itself has a
0.0005 mm sampling tolerance. The earlier eight-case figures above describe
the previous package, not this replay. Compiled package and test validation
are recorded separately in the handoff checks.

### Counter bridge seam follow-up

The exclusive circle stops alone resolve seven of the eight rendered residuals.
The 5 mm italic `o` still differs by 0.002435506 mm. Comparing with the commit
before the exclusive stops shows the same residual: it was previously classified
as unresolved, rather than introduced by the circle-stop change. The measured
polygon replay above already contains a triangulation seam that our rendered
polygon lacks.

The saved effective polygon splits the outer left edge at
(150.783918, -376.653543) mm, level with the counter's leftmost point. This
is a straight-edge split, where the counter's leftward bridge meets the outer
boundary; the doubled bridge cancels when we recover the boundary from triangles.
The renderer's corresponding counter point is
(151.437568582, -376.653689450) mm. We insert its leftward intersection before
the chord pass. That pass then replaces the nearby curve sample
(150.781428555, -376.670772843) with the seam. Without this split, the retained
sample is 0.0024355 mm from the reference's chord. No change to circle fitting
can repair that straight-edge difference.

We preserve these counter bridge seams for TrueType ink before chording,
including when one counter's bridge meets another boundary. Intersections at
existing endpoints retain that endpoint. Stroke text uses its existing path.
A focused regression checks the seam and chord decision; the 105-probe test
retains its 0.001 mm limit. A separate regression covers the full original
embedded-font silkscreen row against the saved STEP geometry at the original
layer limits (0.01 mm boundary, 0.5% net area). We add no reference adjustments.

Compiled validation passes all 56 text tests: all 105 effective and STEP
boundaries have maximum difference **0.000611437 mm**. The complete original
embedded-font row retains **0.004013722 mm** boundary difference and
**0.079875%** net area difference. All 14 STEP-outline tests also pass.
