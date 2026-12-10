# Circular-edge baseline inventory

The latest expanded comparison records **337 outline PASS / 11 FAIL over
348 layer rows on 74 boards**. The earlier 342-row suite records **337 PASS /
5 FAIL** after the embedded-font correction. These are different inventories;
the expanded comparison includes six dimensions-and-tables failures. Projected
copper rim counting passes **111 of 116** rows. See the
[copper results](kicad-copper-rims.md#copper-comparison-results) and
[remaining outline differences](kicad-layer-residuals.md). The measurements below
record earlier stages and do not describe a new full comparison.

We inspected the per-board layer reports from `union-final-1008`. These
are the 78 failing rows before the worker-circle correction. Counts are
KiCad STEP circular edges / package arc annotations; repeated heights count
separately in the package. No threshold or counting rule changes.

## Worker circle loss: 34 rows

32 rows have zero annotations; two retain only four graphic circles. The bottom worker loses circles generated while preparing text ink.

| Board | Layer | KiCad / package |
|---|---|---:|
| k10-all-features | silkscreen bottom | 92 / 0 |
| k10-copper-shapes | silkscreen bottom | 11 / 0 |
| k10-footprint-zone | silkscreen bottom | 9 / 0 |
| k10-mask-shapes | silkscreen bottom | 10 / 0 |
| k10-model-placements | silkscreen bottom | 17 / 0 |
| k10-one-bottom-resistor | silkscreen bottom | 10 / 0 |
| k10-oval-drills | silkscreen bottom | 11 / 0 |
| k10-pad-shapes-turned | silkscreen bottom | 24 / 0 |
| k10-padstack | silkscreen bottom | 11 / 0 |
| k10-text-vars | silkscreen bottom | 266 / 0 |
| model-placements | silkscreen bottom | 19 / 0 |
| one-bottom-resistor | silkscreen bottom | 11 / 0 |
| pad-arcs | silkscreen bottom | 24 / 0 |
| pad-shapes-turned | silkscreen bottom | 24 / 0 |
| stk-4layer-nostack | silkscreen bottom | 11 / 0 |
| stk-4layer | silkscreen bottom | 11 / 0 |
| stk-6layer | silkscreen bottom | 11 / 0 |
| stk-asym-cu | silkscreen bottom | 11 / 0 |
| stk-mismatch-sum1.2-gen1.6 | silkscreen bottom | 11 / 0 |
| stk-mismatch-sum1.6-gen2.0 | silkscreen bottom | 11 / 0 |
| stk-nostack-T0.4 | silkscreen bottom | 11 / 0 |
| stk-nostack-T0.6 | silkscreen bottom | 11 / 0 |
| stk-nostack-T0.8 | silkscreen bottom | 11 / 0 |
| stk-nostack-T1.0 | silkscreen bottom | 11 / 0 |
| stk-nostack-T1.2 | silkscreen bottom | 11 / 0 |
| stk-nostack-T1.6 | silkscreen bottom | 11 / 0 |
| stk-nostack-T2.0 | silkscreen bottom | 11 / 0 |
| stk-nostack-T2.4 | silkscreen bottom | 11 / 0 |
| stk-nostack-T3.2 | silkscreen bottom | 11 / 0 |
| text-justify | silkscreen bottom | 250 / 0 |
| text-knockout | silkscreen bottom | 48 / 0 |
| text-plain | silkscreen bottom | 47 / 0 |
| user-like-edge | silkscreen bottom | 15 / 4 |
| user-like | silkscreen bottom | 15 / 4 |

## Repeated pad heights: 20 rows

The package draws pad rims at both heights. We retain the valid circles on both solids.

| Board | Layer | KiCad / package |
|---|---|---:|
| k10-one-thru-hole-pads | copper bottom | 5 / 10 |
| k10-one-thru-hole-pads | copper top | 5 / 10 |
| k10-oval-drills | copper bottom | 26 / 52 |
| k10-oval-drills | copper top | 26 / 52 |
| k10-pad-shapes-turned | copper bottom | 2 / 4 |
| k10-pad-shapes-turned | copper top | 4 / 8 |
| k10-pad-shapes | copper bottom | 2 / 4 |
| k10-pad-shapes | copper top | 12 / 24 |
| k10-padstack | copper bottom | 12 / 24 |
| k10-padstack | copper top | 11 / 22 |
| one-thru-hole-pads | copper bottom | 5 / 10 |
| one-thru-hole-pads | copper top | 5 / 10 |
| pad-shapes-turned | copper bottom | 2 / 4 |
| pad-shapes-turned | copper top | 4 / 8 |
| pad-shapes | copper bottom | 2 / 4 |
| pad-shapes | copper top | 12 / 24 |
| user-like-edge | copper bottom | 36 / 72 |
| user-like-edge | copper top | 56 / 112 |
| user-like | copper bottom | 36 / 72 |
| user-like | copper top | 56 / 112 |

## Other ink outlines: 12 rows

Graphic arc ends, union vertices, fitted glyph curves, and embedded font outlines; these need separate geometric evidence.

| Board | Layer | KiCad / package |
|---|---|---:|
| embedded-font | silkscreen top | 42 / 0 |
| k10-all-features | silkscreen top | 252 / 220 |
| k10-oval-drills | silkscreen top | 10 / 11 |
| k10-silkscreen | silkscreen top | 30 / 27 |
| k10-text-vars | silkscreen top | 1050 / 1045 |
| silkscreen | silkscreen top | 30 / 27 |
| text-knockout | silkscreen top | 745 / 743 |
| text-strings | silkscreen top | 326 / 325 |
| text-sweep-knockout | silkscreen top | 637 / 636 |
| text-sweep-plain | silkscreen top | 646 / 645 |
| user-like-edge | silkscreen top | 106 / 155 |
| user-like | silkscreen top | 106 / 155 |

## Custom-pad and glyph refits: 5 rows

Four pad-arcs copper/mask rows and k10-text-vars copper: retain file primitives rather than invent KiCad polygon refits.

| Board | Layer | KiCad / package |
|---|---|---:|
| k10-text-vars | copper top | 26 / 20 |
| pad-arcs | copper bottom | 15 / 30 |
| pad-arcs | copper top | 20 / 40 |
| pad-arcs | mask bottom | 16 / 14 |
| pad-arcs | mask top | 23 / 20 |

## Thermal refits and pad heights: 4 rows

Two thermal boards, both copper sides: short fitted circles near drills coexist with repeated pad rims.

| Board | Layer | KiCad / package |
|---|---|---:|
| k10-zone-thermal | copper bottom | 4 / 6 |
| k10-zone-thermal | copper top | 17 / 18 |
| zone-thermal | copper bottom | 4 / 6 |
| zone-thermal | copper top | 17 / 18 |

## Combined unions and offset fits: 3 rows

Two all-features copper rows and its top mask combine pad heights, absorbed via rims, and offset fits.

| Board | Layer | KiCad / package |
|---|---|---:|
| k10-all-features | copper bottom | 17 / 21 |
| k10-all-features | copper top | 50 / 67 |
| k10-all-features | mask top | 23 / 22 |


## Zero-sweep contour labels

We traced the quarter-circle graphic in `silkscreen` and `k10-silkscreen`
to an annotation provenance error. The file supplies a radius of 3 mm and
stroke width of 0.2 mm. Its band has an outer radius of 3.1 mm and two
0.1 mm round ends; the existing inner polygon uses the half-step expansion
of the 2.9 mm inner radius.

The stroke constructor inserts an isolated point between circular runs.
That point has zero sweep. The contour recorder treated its equal start
and end indices as a full-ring run, overwriting the labels of earlier
arcs. We now leave zero-sweep points without edge ownership. A regression
test checks all four band/cap annotations using the fixture's numbers.
We retain the existing polygon construction and introduce no circle fit.

### Measurement and remaining rows

`rims2-zero-1504` reduces the 47 failures of `rims-worker-1428` to 45.
The two simple silkscreen fixtures move from 30 / 27 to 30 / 30; the
all-features top ink moves from 252 / 220 to 252 / 223. No other rim
count changes. The same 342 area/distance rows remain 336 PASS / 6 FAIL.

| Remaining primary cause | Rows | Disposition |
|---|---:|---|
| Repeated pad heights | 20 | We preserve valid rims on both package solids. |
| Ink outlines after worker and zero-sweep corrections | 13 | We retain glyph and graphic source circles; remaining union vertices, polygon refits, and embedded font outlines need separate geometric evidence. |
| Custom-pad and glyph refits | 5 | We retain file primitives rather than reproduce KiCad's polygon fits. |
| Thermal refits and pad heights | 4 | We retain the actual bores and clearance circles, without shifted short fits. |
| Combined unions and offset fits | 3 | We retain the surviving union boundaries and source circles. |

The 13 ink rows are embedded-font top; k10-all-features top and bottom;
k10-model-placements bottom; k10-oval-drills top; k10-text-vars top and
bottom; text-knockout top; text-strings top; text-sweep-knockout top;
text-sweep-plain top; user-like top; and user-like-edge top. The earlier
copper/mask row tables still apply unchanged. There are no new rim failures.

We also compare every output file against the baseline binary for all 107
Altium fixtures in default, laminate/all/conformal, and laminate/all/flat
modes: all 321 packages remain byte-identical. Strict Clippy passes,
including test targets. The crate test suite runs in CI.

## Written ink edge ownership (measurement pending)

We found another annotation provenance gap in the 13-row ink group. The ink
writer already chooses line and circle edges, but recorded only circle
candidates when flattening its output. Later annotation recovery inferred
ownership from nearby circles instead of retaining those choices. We now
record each completed written contour's arc runs and straight edges. When
a written ring rejects its curved outline as invalid, we record the fallback
as straight edges. We transfer these contour labels with the bottom worker's
circles, retaining their metadata and existing capture limits.

Our regression uses the previously measured upright n, upright 8, and turned
n from the CC0 silk-start boards. We check their recorded circle endpoints
on both threads and require unchanged fallback coordinates. A separate
negative case checks that 32 explicitly written straight edges remain lines
even when their vertices share an unrelated candidate circle. We introduce
no new circle fit or polygon construction rule and change no existing test
expectation. Valid repeated pad-height rims remain annotated; absorbed via
rims remain absent from boundaries that do not contain them.

We have no separate measurement isolating this change.
Its measured baseline was **45 rows: 29 copper, 3 mask, 13 ink**;
these are baseline counts, not a result for this implementation. The
area/distance baseline was **337 PASS / 5 FAIL** after the embedded
font correction. We require the next measurement to retain every row's
area/distance status and verify Altium byte identity before reporting new
rim counts. The three bottom-ink rows remain candidates for this correction,
not confirmed fixes. The later projected-copper measurements below use a
larger inventory and do not establish a separate ink-ownership reduction.

## Counting repeated copper heights

We now report projected circular-edge counts for KiCad outer copper, retaining
the original annotation total as `mod_raw_arcs`. The repeated-height tables
above record the historical raw-count comparison. We preserve the valid base
and raised pad geometry. We match circular edges only across touching height
intervals and keep distinct centers, radii, arc intervals, and same-plane
multiplicity. Inner copper, mask, silk, finish, and Altium counts retain their
existing behavior. We document both faces of the padstack reference solids
and the independent `(14)` polyline-ring diagnostic in
[the copper measurements](kicad-copper-rims.md#projected-copper-edge-counting).

We retain all earlier geometric residuals: count parity alone does not resolve
custom-pad refits, thermal curves, glyph curves, or absorbed union boundaries.

The corrected copper diagnostic passes **111 / 116** rows, versus **85 / 116**
with raw counts. Outer copper passes **91 / 96**; inner copper remains
**20 / 20**. We retain five failures: all-features top and bottom, dimensions,
and tables top and bottom, and text variables top. Only the all-features pair
passes the independent outline test. We give the measured counts in
[the result table](kicad-copper-rims.md#copper-comparison-results).

The full 74-board comparison retains all 348 outline verdicts: **337 PASS /
11 FAIL**, including the six existing dimensions-and-tables failures. We
observe no changed reference circle count, raw package annotation count,
or non-copper rim verdict. No area, volume, or Hausdorff value changes by
more than 0.0000001 in its reported units.
