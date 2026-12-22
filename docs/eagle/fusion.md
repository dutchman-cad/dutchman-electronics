# Fusion Electronics

Fusion Electronics saves the Eagle XML board format, so `eagle-brd` reads its
`.brd` export. We measure the reader on original CC0 test boards that a
contributor made in Fusion Electronics from scripts, one feature apart (see
[the test boards](fixtures.md)). `crates/eagle-brd/tests/fusion.rs` reads every
folder under `crates/eagle-brd/tests/boards/fusion/` and compares the model with
that folder's `expected.json` within 0.001 mm. Features we do not read yet are
recorded, not failed; the test lists the features that must be complete.

## What we read, per feature

Designs present: f01-outline, f02-track-via, f03-smd, f04-tht,
f05-bottom-rotated, f06-polygon, f08-4layer, f09-blind-buried,
f10-custom-part, f11-schematic, f12-design-rules, and f13-via-rings. The first
six and f13 were saved with Fusion Electronics 2707.1.23. The other README records still have version
and date placeholders; their XML declares Eagle 9.7.0. We do not invent the
missing application version or export date.

The counts below include all twelve designs and describe the saved XML and
the measurement assertions. The assertions define the expected reader output.

| Feature | Read |
|---|---|
| Outline size (width, height, area net of cut-outs) | 12 of 12 |
| Outline arcs (center, radius, ends) | 12 of 12 |
| Circular cut-outs (center, diameter) | 12 of 12 |
| Copper layer count | 12 of 12 |
| Stack thickness | 6 of 12 |
| Individual copper thickness | 18 of 24 |
| Dielectric thickness from adjacent copper depths | 18 of 18 |
| Net names carried by tracks | 10 of 10 |
| Net names carried by computed pours | 6 of 6 |
| Net names carried only by a via | 5 of 5 |
| Distinct net count represented in copper | 12 of 12 |
| Tracks (straight and arc) | 30 of 30 |
| Track length per layer | 20 of 20 |
| Track width classes | 20 of 20 |
| Vias (position, drill, span) | 20 of 20 |
| Via diameter | 19 of 20 |
| Parts: designator, value, package, position, rotation, side (each, then all) | 48 of 48 |
| Pads per part (count) | 48 of 48 |
| Pad positions | 99 of 99 |
| Pad sizes, shapes, and drills as saved | 99 of 99 |
| Pad sides (SMD, top, or bottom) | 83 of 83 |
| Unplated board holes | 8 of 8 |
| Plated pad drills against Fusion's STEP exports | 16 of 16 |
| Saved polygon boundary plus half-width against scripted outer edge (XML evidence) | 6 of 6 |
| Polygon pours drawn as copper | 6 of 6 |
| f12 mask expansion (minimum and maximum) | 2 of 2 |
| Thermal/hatch evidence inventory (saved XML, including boards without pours; f13 has no pour) | 11 of 11 |
| Unconnected solid pours (STEP area, bounds, no holes, and no fallback warning) | 6 of 6 |
| Thermal relief geometry independently measured | No connected pad/via case |
| Hatch geometry independently measured | No hatch export |

We also assert via counts and hole counts, including zero counts. Numeric-field
coverage rejects new expected fields without an explicit measurement or gap
policy. The report prints each unmeasured numeric schematic, pour, and rule
value with its path and reason. General design rules have no neutral-model
field; we use the stack, via annulus, equal stop-frame clamp, and conservative
pour clearance policy.

| New board | Measured | Matched against the saved XML | Known gaps |
|---|---|---|---|
| f08-4layer | Outline, stack, parts, pads, nets, tracks, via, holes, and pour count | Four copper layers, three foils, three dielectric gaps, outline, parts, saved pads, tracks, via span, hole counts, and saved pour boundary | One foil thickness and total thickness |
| f09-blind-buried | Same, plus blind span | Blind span 1–2; no buried via exists in the file or expected.json | One foil thickness and total thickness |
| f10-custom-part | Same, plus U1 and its three pads | FIXT3 placement, value, package, and saved pads | Same gaps as f09; no 3D link in XML |
| f11-schematic | Same board measurements | Same as f10 | Same gaps as f10; sheet count, sheet split, bus count, and stub nets live in separate .sch |
| f12-design-rules | Same, plus mask clamp and rule omission notes | Both mask bounds 0.1 mm; through-via diameter 0.6 mm | Same stack and schematic gaps; blind-via diameter and general design rules |

