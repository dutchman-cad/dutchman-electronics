# Fritzing reader: plan

Everything below comes from the sketches and pages in [sources.md](sources.md). "Observed" means that the named sketches show it. "To confirm" means that we use it, or leave something out, without a full proof.

## The file

| Fact | Status | Where |
|---|---|---|
| A `.fzz` file is a ZIP archive. It holds one `.fz` file (the sketch), and for each part that is not in the library one `part.<name>.fzp` and up to four drawings `svg.<view>.<name>.svg` | Observed | All `.fzz` sketches; `connector` and `stopwatch` carry parts |
| A `.fz` file is the same XML without the parts | Observed | `connector-fz` and `connector` |
| The root is `module` with a `fritzingVersion` attribute. It holds `boards`, `views`, `instances`, and in newer files `project_properties`. Versions seen: 0.8.7 through 1.0.6 | Observed | All sketches |
| A part file also has the root `module`, but with a `moduleId` attribute, which a sketch lacks | Observed | `adapter`, `synth` |
| Each `instance` has a `moduleIdRef` (the kind of part), a `modelIndex` (its number), a `title`, properties, and one block per view. The board is `views/pcbView` | Observed | All sketches |
| Two instances can share a `modelIndex`. One of them then has no views, so it is nothing on the board | Observed | `lamp-c`, `driver-board`, `rover` |

## Units, origin, and direction of Y

| Fact | Status | Where |
|---|---|---|
| One unit of the board view is 1/90 inch | Observed | In `connector`, six pins of a carried part have a trace, and the part's drawing gives the place of each pin in inches: with 90 units per inch, the traces end on all six to 0.001 unit |
| Y runs downward | Observed | The same traces meet the pads when the drawing, whose Y runs downward (SVG 1.1), is added without a flip |
| The board is seen from the top | Observed | Parts marked as on the bottom are mirrored, and parts on the top are not (below) |
| A board has its upper left corner at the instance's `x` and `y`, and its size in millimeters in the properties `width` and `height` | Observed | In `controller-small`, the fills of both sides then keep the same margin of about 3.6 units to all four edges |

We put the origin at the lower left corner of the board, turn Y upward, and use 25.4/90 mm per unit.

## The outline

| Fact | Status | Where |
|---|---|---|
| The board is the instance whose board view is on the layer `board` | Observed | 49 of the sketches |
| `TwoLayerRectanglePCBModuleID` is a rectangle. `BoardLogoImageModuleID` has its shape as SVG text in the property `shape`, in a group with the id `board` | Observed | `connector`; `driver-board` |
| The property `layers` is 1 or 2. On the board with 1, every trace is on `copper0` | Observed | `connector` |
| The board edge runs on the drawn path itself, not on the outer edge of its line | To confirm | `driver-board` draws its outline with a line of 0.35 mm |
| Shapes inside the largest one are cutouts | To confirm | No sketch has one |
| Shapes and texts of the board's drawing in other groups than `board` | To confirm: we leave them out, with a note | No sketch has one |

## Copper sides

`copper0` is the bottom and `copper1` the top. Observed: all wires on `copper0trace` carry `bottom="true"`, and none on `copper1trace` does.

## Traces

| Fact | Status | Where |
|---|---|---|
| A wire is an instance of `WireModuleID`. It runs from (`x`+`x1`, `y`+`y1`), its `connector0`, to (`x`+`x2`, `y`+`y2`), its `connector1` | Observed | The traces on those six pins of `connector` |
| `wireExtras` gives the width in `mils`. Traces have 24 or 80 | Observed | `lamp-c`, `connector` |
| A wire is a trace of the board only when `wireFlags` has the bit 4 (values seen: 4 and 36) | Observed | See below |
| Wires with 64 or 128 instead belong to the breadboard or schematic view. Their ends lie elsewhere, often outside the board, but the connections they state are real | Observed | In `stopwatch`, `rover`, and `steppers` their ends miss the pins that they name, and in `controller-small` they join the same pins as the traces do: 21 nets with them and 21 without |

