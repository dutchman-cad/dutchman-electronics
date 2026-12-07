# Eagle / Fusion Electronics support

We read UTF-8 Eagle XML boards (versions 6–9), not binary pre-6 boards.
We retain straight and circular Dimension wires as closed outlines, enclosed
cutouts, active copper layer names and order, and design-rule stack thickness.
Missing thickness uses 1.6 mm with an Info note.

We count copper geometry, holes, parts, text, libraries and other unimplemented
content in Dropped notes. Open or degenerate outline chains are also noted.
Separate panel contours are noted; we currently keep the largest contour.
We have not established a single outer panel outline for Edge.

We test the [pinned public boards](../../fixtures/eagle/boards.tsv) without
committing them. See [format observations and limits](../eagle/format-notes.md)
and [the remaining roadmap](../eagle/plan.md). Fusion-specific exports remain
untested.
