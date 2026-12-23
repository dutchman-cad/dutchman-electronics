# Altium copper region and pour nets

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
The saved solid regions show the same reference, including both board faces.

When a region has no direct net, the reader takes `NET` from its referenced
polygon and resolves that index through `/Nets6/Data`. An absent `NET` is no net and stays
`None`. Broken references produce a note and leave the region without a net.
A direct net takes precedence over a polygon reference.

## Tracks of hatched and outline-only pours

Altium saves these pours as tracks. Their bytes hold the same two references. All 62 on
`pour-modes` have `ff ff` at bytes 3..5, and the README gives the polygon of each:

| Pour | Tracks | Bytes 5..7 | Polygon record | Polygon NET | Recorded net |
|---|---|---|---|---|---|
| None (outline only) | 4 | `00 00` | 0 | 0 | GND |
| Hatched, 45 degrees | 34 | `01 00` | 1 | 0 | GND |
| Hatched, 90 degrees | 24 | `02 00` | 2 | 0 | GND |

The reader gives such a track its polygon's net, by the same rules as a region. A broken
reference produces a note and leaves the track without a net. The tracks on a plane layer
(`four-layer-planes`) hold `fe ff` at bytes 5..7. That is no polygon record, and those tracks
mark where copper is left out, so they have no net to look up.

None of our boards has an arc that belongs to a pour. An arc that names a polygon produces a
note, and its net stays unknown. A board with a hatched pour on a named net whose outline has an
arc, with the net and the number of saved arcs in its README, would show the reference.

## Planes

Split-plane polygons already use the documented `NET` property to calculate
clearances (`planes.rs`); that same resolved name now also stays on the region.
`/Board6/Data` also names a net for each whole plane in `PLANEnNETNAME`. It is not the net of the
copper. On `four-layer-planes` it is VCC for Layer 2, but the part right of the split line has no
`NET` and, by the README, no net. In `all-features`, before step 14 of its README, it named GND
and +3V3 while neither region had a `NET`; Altium showed both planes on no net, and its Gerber
files cleared every hole. A plane region without `NET` therefore stays on no net, whatever the
board record or the layer's name says.

A layer's name may hint at a net, for example when it holds a net's name. It is a name the
designer typed, not a connection, so we do not read it either. When no region of a plane has a
`NET` key, the reader names that plane in a warning: its vias and pads are cleared from it, and a
design check of the converted board lists the connections that the plane would have made.

## Fills

Fills use the net index at bytes 3..5 already documented in `copper.rs`.

## Pour definitions

For a solid pour we also read its outline, so that a conversion can keep it as a designed pour.
Each record of `/Polygons6/Data` is text. These are the fields we use, with the board and the
number in its README.txt that shows each.

| Field | What it means | Board and recorded value |
|---|---|---|
| `POLYGONTYPE` | `Polygon` for a pour; `Split Plane` for a part of an internal plane | `one-pour`: one polygon pour. `four-layer-planes`: split planes |
| `KIND0`, `VX0`, `VY0`, and so on | The corners in mil, the first repeated at the end; `KIND` 0 for a straight edge to the next one | `one-pour`: (5, 5), (45, 5), (45, 25), and (5, 25) mm. `pour-modes`: the square x 2 to 12, y 10 to 20 |
| `LAYER` | `TOP` or `BOTTOM` | `small-board`: one GND pour on each face, with 2, 2 to 48, 28 mm |
| `NET` | The index in `/Nets6/Data`; absent for no net | `pour-modes`: 0 is GND. `one-pour`: no net |
| `HATCHSTYLE` | `Solid`, `45Degree`, `90Degree`, or `None` | `pour-modes`: its four pours in these modes, saved as 1 region, 34, 24, and 4 tracks |

A pour is listed only when all that names it in bytes 5..7 is saved copper regions on one layer
and on its net, each with a corner inside the outline or within 0.001 mm of it. An inner layer is
not on a face, whatever `LAYER` calls it.

The thermal relief and the clearance come from the [design rules](altium-design-rules.md), when
the board has exactly one rule of that kind that is on, for every object. `CONNECTSTYLE` is
`Relief`, `Direct`, or `NoConnect` (`plane-polygon-connect`), with `AIRGAPWIDTH` 10mil,
`RELIEFCONDUCTORWIDTH` 10mil, and `RELIEFENTRIES` 4.

These fields stay unread, and each needs a test board:

| Field or case | Board that would show it |
|---|---|
| A curved edge of a pour | One pour with a rounded corner of a stated radius and a half-circle edge |
| The order of overlapping pours (`POURINDEX`) | Two overlapping pours on two nets, filled in a stated order, then in the other |
| Minimum width and island removal | Two copies of one pour that differ in one of these settings only |
| `LAYER` of a pour on an inner signal layer | `four-layer` with one pour on each inner layer |
| A shelved pour | `one-pour` with the pour shelved |
| A cutout inside a pour | `one-pour` with a polygon cutout of stated corners |

