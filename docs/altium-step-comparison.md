# Altium STEP body comparison

We compare with Altium Designer 26.12.2's STEP exports of 20 original
CC0 boards contributed by @steven-gineer. We use the committed exports and the
settings recorded in [their README](../crates/altium-pcbdoc/tests/boards/altium-step/README.txt).
We observe exported files only; we use no exporter source or vendor SDK.

## Method

We build `dutchman-electronics` in release mode from this branch. We make each
package with `--bodies file --copper all --accept-overlay laminate --no-downloads`,
with system font lookup disabled for reproducibility. Layers and plating are
outside this comparison. We measure STEP geometry using OCP in the `altium-bodies` CI job.

Before comparing, we inspect `one-resistor.step` and `all-features.step` with
`--dump-tree`. Both have a PCB assembly, numeric instance names referring to
Board and designator assemblies, and further numeric model products. A leaf can
be named Extruded, Sphere, Cylinder, or an Open CASCADE translator product.
We retain the designator through those wrappers and accumulate all instance
transforms. Multiple bodies retain export order (`D1`, `D1 body 2`, `D1 body 3`).

We observe the substrate at Z=-T..0, with top components starting at Z=0;
our package substrate is Z=0..T. We use the explicit `--altium-top-origin`
option to translate the entire reference by the package Board's top Z.
We do not fit XY, thickness, or rotation. Raw-coordinate results remain part of
the run artifacts. Thickness differences therefore remain measurable.

We compare both cap boundaries, including openings, to 0.01 mm; thickness,
face heights, opening centers, and XY sizes to 0.01 mm; and opening counts
exactly. Component checks require position within 0.01 mm, full relative
rotation within 0.1 degree, and all six bounding-box coordinates within 0.01 mm.
A different local model frame can fail the pose checks even when placed geometry
agrees. A bounding box alone does not establish equal solid geometry or rotation.

## Results (from CI)

The first run below is the baseline, before the comparison corrections described
below. We retain these measured verdicts and record the corrected comparison afterward.

| Board | Board solid (worst measure) | Components (PASS / FAIL / missing or extra) | First failure reason |
|---|---|---|---|
| all-features | FAIL: Board: bottom opening count: reference=17, package=63; worst distance: bottom boundaries (outline, cutouts, drills) 11.030146 mm | 22 / 14 / 0 | Board: bottom boundaries (outline, cutouts, drills): 11.030146 mm > 0.01 mm |
| four-layer | FAIL: Board: bottom opening count: reference=0, package=1; worst distance: bottom boundaries (outline, cutouts, drills) 15.000000 mm | 0 / 0 / 0 | Board: bottom boundaries (outline, cutouts, drills): 15.000000 mm > 0.01 mm |
| mask-expansion-0-15 | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 1 / 0 / 0 | — |
| one-bottom-resistor | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 1 / 0 | R1: component: position_mm=0.449998 mm > 0.01, rotation_deg=180.000000 deg > 0.1 |
| one-fill | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-oval-pad | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-pour | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-region | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-resistor | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 1 / 0 / 0 | — |
| one-text | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-track | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-ttf-text | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| one-via | FAIL: Board: bottom opening count: reference=0, package=1; worst distance: bottom boundaries (outline, cutouts, drills) 15.000000 mm | 0 / 0 / 0 | Board: bottom boundaries (outline, cutouts, drills): 15.000000 mm > 0.01 mm |
| outline-with-arcs | PASS: bottom opening 1 XY size 0.000729 mm | 0 / 0 / 0 | — |
| outline-with-hole | PASS: bottom opening 1 XY size 0.000002 mm | 0 / 0 / 0 | — |
| pad-mask-overrides | PASS: bottom boundaries (outline, cutouts, drills) 0.000490 mm | 0 / 0 / 0 | — |
| pad-shapes-custom | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| pad-shapes | PASS: bottom opening 1 XY size 0.000498 mm | 0 / 0 / 0 | — |
| stroke-fonts | PASS: bottom boundaries (outline, cutouts, drills) 0.000001 mm | 0 / 0 / 0 | — |
| vias-tenting | FAIL: Board: bottom opening count: reference=0, package=5; worst distance: bottom boundaries (outline, cutouts, drills) 15.000000 mm | 0 / 0 / 0 | Board: bottom boundaries (outline, cutouts, drills): 15.000000 mm > 0.01 mm |

