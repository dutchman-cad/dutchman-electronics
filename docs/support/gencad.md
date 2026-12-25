# GenCAD support

We read GenCAD 1.4 (`.cad`), a text format that many layout programs can export. We learned it only
from exports of our own CC0 boards made with KiCad 10.0.9 ([format notes](../gencad/format-notes.md),
[sources](../gencad/sources.md)), so what another program writes differently is not tested. A file is
recognized by its first lines and not by its name, because other formats use `.cad` too.

`read` and `convert` use:

- the outline with its cutouts. KiCad writes a curved edge as short straight lines, and we keep them;
- pads: round, oval, rectangular, and rounded rectangles as such, and every other shape as its
  outline; round holes, and whether they are plated when the copper shows it;
- tracks, track arcs, and vias, with the layers a blind or buried via joins;
- parts: name, footprint, value, place, turn, and side;
- the net of each pad, track, and via. The file gives the nets of pads by the names of parts, so
  when two parts have one name, a note says that their nets may be mixed up.

`layers` lists the copper layers that pads and tracks use, and the outline.

## What the file does not have

KiCad's export has no copper pours, copper drawings, silkscreen, solder mask, paste, thickness, or
stack. We assume a board 1.6 mm thick and say so. An inner layer that no pad or track uses is not in
the file either.

KiCad 10 also writes some things wrong, and no reader can undo that:

- a slot has one size only, so it is read as a round hole, with a note when it is wider than its pad;
- a trapezoid is upside down, and a turned pad with cut corners is turned twice; a note counts the
  pads drawn as polygons;
- a pad with different shapes on its layers has one of them on all.

## What we leave out, with a note

- The texts of parts (`TEXT`), the revision, and any record that no export of ours shows.
- The `SHEET` text of a part, unless KiCad wrote the file: only there we know what it says.
- Pads of a part whose `SHAPE` line does not say whether it is mirrored; the part itself is kept.
- A hole inside a pad's copper that a contour of its own draws: we read each contour as copper.
- Units other than `INCH`, and versions other than 1.4: we refuse such a file.
- The places of the inner copper layers in a file that KiCad did not write, when there are two or
  more: we do not know their order.

We check each export against the KiCad board it comes from, within 0.001 mm (0.006 mm where KiCad
writes a curve as short lines): [outline](../../crates/gencad/tests/outline.rs),
[pads and parts](../../crates/gencad/tests/parts.rs), [tracks and vias](../../crates/gencad/tests/tracks.rs),
and [nets](../../crates/gencad/tests/nets.rs). These checks do not establish a measured worst
difference for arbitrary boards.

## Neutral-model coverage

We use the [coverage labels](coverage.md) for this compact inventory.

| Neutral-model item | Coverage |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | not in the format |
| Stack | not in the format |
| Track | read |
| TrackArc | read |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | noted |
| Pours | noted |
| Holes | read |
| Slots | noted |
| Mask | noted |
| Paste | noted |
| Silkscreen | noted |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | noted |
| Dimensions | noted |
