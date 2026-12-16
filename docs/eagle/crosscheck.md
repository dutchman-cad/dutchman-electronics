# Eagle CAM cross-check status

This cross-check covers **1 of the 10 pinned boards**, Edge. The other nine boards have no matching
published Gerbers; their inventory rows remain unchanged in
[gerbers.tsv](../../fixtures/eagle/gerbers.tsv).

Edge is pinned at `9efcf61f287932238491e4a1fd18f7a280a244c0`.

## Status

Not measured now: the comparison that produced the area table and the per-row findings for Edge was removed, because the tool depended on OpenCascade and Shapely, which this project no longer uses. We withdrew the table and its numbers. Independent checks will return later using SolidCraft's own tools.

Edge is still the one board with published Gerbers that match the pinned panel. The reference is the whole panel, not a single board extracted from it. The CAM job that wrote those Gerbers placed the panel at an offset from the `.brd` frame, so any comparison must fit exactly one translation, from the whole-panel top mask openings, and nothing else.

What we know from reading the files, without that comparison:

- **Copper pours are not in a `.brd`.** Eagle saves a pour's boundary, not its computed fill, so the reader leaves pours out with a note ("unresolved polygon pours ... saved boundaries are not computed fills").
- **Via diameters** come from the outer annulus rules, and the reader says so ("via diameters taken from outer annulus rules ...; inner/microvia rules not evaluated"). Eagle's inner-layer rule gives smaller inner rings.
- **Unplated holes** carry no copper on a real board. The reader models them as pads the size of the hole, which the package's drill removes.
- **Text** is excluded from any such comparison and counted.

## Found

The drill-file warning is not caused by numeric suffixes or path matching.
Content detection previously discarded files beginning `%` then `M48`, so the
job called them missing. Detection now gathers such candidates; the existing
strict drill parser rejects the leading percent with a specific omission note.
The reference files additionally use `M72` and fixed coordinates without the
unit and format declarations required by our documented rules. We do not guess
a scale or add undocumented drill syntax from third-party CAM files. Full drill
reads remain blocked on an allowed source for those constructs or a
conforming independently generated reference. The regression is hand-written.