Additional gaps exposed by these boards:

- **Stack export mismatch.** The refreshed f08 saves `layerSetup=(1+2*15+16)`,
  so all eleven boards now have the expected copper layer count. Its arrays
  still match f09–f12, whose setup is `([2:1+(2*15)+16])`. In all five,
  `mtCopper` entry 15 is 0.035 mm rather than the expected 0.0175 mm;
  entry 3 holds 0.0175 mm but layer 3 is not stacked. The reader uses the
  documented layer-number indexing, preserving three matching foils out of
  four and a total of 1.5225 mm rather than 1.505 mm. All three dielectric
  gaps match: entries after layers 1, 2, and 15 are 0.2, 1, and 0.2 mm.
  The previous two-of-three gap projection was incorrect; gap measurement
  subtracts the actual preceding foil thickness, independently of its expected
  thickness. Core/prepreg names and material distinctions have no model
  representation. Regression assertions retain the saved depths and foil
  values for both setup forms; no fixture array was rewritten to match intent.
- **Via-only net.** B1 is carried only by the blind via in f09–f12, and the via
  keeps that name.
- **General rules.** All sixteen f12 expected rule values survive in both
  the board's `designrules/param` entries and its accompanying `.dru`. The
  reader uses only the `.brd`; it does not load sidecar files. We measure the
  equal 0.1 mm mask clamp; the vias keep their
  saved diameters, 0.6 mm and 0.45 mm. Pad annulus values and
  clearances remain unrepresented, with their exact parameter names in a Note.
  We do not infer full design-rule evaluation from key names.
- **Schematic and 3D.** f10–f12 have no `package3d` or model file link in XML.
  FIXT3's footprint is readable, but a model cannot be recovered from its name.
  f11–f12 schematic numbers belong to the separate `.sch`, outside this reader.
- **Buried vias.** Despite f09's folder name, these five exports provide no
  buried via. Buried spans remain untested.

The gaps:

