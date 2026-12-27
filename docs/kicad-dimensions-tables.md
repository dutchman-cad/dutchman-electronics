# KiCad 10 board annotations

We made `k10-dims-tables` with KiCad 10.0.8, using our CC0 builder and
coordinates in its README.txt. We inspected the STEP layer geometry generated
with tracks, pads, zones, silkscreen, and soldermask enabled. We used the
comparison harness's `ref_layers` geometry and intersected it with horizontal
bands separating each kind of board item. For mask we measured openings:
the board rectangle minus the exported mask sheet.

| Item | Copper / silk area per face (mm²) | Mask opening area per face (mm²) |
|---|---:|---:|
| Aligned dimension | 0 | 0 |
| Orthogonal dimension | 0 | 0 |
| Radial dimension | 0 | 0 |
| Leader dimension | 0 | 0 |
| Center dimension | 0 | 0 |
| Grouped rectangle | 5.141119 | 5.141119 |
| Table with cell text | 23.440491 | 23.432224 |
| QR barcode and caption, top | 33.838649 | 35.005235 |
| QR barcode and caption, bottom | 33.838628 | 33.844100 |
| Image on top silk | 0 | 0 |

For STEP display we leave dimensions and images out with Info notes because
the STEP export also leaves them out. The ordinary reader retains dimension
reference strokes and saved text positions, as described below. A group is only metadata; its members are read once
as ordinary board items. Tables become border segments and cell texts.
Mask cell texts cut openings rather than adding ink. This rendering policy
is confined to KiCad; the other readers retain their drawing policy.

We read QR barcode text, size, position, rotation, layer, error correction,
caption height, and caption visibility. Modules become filled rectangles on
silkscreen and copper, and openings on mask. Captions use the existing KiCad
stroke-text renderer. We use the MIT-licensed `qrcodegen` encoder with the
stored error correction level, without automatically increasing correction.

The measured CC0 symbol is 21 by 21 modules, with 224 dark modules and pitch
8/21 mm. Its bounds are exactly the stored 8 by 8 mm square. There is no added
quiet zone or outline. The saved format bits specify L correction and mask 0.
The row-major STEP sample is in `k10-dims-tables.qr.txt`, beside the board;
the regression compares all 441 generated cells on each of the six layers,
reflecting bottom layers as the independent STEP cell probes show. The caption
starts 1 mm below the symbol and uses the stored 1.27 mm height with the
default size/8 pen. The board README records the measured ink bounds.

Knockout QR codes cut the dark modules and visible caption out of one backing.
We measured its margin as one tenth of the square symbol size (0.8 mm for
our 8 mm probe) around the combined symbol and caption ink
bounds. Hiding the caption leaves a 9.6 by 9.6 mm backing around the 8 mm symbol.
The neutral text model can carry additional cutout contours and backing bounds;
ordinary text keeps its existing knockout behavior. Touching module cutouts are
united before subtraction so connected QR cells remain valid polygons.

We verified automatic mask 0 and correction L against every cell of the STEP
sample. Barcode rotation turns both modules and caption about the stored center,
with no automatic upright text adjustment. KiCad program-output probes at 0,
90, 180, 270, and 37 degrees independently confirm the direction and bounds.
The board README records the measurements and count derivations.

Unsupported barcode kinds and invalid encoding settings receive Dropped notes.
The probe uses QR; Code 39, Code 128, Data Matrix, and Micro QR remain outside
this measurement. Caption strokes use our existing KiCad approximation, so
complete caption boundaries and mask/silk outline simplification retain that
renderer's small differences. We have not validated broader table styles such
as merged cells, wrapping, noncentered text, or rotated tables.

The STEP layer check also exposes a reference difference: the top mask opens
232 cells, including eight light cells in the intended 224-dark-cell QR matrix.
We keep the encoded matrix on that layer. Bottom copper, silk, and mask match
the horizontally reflected matrix exactly; top copper and silk match it directly.
The board README lists the eight extra top-mask cells and measured areas.
Our ordinary mask opening area is about 33.849723 mm2 per face; STEP gives
35.005235 on top and 33.844100 on bottom. Full top-mask boundary parity is
therefore not claimed. Caption outline areas retain small stroke-renderer
differences on copper and mask; the symbol's geometry is checked cell by cell.


