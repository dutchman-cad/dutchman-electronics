# Altium STEP body comparison

We have Altium Designer 26.12.2's STEP exports of 20 original CC0 boards
contributed by @steven-gineer. We use the committed exports and the
settings recorded in [their README](../crates/altium-pcbdoc/tests/boards/altium-step/README.txt).
We observe exported files only; we use no exporter source or vendor SDK.

## Status

Not measured now: the comparison of these exports with our generated packages
(board solids, component bodies, openings, placements) was removed, because the
tool that ran it depended on OpenCascade and Shapely, which this project no
longer uses. We withdrew its results, including the earlier pass counts and
tables. Independent STEP checks will return later using SolidCraft's own tools.

## What we keep

The export settings the contributor recorded: File > Export > STEP 3D in Altium
26.12.2, Export Folded Board on (0%), Skip Free / Hidden 3D Bodies off,
Export As Single Part off, Components With 3D Bodies: Export All,
3D Bodies: Export both, **Pad Holes: Export All**, Component Suffix: None.
Pad Holes offers only **Export All** and **Export Selected**; there is no
via-hole option in the recorded dialog (confirmed by the board author in #248).

The placement frames that follow from the board READMEs:

- **Substrate and origin.** Altium puts the substrate at Z=-T..0, with top
  components starting at Z=0. Our package substrate is Z=0..T.
- **Bottom components.** The one-resistor README gives center (25,15), a
  1.600 × 0.800 box, zero standoff, height 0.450, then flips R1 to the bottom
  (Altium rotation 180). With our bottom surface at Z=0, its bounds are
  X=24.2..25.8, Y=14.6..15.4, Z=-0.45..0. Altium's local extrusion starts at
  the bottom of the box and points up; our placement flips its Z axis and starts
  on the substrate. Our placement is Rz(180°) Rx(180°), or diag(-1, 1, -1), at
  (25, 15, 0). A symmetric box cannot by itself prove an arbitrary mirror axis
  or rotation sign.
- **Top components.** Parts that the board README lists as 90-degree extruded
  parts have the quarter turn baked into each shape in Altium's export; our
  package carries it in the placement matrix.
