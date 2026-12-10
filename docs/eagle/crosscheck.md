# Eagle CAM cross-check status

This cross-check covers **1 of the 10 pinned boards**, Edge, measured on
December 8, 2026. The other nine boards have no matching
published Gerbers; their inventory rows remain unchanged in
[gerbers.tsv](../../fixtures/eagle/gerbers.tsv).

Edge is pinned at `9efcf61f287932238491e4a1fd18f7a280a244c0`.
The reference is the whole panel, not a single board extracted from it.

## Reproduce on a build machine

With `DUTCHMAN_EAGLE_BOARDS` pointing to the pinned `<name>.brd` files and
`DUTCHMAN_EAGLE_GERBERS` pointing to the reference root:

```sh
tools/layer-compare/run_eagle_crosscheck.sh
```

The script builds the command and neutral-geometry example,
checks both fixture hashes, stages our explicit role job, writes both packages,
exports both readers' neutral geometry, and prints comparison tables and notes.
It uses `python3` (with Shapely) unless `EAGLE_CROSSCHECK_PYTHON` is set.
All output is under `output/eagle-crosscheck/` (or `EAGLE_CROSSCHECK_OUT`); `result.json` retains the result.


The comparison uses `read-geometry.json`, never the drawn overlays or STEP
solids. The package drawing budget and face limit cannot remove measured
regions. Both readers' geometry is clipped to the Eagle panel outline and
cutouts. The CAM job that wrote the published Gerbers placed the panel at an
offset from the `.brd` frame, so we fit exactly one translation, from the
whole-panel top mask openings, and move the reference by it; nothing else is
fitted. Curves use 1024 segments per circle.
Copper rows measure retained copper images; mask rows measure openings.
Hole rows measure the union of retained drills, separately from copper images.
All notes from both packages and both raw reads are retained in the result.
Omitted reader data is absent from measured geometry, not treated as agreement.
Text is explicitly excluded and counted. These are not fabrication certificates.

## Results (Edge, 1 of 10)

Registration: the reference moved by (−12.6365, −7.2391) mm, that is
(−0.4975, −0.2850) inch; the opposite panel corners then agree to 0.0005 mm.

Each row compares the Eagle reader's geometry with the Gerber reader's, inside
the Edge board outline. "Eagle outside reference" is what we draw that the
fabrication files do not have, and "farthest" is how far any of it lies from
the reference copper or opening.

| Row | Eagle (mm²) | Reference (mm²) | Eagle outside reference (mm²) | Farthest (mm) | Reference outside Eagle (mm²) |
|---|---:|---:|---:|---:|---:|
| Copper 1 (top) | 269.927 | 269.830 | 0.161 | 0.0008 | 0.063 |
| Copper 2 | 55.862 | 1277.833 | 11.835 | 0.1783 | 1233.806 |
| Copper 3 | 60.549 | 1266.378 | 12.677 | 0.1783 | 1218.507 |
| Copper 4 (bottom) | 215.087 | 1215.804 | 0.111 | 0.0008 | 1000.827 |
| Mask openings top | 331.321 | 332.849 | 0.131 | 0.0011 | 1.659 |
| Mask openings bottom | 231.852 | 232.078 | 0.016 | 0.0003 | 0.242 |
| Holes | 54.383 | 0 | not compared | | |

What the rows show:

- **Outer copper and both mask sides agree within 0.0011 mm** wherever both
  readers draw something. The few hundredths of a square millimeter left are
  curve sampling along tens of thousands of edges.
- **Copper pours are not in a `.brd`.** Eagle saves a pour's boundary, not its
  computed fill, so the reader leaves pours out with a note ("unresolved polygon
  pours ... saved boundaries are not computed fills"). That is the large
  "reference outside Eagle" area on copper 2, 3, and 4.
- **Inner pads and vias reach up to 0.178 mm past the reference.** The reader
  takes via diameters from the outer annulus rules and says so ("1638 via
  diameters taken from outer annulus rules ...; inner/microvia rules not
  evaluated"); Eagle's inner-layer rule gives smaller inner rings.
- **Unplated holes** carry no copper on a real board. The reader models them as
  pads the size of the hole, which the package's drill removes, so the
  comparison leaves their copper out and keeps their mask and drill.
- **Holes are not compared**: the published drill files cannot be read (below).

Notes from the Eagle read, grouped: design data the board model has no place
for (approved, contactref, param, description, and similar elements); 12
separate panel contours (80 pieces), where we keep the largest; 1647 texts
excluded from the measurement; layers 31, 35, 39, 41, 42, 46, and 51 not drawn;
45 unresolved polygon pours; edge drills that do not form a notch; and the via
annulus and stroke-text approximations above. `result.json` keeps every note
from both readers.

## Found

The build host reports that both readers read the panel. Paste is omitted;
2196 open profile paths and 88 closed paths outside the board edge are dropped.
The package drawing loses 15713 areas at its 200000-point budget and flattens
some overlays. Those display limits no longer supply the measured geometry.

The drill-file warning is not caused by numeric suffixes or path matching.
Content detection previously discarded files beginning `%` then `M48`, so the
job called them missing. Detection now gathers such candidates; the existing
strict drill parser rejects the leading percent with a specific omission note.
The reference files additionally use `M72` and fixed coordinates without the
unit and format declarations required by our documented rules. We do not guess
a scale or add undocumented drill syntax from third-party CAM files. Full drill
measurements remain blocked on an allowed source for those constructs or a
conforming independently generated reference. The regression is hand-written.
