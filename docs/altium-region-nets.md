# Altium copper region nets

Source: our original CC0 boards in `crates/altium-pcbdoc/tests/boards/` and
that folder's `README.txt`. No external format sources were used.
Offsets below start at the record body, after its type byte and length.
Integers are little-endian.

## Direct nets

`teardrops.PcbDoc` has seven Top Layer regions on SIG, as recorded in its
README. Each has `00 00` at bytes 3..5, matching its tracks' net index and
record 0 (SIG) in `/Nets6/Data`. Each has `ff ff` at bytes 5..7 and
`SUBPOLYINDEX=-1`: these are not polygon pour pieces.

`one-region.PcbDoc` has one standalone region with no net; bytes 3..5 and
5..7 are both `ff ff`. `one-pour.PcbDoc` also has no net and has `ff ff`
at bytes 3..5. Thus a region's direct net index uses the same position and
no-net sentinel as the already documented tracks, pads, vias, and fills.
The reader retains this index and resolves it through `/Nets6/Data`.

## Saved polygon pour pieces

A saved pour region can have no direct net index even though its polygon has
a net. Bytes 5..7 identify the zero-based record in `/Polygons6/Data`:

| Board | Region layer | Bytes 3..5 | Bytes 5..7 | Polygon record | Polygon NET | Recorded net |
|---|---|---|---|---|---|---|
| `one-pour` | Top | `ff ff` | `00 00` | 0 | absent | none |
| `small-board` | Top | `ff ff` | `00 00` | 0 | 2 | GND |
| `small-board` | Bottom | `ff ff` | `01 00` | 1 | 2 | GND |
| `pour-modes` | Top, solid square | `ff ff` | `03 00` | 3 | 0 | GND |

`small-board`'s `/Nets6/Data` records are N2, SIG, and GND in that order.
`pour-modes` has only GND. Its four polygon records are None, 45 degrees,
90 degrees, and Solid in that order. The solid region's index is 3,
although the polygon's `POURINDEX` is 0 and the region's `SUBPOLYINDEX` is
also 0. Those two properties must not be used as the polygon record index.
The README already records bytes 5..7 as this reference for hatched pour tracks.
The saved solid regions show the same reference, including both board faces.

When a region has no direct net, the reader takes `NET` from its referenced
polygon and resolves that index through `/Nets6/Data`. An absent `NET` stays
`None`. Broken references produce a note and leave the region without a net.
A direct net takes precedence over a polygon reference.

Tracks follow the same rule. A hatched or outline-only pour is poured as
tracks with no direct net, and bytes 5..7 of each track name its polygon
record (`pour-modes`: 2 for the 90-degree pour, 1 for 45 degrees, 0 for
None). Those tracks therefore carry GND. A track with `ff ff` at bytes 5..7
belongs to no pour and keeps only its direct net.

Split-plane polygons already use the documented `NET` property to calculate
clearances (`planes.rs`); that same resolved name now also stays on the region.
Fills use the net index at bytes 3..5 already documented in `copper.rs`.