## Vias and holes

`ViaModuleID` and `HoleModuleID` have a property `hole size` with two lengths, such as `0.4mm,0.3mm` or `0.015748in,0.011811in`: the hole's diameter, and the width of the ring around it.

The center is at `x` + (diameter/2 + ring) + 2 units, and the same in Y. Observed: for vias, the ends of all traces of 18 vias in five sketches meet that point. For holes, the sizes `3.2mm,1mm`, `3.2mm,2mm`, and `2.2mm,0.0mm` in `controller-small` and `controller-4` then all lie on the 0.1 inch grid or halfway between its lines, and without the 2 units none does.

To confirm: whether the ring of a `HoleModuleID` is copper. We read the hole without plating and leave the ring out, with a note.

## Parts

| Fact | Status | Where |
|---|---|---|
| A part's kind in the sketch, `moduleIdRef`, is the `moduleId` of a carried part file, or of a library part that the file does not carry | Observed | `connector`; `lamp-c` has only library parts |
| In the part file, `views/pcbView/layers` has the drawing's name in `image`, such as `pcb/X.svg`. The archive holds it as `svg.pcb.X.svg` | Observed | All 71 part files with a board drawing |
| `connectors/connector` has an `id` and a `name`. Under `views/pcbView`, each `p` names one layer and, in `svgId`, the drawn shape of the pin | Observed | `connector`, `adapter` |
| `transform` has the values m11 to m33, and a point goes to (m11·x + m21·y + m31, m12·x + m22·y + m32) before `x` and `y` are added | Observed | Seen from their traces, the pins of two kinds of parts in `controller-small` keep their places in the drawing for turns of 0, 90, and 180 degrees |
| A part with `bottom="true"` is mirrored left to right within its drawing's width, before the transform | Observed | `lamp-c` and `lamp-e` hold two library modules, each once on the top and once on the bottom. The pins, found from the traces, lie at 4.5 and 58.5 in a drawing 63 wide, and at 44.06 and 257.12 in one 301.18 wide |
| `<buses>` in a part file lists pins that are joined inside the part | Observed | `stopwatch` (push buttons, display) |

## Pads

Pads come only from the drawing that the sketch carries.

| Fact | Status | Where |
|---|---|---|
| The groups `copper0` and `copper1` hold the copper. One may lie inside the other, and the shapes in the inner one are on both sides. Drawing programs add endings: `copper0_1_`, `copper0-4` | Observed | `adapter`, `synth`, `stopwatch` |
| A pin is on a side when its part file names that layer and the shape is in that group | To confirm when the two disagree: we take the sides that both name | `lamp-strips` |
| Most pins are a circle without fill: a ring. Its width is the line width, and its open middle is the hole. `adapter` gives holes of 1.016 mm (0.04 inch) | Observed as a drawing; the hole's size is to confirm | No sketch states the hole's size a second time in a way that matches |
| A square frame around a ring makes the pad square | Observed as a drawing | `adapter`, `synth` |
| Pads for surface mounting are filled rectangles | Observed | `rover` |
| The drawing's size is in inches or millimeters | Observed | 66 of 71 drawings |
| Drawings without a unit in their size | To confirm: we leave their pads out | 5 of 71 drawings |
| A one-sided pad of a part on the bottom | To confirm: we leave it out | No sketch shows one with a trace |

## Silkscreen of parts

The part's drawing holds it in a group `silkscreen`. Observed: 71 of 71 carried parts with a board drawing have that group, and 69 of their part files also name the layer `silkscreen` under `views/pcbView/layers`. We read it when both name it, for parts on the top. One drawing also has a group `silkscreen0`, which we read as the bottom under the same rule (to confirm).

## Copper fills

