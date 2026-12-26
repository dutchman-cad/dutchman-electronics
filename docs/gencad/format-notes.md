# What our own GenCAD exports show

Every fact here comes from exports of our own CC0 boards, made with KiCad 10.0.9 run as a program (`kicad-cli pcb export gencad`), and from comparing them with the boards. The files are in [`crates/gencad/tests/boards`](../../crates/gencad/tests/boards/README.txt). We measured all 218 boards of `crates/kicad-pcb/tests/boards` this way on December 24, 2026; we commit the exports that show something. We compared pads with the outlines that KiCad's own board scripting gives for each pad and layer, and tracks with their ends, middles, widths, and nets.

One program wrote every one of these files. What another program writes differently is not known, and a meaning marked **KiCad only** is used only for a file whose `USER` line begins with `KiCad`.

## Text

| Fact | Proof |
|---|---|
| A section opens with `$NAME` and closes with `$ENDNAME`. Lines between sections are empty. | Every export |
| A record is one line of words with spaces between them. Names are in quotation marks, except pads, padstacks, and tracks. | Every export |
| A quotation mark inside a name is written `\"`. A backslash before any other character is itself. | A probe with the part value `1"0 k\x é`: `PART "1\"0 k\x é"`. Not committed. |
| The text of `SHEET` has no such mark: `SHEET "RefDes: R 1, Value: 1"0 k\x é"`. | The same probe |
| Text is UTF-8. | The same probe |

## Header

| Fact | Proof |
|---|---|
| `GENCAD 1.4`, `USER "KiCad 10.0.9"`, `DRAWING "<file name>"`, `UNITS INCH`, `INTERTRACK 0`. | Every export |
| `REVISION` has the board's revision and a space. It is not read, and a note says so when it is not empty. | `k10-all-features`: `"C1 "`; `" "` in every other export |
| With `UNITS INCH` every length is in units of 25.4 mm, sizes included. | Every pair |
| X runs right and Y runs up. A point of KiCad's page at (X, Y) mm is written as (X, -Y) / 25.4. | `k10-one-resistor`: (125, 115) is `PLACE 4.921… -4.527…`; `gencad-negative`: (-25, -15) is `PLACE -0.984… 0.590…` |
| `ORIGIN x y` is the point to subtract from each board coordinate to get the page point. It is not subtracted from pads and pins. | `gencad-origin.stored`: drill origin (110, 125), `ORIGIN -4.330… 4.921…`, `PLACE 0.590… 0.393…`, and the same part without that option at `PLACE 4.921… -4.527…` |
| With `--use-drill-origin` alone the coordinates count from the drill origin and `ORIGIN` stays `0 0`, so the file does not say where the page was. | `gencad-origin.used` |

## Outline

`$BOARD` holds `LINE x1 y1 x2 y2`. KiCad 10 writes a curve as short straight lines; the longest distance from the curve is that of KiCad's own polygon, not ours. An `ARC` there is read as in pads and tracks. None of our exports has an empty `$BOARD`; the reader takes one as a board without an outline and says so.

## Pads

| Fact | Proof |
|---|---|
| `PAD name shape drill` opens a pad; the lines after it draw it. `CIRCLE x y r` is a center and a radius. `RECTANGLE x y w h` is the lower left corner and the size. | `k10-one-thru-hole-pads`, `k10-one-resistor` |
| `ARC x1 y1 x2 y2 xc yc` runs counter-clockwise from the first point to the second about the center. | Rounded pads of `k10-pad-shapes`; the arc of `k10-one-track-arc-via`, which the board has clockwise and the export has with its ends swapped |
| The pieces of a `POLYGON` pad come in the order of its edge, but some run backward. | `k10-pad-shapes` |
| Copper that is set off from its hole has its own center; the pad's zero point is the hole. | `k10-round-drill-offset` |
| `PADSTACK name drill`, then `PAD padname layer 0 0` for each copper layer. `0 0` is all we have seen after the layer. | Every export with pads |
| A padstack with no `PAD` line has no copper: a bare hole, or with a drill of 0 an opening in the mask or paste. | `k10-mask-faces`, `k10-bare-openings` |
| Two pads or padstacks may have one name when they are the same. | `k10-all-features`: vias with the same size and different protection. When they differ, we keep the first one and count the others in a note. |

## Layers

`TOP` and `BOTTOM` are the outer copper layers. **KiCad only:** the inner ones are `INNERn` with n going down by two from the top: `INNER-1`, `INNER-3` on a board of four layers and `INNER1`, `INNER-1`, `INNER-3`, `INNER-5` on one of six (`k10-buried-via`: the buried via joins In1 to In4, the blind one F.Cu to In2, the micro via In4 to B.Cu). The file has no list of its layers, so a layer that no pad, via, or track uses is not in it (`k10-four-layer`).