- **Via diameter** (19 of 20). Fusion makes the outer rings at the saved diameter,
  measured in its own Gerbers of f13 (see [via rings](format-notes.md#via-rings)).
  One f13 via is saved with a 0.254 mm ring on a 0.508 mm hole. The hole removes
  that ring, so we draw the hole without one and say so in a note. Our model has
  one diameter per via, so a different ring on the inner layers is a note too.
- **Plated pad drills** (16 of 16) are read as saved, and the saved size is not
  the scripted one. The scripts ask for a 0.9 mm drill, but `f04-tht.brd` saves
  the package TH2 as
  `<pad name="1" x="0" y="0" drill="0.022859375" diameter="0.040640625"/>`.
  Every length in the saved library is 0.0254 times the number in
  `lib/fixtures.scr` (the SMD `0.8 x 0.95` of R0603 is `dx="0.02031875"
  dy="0.02413125"`; the wire width `0.12` is `0.003046875`; pad 2 sits at
  `x="0.12903125"`, which is 5.08 x 0.0254), as if the script's millimeter
  numbers had been read as mils. Fusion's own 3D export agrees with the file: in
  all eight boards with TH2 the STEP hole cylinders have radius 0.0011428125 cm,
  a drill of 0.02285625 mm, and in `f04-tht.step` the long pad's copper spans
  8.06807 to 8.18999 mm in x. Our earlier 0 of 16 compared the reader with the
  scripted 0.9 mm, which is in neither file. Each `expected.json` now also
  records the STEP measurement as `diameters_in_fusion_step`, and the test
  compares the reader with it within 0.00001 mm, because 0.001 mm would be 4% of
  such a small drill. The scripted 0.9 stays as the design table gives it. The
  reader does not scale anything: a board with library parts of the right size
  reads at that size.
- **Polygon pours** are computed top-layer regions carrying GND. We expand
  the boundary by half its width and subtract other-net copper clearances.
  The saved XML boundary still receives its independent outer-edge check.
  Thermal connections fall back to solid with a Warning when a same-net pad
  or via intersects the final fill, because complete spoke geometry is not
  established. None of these boards has such a contact. No board
  requests hatch; hatch still falls back to solid with a Warning. See the
  [reconstruction policy](format-notes.md#computed-signal-polygon-copper).

## Pour reference measurements

Each of the six exports below contains one GND pour on Top. Direct inspection
of each STEP reference found two planar cap faces on the listed solid, each
with one 20-edge straight loop. Converting centimeters to millimeters and
applying the shoelace formula gives **119.99061173813615 mm²** for every cap;
each cap spans **(28, 16) through (40, 26) mm**. Each first cap below is at
Z 0.035 mm and each second cap at Z 0 mm. No cap has an inner bound, relief
slot, or hatch opening. All six polygons save `thermals="yes"`, `pour="solid"`,
`isolate="0.5"`, and `spacing="1.27"`, but have no same-net pad/via contacts.
The [eleven-board thermal and hatch audit](format-notes.md#thermal-and-hatch-evidence-audit)
lists the XML inventory, shell IDs, and face-bound IDs. STEP geometry has no net label;
GND comes from the enclosing signal in each matching `.brd`.

| Board | Solid | Cap faces | Cap loops | Reader regression |
|---|---|---|---|---|
| f06-polygon | #132 | #6445, #6446 | #1091, #1092 | One Top region, GND, bounds, area, no holes, and no fallback warning |
| f08-4layer | #132 | #6445, #6446 | #1091, #1092 | One Top region, GND, bounds, area, no holes, and no fallback warning |
| f09-blind-buried | #134 | #6514, #6515 | #1106, #1107 | One Top region, GND, bounds, area, no holes, and no fallback warning |
| f10-custom-part | #150 | #7154, #7155 | #1228, #1229 | One Top region, GND, bounds, area, no holes, and no fallback warning |
| f11-schematic | #150 | #7154, #7155 | #1228, #1229 | One Top region, GND, bounds, area, no holes, and no fallback warning |
| f12-design-rules | #150 | #7154, #7155 | #1228, #1229 | One Top region, GND, bounds, area, no holes, and no fallback warning |

The regressions require bounds within 0.001 mm and area within 0.5% of STEP.
Each of the six pour boards also gets a synthetic hatch mutation check: it
must retain the solid region and warn that hatch was rendered solid. This is
fallback coverage, not a measured Fusion grid. Thermal spokes, isolation
behavior, and hatch orientation, origin, and pitch remain unmeasured.
The six-of-six reader totals above are the regression expectations. The other five
boards have no saved signal polygon and must produce zero regions. Pour notes
now describe reconstruction limits, rather than omitted pours. General rule
omission notes exclude the clearance keys consumed by this branch's solver.

What we fixed from these boards: a **long** through-hole pad (`shape="long"`)
was left out with a note; it is now an oval whose length along the pad's own x
axis is the diameter times 1 plus the `psElongationLong` rule over 100 (100 in
these files, so twice the diameter), and whose height is the diameter. The
design rules say 100, and Fusion's 3D export draws pad 2 of J1 as 0.12192 mm
long and 0.060959 mm high for the saved diameter 0.060959.

## What the XML export carries

From the eleven exports:

- The outline is Dimension (layer 20) wires, with a corner arc as a curved
  wire; a circular cut-out is a `<circle>` on layer 20 (see
  [format notes](format-notes.md)); an unplated hole is a `<hole>` in `<plain>`.
- The stack is in the design rules: `layerSetup`, `mtCopper`, `mtIsolate`. The
  inner layers 2 and 15 are declared but inactive on a two-layer board.
- Tracks, vias, and pours are in `<signals>` under the net name.
- A placed part is an `<element>` with `name`, `library`, `package`, `value`,
  `base_value`, `x`, `y`, `smashed`, and `rot` (`R90`, `MR90` for a part on the
  bottom side, none for zero). The part's package is saved in `<libraries>`,
  with the pads in package coordinates. A bottom-side part is saved mirrored
  (`MR90`, `MR270`), its name and value texts on layers 26 and 28; the
  model's rotation for it is 180 minus the saved turn (R4 `MR90` reads 90, R5
  `MR270` reads 270).
- Nothing in these `.brd` files links a 3D package (no `package3d`): Fusion
  keeps its 3D models outside the XML.
- The `.brd` has no schematic. The matching `.sch` is a separate file that we
  keep with each design and do not read.

The refreshed f03–f06 and f08–f12 STEP references were inspected again. The
f04 hole radius (0.0011428125 cm), long-pad x bounds (0.80680719 to
0.81899906 cm), and f06 rectangular pour bounds retain the values above.
The replacement exports do not repair the small library geometry in the XML.

## What the 3D export carries

Fusion's own `.step` export of each design holds products named Board,
Packages, 1-copper, 64-copper, 1-soldermask, and 64-soldermask: the board solid
and the copper and mask layers as separate parts, and, once parts are placed,
one product per package (R0603, TH2) under Packages. Lengths are in
centimeters. The `.brd` itself has no link to it. We do not read these STEP files with `eagle-brd`; they are kept as
the reference for later comparison with our 3D output.

## Through the neutral format to KiCad and Circuit JSON

`crates/dutchman-electronics/tests/fusion_neutral_round_trip.rs` converts all
twelve boards with `board_neutral::convert`, writes each with the
[KiCad writer](../neutral-format/kicad-writer.md) and the
[Circuit JSON writer](../neutral-format/tscircuit-writer.md), and reads the files
back with our own readers. It compares positions and sizes with `expected.json`
within 0.001 mm, and pads and their drills with the scripted sizes times 0.0254
within 0.00001 mm. "Noted" means left out, with an encode note at that object's
path. We have not opened these files in KiCad or in tscircuit's own tools.

| Content | KiCad: read back | KiCad: noted | Circuit JSON: read back | Circuit JSON: noted |
|---|---|---|---|---|
| Outline with its arc and cut-out | 12 | 0 | 0 | 12 |
| Thickness | 12 | 0 | 0 | 0 (see below) |
| Placements (position, rotation, and side) | 48 | 0 | 48 | 0 |
| Part values | 48 | 0 | 0 | 48 |
| Package names | 0 | 48 | 0 | 48 |
| Pads | 65 | 34 | 63 | 36 |
| Plated pad drills | 10 | 6 | 8 | 8 |
| Unplated board holes | 5 | 3 | 0 | 8 |
| Tracks with their widths and net | 30 | 0 | 30 | 0 |
| Vias | 0 | 20 | 0 | 20 |
| Pours | 0 | 6 | 6 | 0 |
| Net names on copper | 10 | 11 | 10 | 11 |

- **No Fusion test board reaches Circuit JSON as a readable file yet.** Every
  one has a rounded corner, and the writer writes only straight outlines. It
  leaves out the whole `pcb_board` element, with a note at the boundary, and our
  reader refuses a file without one. The test checks that refusal, then adds a
  plain board element of its own to measure the other rows.
- **The thickness is lost without a note in Circuit JSON.** It belongs to the
  omitted `pcb_board` element, and the note names only the boundary. The test
  records this gap in the writer.
- **Vias.** The converter gives every via an unknown type, because the reader
  model has none, and both writers require a known type. A through via's span
  also ends on the last copper entry in the layer list, which can be an unstacked
  layer or the reader's "all copper layers" entry, so the type alone is not enough.
- **Pads.** The pads of the bottom-side parts R4 and R5 have a half-turn of their
  own in the neutral document, and both writers leave out turned pads. Circuit
  JSON also leaves out the long pad of J1, an oval with a round hole.
- **Drills on two-layer boards.** f04, f05, and f06 declare the inner layers
  Route2 and Route15 but do not stack them. The neutral document lists both as
  copper, and the KiCad writer keeps a drilled pad only when it has copper on
  every copper layer, so it leaves out both pads of J1 and the 2 mm hole on each
  of the three boards. The five four-layer boards keep theirs.
- **Unplated holes.** Circuit JSON leaves them out because the converter carries
  a board hole as a pad, not as a stand-alone drill.
- **Nets.** SIG comes back on the tracks. B1 and f13's SIG are only on vias. GND
  is only on the pour, which Circuit JSON writes without its net.
- **Thickness of the four-layer boards** is compared with the 1.5225 mm the files
  hold, not the designed 1.505 mm (see the stack mismatch above).
- Curved tracks come back from Circuit JSON as chords within 0.0001 mm, with a
  `geometry.approximated` note.

## Still not read

Cloud library links and manufacturing settings, which the contributor expects
the XML export to drop (to be confirmed in Fusion); the autorouter and design
rule sections (counted as not read); the `.sch` schematics; everything in the
list above that no design covers yet.
