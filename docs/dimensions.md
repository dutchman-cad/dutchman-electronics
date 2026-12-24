# Dimension annotations

We describe the current reader behavior, not proposed reader changes. “None” means no dimension lines, arrows, or text are emitted;
it does not mean the source drawing has no annotation. We distinguish dimension
annotations from ordinary artwork, and Eagle's Dimension outline layer from
Eagle dimension elements. We use only the evidence linked below.

| Format and dimension kind | Lines, arrows, and text drawn | Output layer and saved-layer evidence | Test function |
|---|---|---|---|
| KiCad aligned | Extension lines, the dimension line, and saved text in ordinary display; arrowheads; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`aligned_extensions_arrow_tips_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad orthogonal | Extension lines, the dimension line, and saved text in ordinary display; arrowheads; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`orthogonal_extensions_arrow_tips_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad radial | Center cross, leader, arrowhead, and saved text in ordinary display; the line to the text omitted with a Dropped note; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`radial_radius_extension_arrow_tip_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad leader | Leader line, arrowhead, and saved text in ordinary display; the line to the text and the frame omitted with a Dropped note; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`leader_reference_line_arrow_tip_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad center | Center cross in ordinary display, with no arrows or text; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`center_cross_has_no_arrows_or_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| Eagle dimension without a `dtype`, with level or upright ends | Two extension lines, the dimension line, two arrowheads, and the computed length; the arrows and extension lines are our own choice | The dimension's saved layer, when it is silkscreen or a documentation layer | [`ends_place_and_length_are_kept`](../crates/eagle-brd/tests/dimensions.rs) |
| Other Eagle dimensions (any `dtype`, slanted ends, or a third point that is not beside the middle) | None; a Dropped note with the points, the type, and the reason | None; the note names the layer | None: our sources do not show what they measure |
| Altium dimensions of the two kinds on openly licensed boards | The shown number only; lines and arrows are not drawn, with a Dropped note | The mechanical layer the record names; only a read that draws mechanical layers | [`numbers_are_drawn_where_the_record_puts_them`](../crates/altium-pcbdoc/tests/dimensions.rs) |
| Gerber: no dimension object as such | No semantic dimension rendering; exported artwork follows ordinary graphic handling | Artwork file's mapped layer, if supported | None: no semantic dimension object to test |
| ODB++: no dimension object as such in our observed exports | No semantic dimension rendering; exported artwork follows ordinary feature handling | Feature file's mapped layer, if supported | None: no semantic dimension object to test |

The [CC0 KiCad fixture's numbers](../crates/kicad-pcb/tests/boards/k10-dims-tables.README.txt)
and [STEP observations](kicad-dimensions-tables.md) establish the five KiCad kinds
and their omission. The linked test checks the aggregate dimension note, table
text, and neighboring artwork; it is not an independent per-kind arrow test.

The [Eagle reader](../crates/eagle-brd/src/dimensions.rs) keeps the dimensions
whose three points our sources explain. [What they show](eagle/format-notes.md#dimensions)
covers dimensions without a `dtype`. We leave the `dtype` values unread rather
than infer their meaning from their names or from an installation DTD. One test
board would show them: see the same section.

## Altium

The [Altium reader](../crates/altium-pcbdoc/src/dimensions.rs) draws the number of
a dimension and not its lines or arrows. Our CC0 boards have no dimension. What
follows is from openly licensed boards.

- `/Dimensions6/Data` is a run of records: two bytes, a `u32` length, and that
  many bytes of `|KEY=VALUE` text ending in NUL. Each has `DIMENSIONKIND` and
  `LAYER`.
- The boards' track, arc, and text records do not repeat a dimension: none of them
  draws its lines, arrows, or number.
- `/WideStrings6/Data` holds each shown number with its prefix and suffix. No
  text record points to these entries, and they are in the order of the
  dimensions. We draw them only when there is exactly one such entry for each
  dimension and each holds the measured length.
- That length is the distance from `REFERENCE0POINTX`/`Y` to
  `REFERENCE1POINTX`/`Y` along `ANGLE`, in `TEXTDIMENSIONUNIT` (`Millimeters` or
  `Centimeters`) with `TEXTPRECISION` decimals.
- `TEXT1X`/`Y` is the left end of the number's baseline and `TEXT1ANGLE` its
  angle. `TEXTHEIGHT` and `TEXTLINEWIDTH` size it. This rests on the places of
  the numbers beside their measured points on the boards, not on a picture from
  Altium.
- We draw numbers only for `DIMENSIONKIND` 1 and 6, `FONT=DEFAULT`,
  `USETTFONTS=FALSE`, unmirrored, on Mechanical 1 to 16: what the boards show.
- The boards place the line by different fields for the two kinds. No rule for
  where the line runs holds on two boards, so we draw no line, arrow, or
  extension line, and fill no `Board::dimensions`.

One test board would settle the rest: each kind of dimension that Altium offers,
once, on its own mechanical layer, all in millimeters with two decimals. Measure
30 mm along X, 20 mm along Y, and 25 mm on a slant of 30 degrees, each with its
line 5 mm from the measured points; a radius of 4 mm and a diameter of 10 mm; an
angle of 45 degrees; and a leader with the text `A1`. Add one dimension of 15 mm
on Top Overlay. Its README.txt gives each kind's name in Altium, every point that
was clicked, and the text shown.

The [Gerber source notes](gerber-sources.md) and
[ODB++ observations](odbpp/format-notes.md) describe ordinary plotted features;
we do not reconstruct semantic dimensions from their strokes.

The [reference check](../crates/dutchman-electronics/tests/dimensions_reference.rs)
requires each named test function to have a test declaration in its linked Rust
file. “None” entries explicitly record missing coverage or inapplicable tests.