**KiCad only:** with `--flip-bottom-pads` the parts on the bottom use padstacks named like another one with an `F` at the end. Their layers are not the board's (`INNER13` and `INNER1` on a board of two layers), while the padstack without the `F` has the right ones. We read that one instead (`k10-one-bottom-resistor.flip`, `k10-oval-drills.flip`).

## Tracks and vias

| Fact | Proof |
|---|---|
| `TRACK name width` in `$TRACKS`; in `$ROUTES`, `TRACK name` and `LAYER name` hold until the next one, also over a new `ROUTE`. | `k10-copper-nets`: the track of the second route has no `LAYER` |
| `ROUTE "name"` is the net. **KiCad only:** copper on no net is under `ROUTE "_noname_"`. | `k10-copper-nets` |
| `VIA padstack x y ALL drill name`. `ALL` stands there for blind and buried vias too; the layers are those of the padstack. | `k10-buried-via` |
| The `TRACK` line before a via names no track of `$TRACKS`. | `k10-one-track-arc-via` |

## Parts

| Fact | Proof |
|---|---|
| `PIN name padstack x y TOP turn 0`: a place and a counter-clockwise turn in the part's frame. | `k10-pad-shapes-turned` |
| `PLACE x y` and `ROTATION r`: the part's frame is turned counter-clockwise by r and moved to the place. | `gencad-turned` |
| A part on the bottom has `LAYER BOTTOM` and `SHAPE name MIRRORX FLIP`. Its frame is first mirrored across its own X axis (y becomes -y), then turned by `ROTATION` counter-clockwise as seen from the top, then moved. `TOP` in its padstacks is then the bottom of the board. | All bottom pads of our boards; mirroring across Y instead misplaces 55 of the 481 pad drawings we compared |
| `DEVICE` names a record in `$DEVICES` with `PART` (a value) and `PACKAGE` (the footprint). Parts that share a footprint share one record, so `PART` is the value of the first of them. | `k10-all-features`: R1 is 10k and R3 is 4k7, both with `PART "10k"` |
| **KiCad only:** `SHEET "RefDes: R3, Value: 4k7"` has the part's own value. | `k10-all-features` |
| **KiCad only:** a pad without a number is `PIN "none"` (`"none_0"` and so on with `--unique-pins`). | `k10-one-thru-hole-pads`, `k10-bare-openings.pins` |
| `NODE part pin` under `SIGNAL net` puts every pin of that name on the net. | `k10-copper-nets`, `k10-all-features` |

## What the export loses or gets wrong

These are faults of the file, so no reader can undo them. A note says so for the pads drawn as polygons.

- **Trapezoids are upside down.** `k10-pad-shapes` pad 2 is 2 mm wide at the top; the export is 4 mm wide there. All trapezoids of one size are one pad in the file, whichever side is the short one. So pads 3 and 4 of that board, whose slopes differ, are drawn as pad 2 there: 4 x 2 mm instead of 3 x 3 mm and 4 x 2.5 mm.
- **Pads with cut corners are turned twice** when the pad or its part is turned: the drawing has the turn already, and `PIN` or `ROTATION` adds it again (`k10-pad-shapes-turned`: pad 4 of U1; pad 3 of U2).
- **`TEXT` puts texts on the silkscreen that are not there.** On `k10-one-resistor` the value `10k` is on `F.Fab`; the export says `SILKSCREEN_TOP` for it, as for the name. So we do not draw `TEXT`, and count it in a note.
- **A slot has only one size**, along the pad's own X axis (`k10-oval-drills`), so it reads as a round hole.
- **A pad has one shape for all layers**, the front one (`k10-padstack`). In the same file the pad of U2, a rectangle of 3 x 1.5 mm on the front, uses the drawing of U1's pad 4, a rounded rectangle of 2 x 1.6 mm.
- **A pad can lose its copper.** In `k10-bare-openings`, pad A of J1 is copper of 1.25 x 0.6 mm. The file gives it `PAD3`, the padstack of pads of 2 x 1 mm that only open the mask or the paste, and that padstack has no `PAD` line. We don't know when KiCad does this. A note counts such numbered pads apart from openings without a number.
- Copper pours, copper graphics, silkscreen, solder mask, paste, plating, the thickness, and the stack are not in the file.

## Unsourced

No export of ours shows these, so the reader does not read them, or says so: a unit other than `INCH`; a version other than `1.4`; the numbers after the layer of a padstack's `PAD`; a side other than `TOP` or a last number other than `0` in `PIN`; a word other than `ALL` in `VIA`; mirror words other than `0 0` and `MIRRORX FLIP`; a padstack with different pads on its layers; anything in `$ARTWORKS`; and the order of the inner layers in a file that KiCad did not write.