A `GroundPlaneModuleID` instance on `groundplane` (bottom) or `groundplane1` (top) has the finished copper as SVG in its property `svg`, seen from the top on both sides. Observed: in `controller-small`, 19 percent of the points on bottom traces lie on bottom fills as saved (traces of the filled net), against 64 percent when mirrored.

- Older files hold polygons. Newer ones hold one path whose first piece is the edge and whose other pieces, which run the other way around, are the gaps (`controller-4`: 53 pieces).
- Small circles in a group `connector0pad` lie inside the copper of the same fill. We read them as copper too, which changes nothing.
- A fill states no net and no connection, so its net stays unknown.

## Areas that keep copper out

| Fact | Status | Where |
|---|---|---|
| `Copper0BlockerModuleID` (bottom) and `Copper1BlockerModuleID` (top) are rectangles. `x` and `y` give the upper left corner, and the properties `width` and `height` the size in millimeters, as for a board | Observed | `controller-small` has 11 of them, and we tried 361 points in each: none lies on the saved fill of its side. In one on the bottom, all 361 lie on the fill of the top, and the fill of the bottom ends 0.8 to 4.8 units beside its four edges |
| The side comes from the kind and the layer, which agree in all 46 areas of four sketches. `bottom="true"` also stands on some areas of the top, so we don't use it | Observed | `controller-small`, `controller-pcb`, `controller-auto`, `controller-all` |
| Whether an area keeps out traces, vias, or parts too | To confirm: we state only the fills | No sketch shows it |
| The property `connect`, always `center` | Not read | The same sketches |

## Texts

`LogoTextModuleID` (top) and `Silkscreen0LogoTextModuleID` (bottom) hold SVG with one `text`. On the bottom, the SVG's own transform mirrors it. Observed: `driver-board`. The letters' font is not in the file, so we draw our stroke letters, with a capital 0.7 times as high as the font size. That ratio is to confirm.

## Pictures

| Fact | Status | Where |
|---|---|---|
| A picture has its drawing in the property `shape`, with a size in inches, like a text. Its layer is `silkscreen`, `silkscreen0`, or `copper0` | Observed | `controller-small`, `driver-board` |
| The drawings for the bottom hold their own mirroring, `matrix(-1, 0, 0, 1, width, 0)` | Observed | The same sketches |
| Its place and turn work as for parts and texts | To confirm | The pictures then lie inside their boards |

A picture on copper states no net.

## Nets

A `connector` of an instance lists `connect` entries with the `modelIndex` and `connectorId` of what it touches. We join all of them, the two ends of each wire, and the pins of each carried `<bus>`. Net labels (`NetLabelModuleID`, property `label`) name the net. Observed: in `controller-small` each label is on one net. Power and ground symbols (`PowerLabelModuleID`, `GroundModuleID`) state a `voltage`, `5` and `0` in the sketches, and we call their nets `5V` and `0V` when no label names them. The other names are ours. A single pin with a label or a voltage is a net too.

We don't join two nets that have the same label. To confirm: whether Fritzing does.

## Unsourced

We have no proof for these, so nothing is read, and a note names what is there:

- Curved wires. No sketch has one. An unknown element inside a wire gets a warning, and the wire is drawn straight.
- The place of the parts' labels (`titleGeometry`).
- The silkscreen of a carried part on the bottom: no sketch shows where it is printed then.
- A picture or text of the top silkscreen that is marked as on the bottom.
- Solder mask, solder paste, and board thickness: the sketches state none.
- The breadboard and schematic views.

## Steps

1. Container, outline, traces, vias, holes, parts, fills, texts, pads, and nets, with tests on sketches written by hand: this change.
2. A sketch saved from Fritzing by us, with a curved wire, a one-sided part on the bottom, and a part whose hole size we set, to settle the "to confirm" rows.
3. Areas that keep copper out: done, for fills.
4. The silkscreen of parts on the bottom, once the sketch of step 2 shows where it is printed.
