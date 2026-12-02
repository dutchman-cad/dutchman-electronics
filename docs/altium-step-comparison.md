# Altium STEP body comparison

We prepare a comparison with Altium Designer 26.12.2's STEP exports of 20 original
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
face heights, opening centers and XY sizes to 0.01 mm; and opening counts
exactly. Component checks require position within 0.01 mm, full relative
rotation within 0.1 degree, and all six bounding-box coordinates within 0.01 mm.
A different local model frame can fail the pose checks even when placed geometry
agrees. A bounding box alone does not establish equal solid geometry or rotation.

## Results (from CI)

**Placeholder — awaiting the first CI run.** Results come from the
`altium-bodies` CI job. We leave this section for the dispatcher to fill with
the first run's Markdown table and per-board failure analysis. No measured
package-to-Altium PASS/FAIL results are recorded here yet.

We compare every test board with a same-name STEP export (currently 20 pairs).
The job summary contains board-solid verdicts and worst measures, component
PASS/FAIL/missing counts, and the first failure reason. The `altium-bodies`
artifact contains `results.json`, the Markdown table, raw-coordinate measurements,
reader replies, and the module binary's SHA-256. Geometry differences do not fail
the job; tool errors do.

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

