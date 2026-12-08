# Eagle / Fusion Electronics support

We read UTF-8 Eagle XML boards (versions 6–9), not binary pre-6 boards.
We retain straight and circular Dimension wires as closed outlines, enclosed
cutouts, copper layer names and order from the layer setup, and design-rule stack thickness.
Missing thickness uses 1.6 mm with an Info note.

We read straight and curved signal tracks on stacked copper layers, placed
SMD rectangles with rounded corners, and round, square and octagon through-pad
copper through all copper layers. We retain component names, packages,
values, positions, rotations and mirrored side, with empty model lists.

We draw placed-package copper wires, rectangles and filled polygons as owned
geometry, including mirrored layer swaps. Missing packages retain placements;
repeated designators retain all elements with a counted warning.

We approximate missing pad diameters as 1.5 times drill and report the count.
Rounded corners and octagon dimensions follow our saved-file interpretations;
independent physical measurements remain pending. Mirrored (bottom-side) parts
are checked against the track ends their pads connect to. We omit
signal polygons because the files save boundaries rather than computed pours.
We count omitted pours by layer and wires or SMDs outside the active stack.
We cut plated through-pad drills and round vias at their saved layer spans,
including blind spans. We cut unplated board and placed-package holes. Missing
via diameters, and saved diameters smaller than the rule ring, use a counted
approximation from saved outer-annulus rules;
unavailable rules or invalid spans cause a counted omission. Via mask settings
remain unspecified. Part bodies, mask, unsupported noncopper library
graphics and other unsupported content receive Dropped notes. Open or degenerate outline chains are also noted.
Separate panel contours are noted; we currently keep the largest contour.
We have not established a single outer panel outline for Edge.

We test the [pinned public boards](../../fixtures/eagle/boards.tsv) without
committing them. See [format observations and limits](../eagle/format-notes.md)
and [the remaining roadmap](../eagle/plan.md). Fusion-specific exports remain
untested.

We draw board and placed-package silkscreen wires, arcs, rectangles, polygons
(including their edge width) and filled or ringed circles. Names and values on
25–28 are included as silkscreen; CAM print selection is not saved. This policy
is controlled by DRAW_NAMES_VALUES in the reader. Smashed name/value attributes
use board coordinates; unsmashed placeholders use package coordinates.
We draw copper text only on stacked layers. Fixed-font text is counted and omitted.
We substitute the repository's Roman Simplex stroke font. Text size and explicit
stroke ratio are retained; absent ratio uses an unverified 8 percent approximation.
The nine anchors use the neutral model's text box, so glyph metrics, spin and
readability orientation have no measured Eagle accuracy bound.