### Controlled mask probes

Our CC0 `k10-qr-mask-probes` board isolates this difference from tables,
dimensions, captions, and neighboring shapes. KiCad 10.0.8's raw barcode
polygons agree on F.Cu, F.Mask and B.Mask after bottom reflection for four
payloads, including a version 3 symbol. STEP changes cells after those polygons
are formed. The eight original cells are three complete white islands of
four, two, and two modules. Their disappearance adds exactly
`8*(8/21)^2 = 1.160997732 mm²` to the symbol opening.

The same eight cells disappear at sizes 4, 8, and 16 mm, at a second position,
and with an overlapping different barcode on copper or silk. Board mask
expansion 0.2 mm and minimum mask web 0.3 mm leave all sampled cells unchanged.
Rotation changes the result: CC0 has 7 front/2 back extra openings at 90 degrees
and 3/3 at 37 degrees. Different payloads also affect the back mask: CC1 has
4/3 extras and hello 1/5. Knockout has 0/9 extras relative to its raw complement.
The longer version 3 probe even loses some intended front openings.

These observations rule out a different front-side encoder pattern and do not
support an expansion or neighboring-layer rule. They locate the discrepancy
between raw polygons and STEP geometry; they do not establish the exporter's
internal cause. We retain the encoded geometry because no general rule for
matching these export defects has been established. The probe README and
cell snapshots record exact settings and every changed cell. The regression
checks the three independently measured version 1 matrices on both mask faces at three
sizes and three rotations.

The longer payload's raw matrix also differs from our encoder's automatic
pattern. We retain its raw sample to separate raw-to-STEP defects from this
additional encoder-parity limit; the regression claims parity only for CC0,
CC1, and hello. Arbitrary payload encoding choices remain unvalidated.


The complete board comparison retains two passing silk faces (Hausdorff
0.002717 mm), two copper failures (0.018660 mm), a bottom-mask failure
(0.018719 mm), and the top-mask failure (0.761905 mm). Copper net area
differences are about 0.302%; mask net area differences are below 0.006%.
These small whole-board percentages do not conceal the local missing islands.
We do not claim full layer-boundary parity.

## Tables and other barcodes in a converted board

A converted KiCad board gets a table again, not only its lines and texts, and the barcodes that we
do not draw keep their settings; see
[What a KiCad source keeps](neutral-format/kicad-writer.md#what-a-kicad-source-keeps). Other outputs
get the lines and texts of a table, and a note for each such barcode.

## Dimension reference drawings

We read aligned, orthogonal, radial, leader, and center dimensions, of the board
and of footprints, whose dimension points are board coordinates. We draw what
KiCad 10.0.9 plots for our CC0 `k10-dimension-arrows`: extension lines, the
dimension line, arrowheads (two wings at 27.5 degrees, each `arrow_length`
long, and a tail of twice that behind an inward arrow), the center cross and
leader of a radius, and the cross of a center mark. We keep each saved `gr_text`
without computing its number, units, or position again.

We leave out the line from a leader's or a radius dimension's end to its text,
and the frame around that text: they follow the text's extent in KiCad's font.
A dimension line with its text in it (text position mode 1) is drawn whole.

A converted KiCad board gets real dimensions again, with the tokens of KiCad's
published format, for dimensions on silkscreen and note layers. So does an Eagle
board, for the dimensions that [its reader keeps](dimensions.md). The neutral
document keeps each one in the `board_neutral.dimensions` extension beside its
lines and text; a record whose lines were changed is not used. Dimensions on
copper and mask layers, and every dimension in other formats, are fixed lines
and text, and a counted note says that they no longer follow the board.
Circuit JSON gets the lines and text, not its own dimension elements.

`tests/dimensions.rs` and `tests/dimension_arrows.rs` check the strokes within
0.001 mm. STEP display keeps its measured omission. Malformed geometry and
unsupported dimension kinds receive Dropped notes instead of partial strokes.
