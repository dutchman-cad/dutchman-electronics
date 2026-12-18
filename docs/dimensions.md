# Dimension annotations

We describe the current reader behavior, not proposed reader changes. “None” means no dimension lines, arrows, or text are emitted;
it does not mean the source drawing has no annotation. We distinguish dimension
annotations from ordinary artwork, and Eagle's Dimension outline layer from
Eagle dimension elements. We use only the evidence linked below.

| Format and dimension kind | Lines, arrows, and text drawn | Output layer and saved-layer evidence | Test function |
|---|---|---|---|
| KiCad aligned | Extension lines, the dimension line, and saved text in ordinary display; arrowhead wings omitted with a Dropped note; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`aligned_extensions_arrow_tips_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad orthogonal | Extension lines, the dimension line, and saved text in ordinary display; arrowhead wings omitted with a Dropped note; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`orthogonal_extensions_arrow_tips_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad radial | Radius line, extension, and saved text in ordinary display; automatic text connection and arrowhead wings omitted with Dropped notes; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`radial_radius_extension_arrow_tip_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad leader | Reference line and saved text in ordinary display; automatic text connection, frame, and arrowhead wings omitted with Dropped notes; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`leader_reference_line_arrow_tip_and_saved_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| KiCad center | Center cross in ordinary display, with no arrows or text; none in STEP display | The dimension's saved layer; the fixture uses F.SilkS, B.SilkS, F.Cu, B.Cu, F.Mask, and B.Mask | [`center_cross_has_no_arrows_or_text`](../crates/kicad-pcb/tests/dimensions.rs) |
| Eagle dimension element (`dtype` values not established by our local evidence) | None; generic unsupported-element Dropped note | None; note retains the supplied layer number | None: no dimension-element regression yet |
| Altium `/Dimensions6/Data` (record kinds not characterized) | None; populated stream receives a Dropped note | None; stream contents and layers are not decoded | None: no characterized CC0 dimension record regression |
| Gerber: no dimension object as such | No semantic dimension rendering; exported artwork follows ordinary graphic handling | Artwork file's mapped layer, if supported | None: no semantic dimension object to test |
| ODB++: no dimension object as such in our observed exports | No semantic dimension rendering; exported artwork follows ordinary feature handling | Feature file's mapped layer, if supported | None: no semantic dimension object to test |

The [CC0 KiCad fixture's numbers](../crates/kicad-pcb/tests/boards/k10-dims-tables.README.txt)
and [STEP observations](kicad-dimensions-tables.md) establish the five KiCad kinds
and their omission. The linked test checks the aggregate dimension note, table
text, and neighboring artwork; it is not an independent per-kind arrow test.

The [Eagle reader](../crates/eagle-brd/src/lib.rs) has no dimension-element
handler: it reports unhandled elements, including their supplied layer number.
We have no local saved `dtype` examples or accepted public description of its
value inventory. We leave that inventory unestablished rather than infer enum
values or semantics from an installation DTD. Completing one row per Eagle
`dtype` requires an allowed source with that inventory.

The [Altium reader](../crates/altium-pcbdoc/src/lib.rs) lists the dimensions
stream as unread. Our CC0 fixture README files do not characterize dimension
records, so we claim no record kinds or source layers from them.
The [Gerber source notes](gerber-sources.md) and
[ODB++ observations](odbpp/format-notes.md) describe ordinary plotted features;
we do not reconstruct semantic dimensions from their strokes.

The [reference check](../crates/dutchman-electronics/tests/dimensions_reference.rs)
requires each named test function to have a test declaration in its linked Rust
file. “None” entries explicitly record missing coverage or inapplicable tests.