We classify every baseline failure as follows:

- **Via openings:** `four-layer` and `one-via` each have one via drill;
  `vias-tenting` has five. Their references have no openings on either face.
  `all-features` has 63 openings against 17 on each face, but **not all 46 extras
  are vias**: the board has 45 vias (40 inherited from `dense-board`, four added
  in step 11, one in step 13). The remaining extra is pad SQH's 0.700 mm square
  hole at (39.600, 4.900), recorded in README step 15. The reference's 17 matched
  centers account for the mounting holes, headers, M3/M4, TMB, DIR, two slots,
  and the round cutout; SQH is absent. We report SQH as an export limitation.
  The original raw reports give no coordinates for unmatched
  openings; the updated reports retain those bounds and reader-derived via
  metadata so the next run can verify every individual exclusion.
- **Export scope:** the contributor used File > Export > STEP 3D in Altium
  26.12.2, Export Folded Board on (0%), Skip Free / Hidden 3D Bodies off,
  Export As Single Part off, Components With 3D Bodies: Export All,
  3D Bodies: Export both, **Pad Holes: Export All**, Component Suffix: None.
  Pad Holes offers only **Export All** and **Export Selected**; there is no
  via-hole option in the recorded dialog (confirmed by the board author in #248).
  Despite Export All for
  pad holes, these files omit via drills and SQH. We ignore only isolated
  circular openings whose center and diameter agree within 0.001 mm with a
  reader-identified via, and only if no reference opening intersects them.
  We report these as **“via holes not in Altium's export”**, with side, count,
  and coordinates. We apply the same intersection safeguard to reader-identified
  square pad holes; we verify center and the full rotated square boundary within
  0.001 mm. We report **“square pad holes not in Altium's export”** with side,
  count, center, side length, and rotation. Round pad holes, slots, cutouts, and
  any intersecting reference opening remain measured. We keep all holes in the
  actual package.
- **Bottom local frames:** `one-bottom-resistor` R1 and `all-features` R11/R12,
  C8–C15 (ten bodies) use different model frames. The one-resistor README gives
  center (25,15), a 1.600 × 0.800 box, zero standoff, height 0.450, then flips
  R1 to the bottom (Altium rotation 180). With our bottom surface at Z=0, its
  bounds must be X=24.2..25.8, Y=14.6..15.4, Z=-0.45..0. Both files agree
  within 0.000002 mm. Altium's local extrusion starts at the bottom of the box
  and points up; our placement flips its Z axis and starts on the substrate.
  This explains both the 0.45 mm origin difference and 180-degree frame delta.
  The ten all-features bottom bodies behave the same way (0.350 or 0.500 mm
  origin differences); their worst bounding-box difference is 0.000004 mm.
  We fix the comparison, leaving the correct bottom placement intact.
- **Top local frames:** the other four `all-features` failures, R1/R2 and C1/C3,
  are the 90-degree extruded parts listed in the board README. Altium bakes the
  quarter turn into each shape; our package carries it in the placement matrix.
  Their bounds agree within 0.000003 mm. We fix this comparison frame mismatch
  by checking placed solids, without fitting or changing their geometry.

For Altium comparisons only, a frame mismatch can pass when the original
bounding-box tolerance passes **and** both Boolean solid differences have at
most 0.01% of the smaller body's volume (minimum allowance 0.000001 mm³),
allowing export rounding. A matching box alone never passes. JSON keeps the
original pose deltas, labels the local-frame difference, and records the solid
check. Regressions cover the README-derived bottom box, a rotated frame, and a
bored solid with identical bounds that must fail. No baseline component failure indicates a placement defect.

### Verified frame and via corrections

We repeated all 20 comparisons with the frame and via corrections. All 39
component bodies pass, including R1 on `one-bottom-resistor` and all 36 bodies
on `all-features`. Nineteen board solids pass. `four-layer`, `one-via`, and
`vias-tenting` pass when we supply the via drill metadata; the original report
predated that exclusion. No further via exclusion change is needed.

Relative to the baseline, 27 rows change from FAIL to PASS, 104 unmatched-via
rows are removed, and no passing rows become failures. Totals change from
244 PASS / 137 FAIL to 271 PASS / 6 FAIL. The six remaining failures are the
two cap boundaries, two opening counts, and two unmatched SQH openings on
`all-features`: reference 17 openings versus package 18 per face. SQH spans
X=39.249999..39.950000, Y=4.550000..5.250001 mm.

### Square pad hole correction

We now exclude SQH from the normalized comparison only after verifying its
reader identity, square geometry, and absence in each reference cap, just as
we verify absent vias. The raw report still measures every hole. The real
`all-features.step` regression drills the README's 0.700 mm square at
(39.600, 4.900) into a copy of the reference solid and checks both caps,
opening counts, and exclusion notes. Present or malformed reference openings
remain failures rather than exclusions.

With this correction the `altium-bodies` comparison measures **20 of 20 board
solids** and all **39 component bodies** passing. On `all-features` the worst
remaining board difference is 0.000994 mm (an opening's XY size), with 45 via
holes and the 0.700 mm square hole reported as not in Altium's export. The
19-of-20 result above predates this change.

The bottom R1 export has an identity rotation and local origin at approximately
(24.999996, 15.000001, -2.050000) mm before the board-origin shift. Our
placement is Rz(180°) Rx(180°), or diag(-1, 1, -1), at (25, 15, 0).
Applying it to the README box [-0.8, 0.8] × [-0.4, 0.4] × [0, 0.45]
produces the documented bottom bounds. Translating the export by its substrate
thickness gives the same solid within export rounding. The top export keeps
our local frame. We test both actual exports against transformed local boxes,
and reject a real 0.02 mm height displacement. A symmetric box cannot by itself
prove an arbitrary mirror axis or rotation sign; we preserve the placement
conventions already established by the asymmetric and turned-body fixtures.
Neither reader code nor package bytes change.

We compare every test board with a same-name STEP export (currently 20 pairs).
The artifact retains raw-coordinate measurements, reader replies, via, and
square pad drill metadata, normalized results, and the module SHA-256.
Geometry differences do not fail the job; tool errors do. Copper, solder mask, silkscreen, and plating
are outside these exports' scope.

## Initial export observations

These are measurements of Altium's reference files, before origin normalization.
They are not measurements of our generated packages.

| Export | Body | Raw XY bounds (mm) | Raw Z bounds (mm) |
|---|---|---|---|
| one-resistor | Board | (0, 0)..(50, 30) | -1.60000188..0 |
| one-resistor | R1 | (24.19999906, 14.60000175)..(25.80000094, 15.40000015) | 0..0.4499991 |
| all-features | Board | approximately (0, 0)..(50, 30) | approximately -1.8122..0 |
| all-features | R12, bottom example | (34.5, 14.75)..(35.5, 15.25) | approximately -2.1622..-1.8122 |

We find R1 under `PCB → 5/R1 → 4/12910192 → 1/Extruded`, where each
numeric instance refers to the product after the slash. We find D1 under a
single designator assembly with Sphere, Cylinder, and Extruded descendants.
The previous tree dump stopped at numeric references and the previous body
walker discarded these parent designators. We correct both behaviors, with
regressions for the committed exports and a synthetic nested assembly.

