# DipTrace reader: plan

"Specification" is the document in [sources.md](sources.md). A name such as `03-pads` is a board of ours in `crates/diptrace/tests/boards`. "To confirm" means that we use it, or leave something out, without a full proof.

## The file

| Fact | Where |
|---|---|
| The root is `Source` with `Type="DipTrace-PCB"`, a `Version`, and `Units` of `mm`, `inch`, or `mil`. The extension is `.dipxml`, and the text is UTF-8 with a byte-order mark | Specification; all boards |
| All lengths are in the file's units, rounded to them | Specification; `09-units` is `01-base` in inches and mils |
| Y runs upward. The specification says "stored flipped" of the outline; the program saves it upward like everything else | `01-base`: the corner (50, 30) is the upper right one on the screen and in the Gerber |
| A file has one unused pad style with sizes below zero | All boards |

## Outline and cutouts

| Fact | Where |
|---|---|
| A point with `Arc="Y"` is the middle of a three-point arc from the point before to the point after | `02-outline`: radii 5 and 3 mm in the Gerber |
| A cutout is a drawing on the layer `Board Cutout`. Two arcs can make a circle | `02-outline` |

## Layers and stack

| Fact | Where |
|---|---|
| `CopperLayers` lists the copper from top to bottom. `LayerStackItems` lists all sheets; an item with `Lay="-1"` is not copper | Specification; `08-stack-nets` |
| The outer sheets are solder resist, so the board's thickness runs from the top copper to the bottom copper | `08-stack-nets` |
| The copper of a layer of the type `Plane` is not in the file. We leave it out, with a note | `10-via-marks`, `12-layers` |
| To confirm: whether a drawing on a plane layer is copper or a gap. We leave it out, with a note | `12-layers` |

## Parts

A part has a place, a side, an angle, and a pattern. The pattern is always drawn as for a part on the top. For a part on the bottom it is mirrored left to right first, then turned counter-clockwise, then moved. `04-bottom` shows it: pad 1 of J1 lies at (36.0143, 20.7643) in the Gerber. The mark `Flip` changes nothing: the board without it exports the same copper.

`Type` tells free objects apart from parts: `Pad`, `MtHole`, `Via`, and `Fiducial`.

To confirm: `HorzFlip`. No board has it. We place the part as if it had none, with a note.

## Pads

| Fact | Where |
|---|---|
| Shapes: `Ellipse`, `Obround`, `Rectangle`, `Polygon`, `D-shape`, `Fiducial`. An ellipse with unequal sides is a real ellipse. A fiducial is round and states only its width | `03-pads`, `11-parts` |
| `Corner` is a part of the shorter side in percent, not a length: 0.3 on a side of 1.2 mm is a radius of 0.0036 mm, and 25 on 1 mm is 0.25 mm | `03-pads`, `11-parts` |
| A D-shape is a half circle over its whole width on top of straight sides | `03-pads`, `11-parts` |
| `XOff` and `YOff` move the copper. The hole stays on the pad's place | `03-pads` |
| A mounting hole states its drill and a keepout. It is not plated | `03-pads` |
| `TopMask="Open"` with `CustomSwell` opens the mask that far, and `TopPaste="No Solder"` leaves out the paste. Other words give a note | `07-drawings` |

## Traces and vias

A piece's layer, width, and arc stand on the point where it ends (`05-tracks`).

A `ViaStyle` on a point is a mark, not always a hole. DipTrace leaves the mark behind when a trace no longer changes its layer there. The mark is a hole only when both hold:

1. Pieces on two copper layers meet at the point.
2. One trace goes on there on the other layer, or a trace ends there joined to something (`Connected1` or `Connected2` is not `Free`).

`10-via-marks` and `13-via-joins` show it: the drill files have exactly the holes that this rule gives, and none for the other marks. A via that the file lists as an object of its own is always a hole.

## The copper of a pour

The file saves what DipTrace draws for every filled pour, in the element `CopperPourFillsZ` at the end of `Board`. The specification does not name it. It is Base64 text of a raw deflate stream. Unpacked, it is text, with numbers in the file's units:

| Line | Meaning |
|---|---|
| `F n` | What follows belongs to the pour at position n in the list |
| `L count`, then x1 y1 x2 y2 island for each | The lines that fill the area, drawn with the pour's `LineWidth` |
| `P island count`, then x y for each | An edge, drawn with the same pen |
| `S count`, then x1 y1 x2 y2 width island for each | The spokes to pads, each with its own pen |

In `06-pour` (solid) and `12-layers` (crossed lines) each of these lines is in DipTrace's Gerber file, with that pen. We merge them into areas. Our area of the solid pour is within 0.1 percent of what the Gerber's lines cover.

A pour that was not filled when the board was saved has no copper in the file (`06-pour`, second board). A note says so.

## Texts

The height of a capital is 0.25523 mm for each point of the font size, measured in the Gerber between the middles of the pen, and the pen is 0.039216 mm for each point when `FontWidth` is -2 (`07-drawings`). We draw the texts in our own letters.

## Not read yet

- Names and values that DipTrace prints beside its parts, dimensions, tables, pictures, and keepouts. Notes count them.
- 3D models. The file names a model file on the designer's computer; we keep that name as a field of the part.
- The binary `.dip` format.
