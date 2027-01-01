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
| `LAYER` | `TOP`, `BOTTOM`, or `MID1` and so on for an inner signal layer | `small-board`: one GND pour on each face, with 2, 2 to 48, 28 mm. `pour-cutouts`: `MID1` and `MID2` |
| `NET` | The index in `/Nets6/Data`; absent for no net | `pour-modes`: 0 is GND. `one-pour`: no net |
| `HATCHSTYLE` | `Solid`, `45Degree`, `90Degree`, or `None` | `pour-modes`: its four pours in these modes, saved as 1 region, 34, 24, and 4 tracks |

A pour is listed only when all that names it in bytes 5..7 is saved copper regions on one layer
and on its net, each with a corner inside the outline or within 0.001 mm of it. An inner layer is
not on a face, whatever `LAYER` calls it.

### Arcs in a pour's outline

A corner with `KIND` 1 starts an arc, stored as in the board's own vertex list, which
`outline-with-arcs` and `outline-with-notch` show: `CX`, `CY`, and `R` in mil, and `SA` and `EA` in
degrees, counter-clockwise. The arc runs from `SA` to `EA`; its corner is at either end and the
next corner at the other, which tells the way the outline passes it. No pour of our boards has an
arc, so for pours this rests on openly licensed boards: each arc ends at its two corners within
0.001 mm, both ways round occur, some cross 0 degrees, and the saved copper follows the arcs, on
them or at a fixed distance from them. With the arcs as straight edges, or run the other way round,
saved copper of those boards lies outside its outline.

The arcs stay arcs in the board and in the neutral document.

The outline is left out, with the note on curved-edged pours, when an arc does not end at its
corners, when both its corners are one point (a whole circle, which no board shows), or when a
corner has another `KIND`.

The thermal relief and the clearance come from the [design rules](altium-design-rules.md). For
the relief we take the `PolygonConnect` rule that is on, is for every object, and comes before
every other one that is on (the lowest `PRIORITY`, as `plane-polygon-connect` shows). A rule for
some objects that comes first may hold for a pour, so then we give nothing. `CONNECTSTYLE` is
`Relief`, `Direct`, or `NoConnect` (`plane-polygon-connect`), with `AIRGAPWIDTH` 10mil,
`RELIEFCONDUCTORWIDTH` 10mil, and `RELIEFENTRIES` 4.

For the clearance, `pour-clearances-a`, `-b`, and `-c` have the same pours and tracks under the
same `Clearance` rules in another order. The gaps that Altium left show that the first rule (the
lowest `PRIORITY`) that is for the pour or for the other object decides, also when a later rule
asks for more. A first scope of `InPolygon` is for every pour, against every object. Of two rules
for every object the first one counts.

So the clearance of a pour is that of the first rule that is on and is for every object, for
polygons, for the net of the pour, or for a net class with that net. The rules before it are each
for another net or class, and stay rules of their own. The clearance is left out, with a note that
names the rule, when a rule before that one has another scope or values that we do not read, or
when the rule asks for less than the one for every object, which a program that fills the pour
again would keep instead. When all rules are for every object with one distance, their order does
not matter.

### What becomes of each pour setting

| Setting | Where the file holds it | Read | Neutral zone | KiCad zone |
|---|---|---|---|---|
| Outline, layer, net | The polygon record | Yes, for solid pours with edges that are lines or arcs | `boundary`, `layers`, `net` | Written |
| Clearance | `Clearance` rule, `GAP` | Yes: the first rule for the pour, as above | `clearance` | `connect_pads` `clearance` |
| Pad connection | `PolygonConnect` rule, `CONNECTSTYLE` | Yes: `Relief`, `Direct`, and `NoConnect` | `thermal.mode` | `connect_pads`, plain, `yes`, or `no` |
| Relief gap and spoke width | `AIRGAPWIDTH` and `RELIEFCONDUCTORWIDTH` of that rule | Yes | `thermal.gap`, `thermal.spoke_width` | `thermal_gap`, `thermal_bridge_width` |
| Spoke count | The same rule, `RELIEFENTRIES` | Yes | `thermal.spoke_count` | No token; a note says it is left out |
| Spoke angle | The same rule, `POLYGONRELIEFANGLE` | Yes, exactly `90 Angle` as 90 degrees; other or missing values stay unknown | `thermal.spoke_angle` on the zone | `thermal_bridge_angle` on eligible round pads; a note names a zone whose round pads could not all keep it |
| Minimum width | The polygon record, `NECKWIDTHTHRESHOLD` with `REMOVENECKS=TRUE` | Yes; with `FALSE` there is none | `min_width` | `min_thickness` |
| Island removal and the smallest island | The polygon record, `REMOVEDEAD`, `REMOVEISLANDSBYAREA`, and `AREATHRESHOLD` | Yes | `island_removal` | `island_removal_mode`, `island_area_min` |

The KiCad writer writes a pour with saved copper as a zone only when it has the clearance, the
minimum width, and the pad connection ([why](neutral-format/kicad-writer.md#saved-fills-and-a-refill)).
A pour that lacks one of them is written as its saved copper.

We keep the spoke angle on the neutral zone, without assigning it to pads. When writing KiCad,
we assign it to a round pad only when all relief zones of its net that contain its center and
share a copper layer state the same angle. The pad must have round copper on the zone's layer,
and its written turn must be a whole quarter turn within 0.000001 degrees. A pad's own relief
or spoke angle keeps its values. Other shapes keep their usual KiCad angle.
At 90 degrees, round pads keep straight spokes; without that token, KiCad uses diagonal spokes
when it fills them again. The angle turns with the pad, so we leave other pad turns unassigned
until we have measured them.

`pour-settings` shows the five fields. Six of its pours have one shape and differ in one setting each,
with necks and islands on both sides of the limits:

| Setting in Altium | Field | What Altium does |
|---|---|---|
| Remove Necks Less Than | `REMOVENECKS`, and the width in `NECKWIDTHTHRESHOLD` (`5mil`) | Copper narrower than the width goes. What it joined stays as a piece of its own. With `FALSE`, all stays |
| Remove Islands Less Than | `REMOVEISLANDSBYAREA`, and the area in `AREATHRESHOLD`, in squares of 1/10000 mil (`250000000000.000000` is 2500 square mil) | A piece without a pad goes when it is smaller. With `FALSE`, all stay |
| Remove Dead Copper | `REMOVEDEAD` | With `TRUE`, every piece without a pad of the net goes, whatever its area |

With the panel's Obey Rules box on, `NECKWIDTHTHRESHOLD` holds the minimum of the Width rule and
`NECKWIDTHFROMRULE=TRUE` stands beside it. No board of ours shows which Width rule Altium takes where
there are several, or whether the length follows when the rule changes and the pour does not. Nor
does one show what the island limit does with a small piece that has a pad of the net. A connect rule may also give surface pads, through-hole pads, and vias their own
settings, with `SMDPAD.`, `THPAD.`, and `VIA.` before each key. Openly licensed boards have
`PolygonConnect` rules with that form; no board of ours does, and we do not read it.

To find the field that a setting changes, save one board twice with that one setting changed, and
run `python3 tools/altium-diff/pour_diff.py first.PcbDoc second.PcbDoc`. It prints the properties
of the polygon records and of the design rules that differ, the bytes where the properties agree,
and the names of the other streams that differ.

These fields stay unread, and each needs a test board:

| Field or case | Board that would show it |
|---|---|
| Arcs in a pour of our own | One pour with a rounded corner of a stated radius, a concave corner, and a half-circle edge |
| A pour that is a whole circle | One round pour of a stated center and radius |
| The order of overlapping pours (`POURINDEX`) | Two overlapping pours on two nets, filled in a stated order, then in the other |
| Which Width rule a neck width takes | One pour with Obey Rules on, on a board with several Width rules |
| A small piece with a pad of the net | One pour with a pad in a piece smaller than the area limit |
| A spoke angle other than `90 Angle` | One pour with 45 degree spokes, beside the same pour with 90 degree spokes |
| Spoke count | Two copies of one pour that differ only in the number of spokes |
| A connect rule by kind of object | One pour with a rule that gives surface pads, through-hole pads, and vias different connections |
| A shelved pour | `one-pour` with the pour shelved |
| A pour cutout with an arc, or in a footprint | `pour-cutouts` with a round cutout, and a part with a cutout of its own |

### Pour cutouts

A polygon pour cutout is a region of `/Regions6/Data` with `KIND=1` and `SUBPOLYINDEX=-1`. It names
no net and no polygon. `pour-cutouts` has five, and the copper that Altium saved shows what they do:

- A cutout takes copper from the pour on its layer only, and one on Multi-Layer (layer byte 74) from
  the pours on all four copper layers.
- The copper ends exactly at the cutout's edge. A cutout inside the pour is a hole with the same
  corners, and one across the pour's edge is a notch in the outline of the copper.

We give each cutout as a keepout of poured copper, and nothing else, on its layer or on every signal
layer. We leave out planes, since a plane is no pour; no board shows a cutout on one. KiCad gets a
rule area without zone fill. Without it, a refill covers the cutout, as in 0.6.0 and 0.6.1. In a
refill of `pour-cutouts` in KiCad 10.0.8, all five stay free, and the copper of each pour is within
0.06 percent of Altium's.

When a region that names no polygon is not readable, or does not state its `KIND`, it may be a
cutout. The pours on its layer then have no clearance, so KiCad gets them as fixed shapes.

### What a refill in KiCad changes

Where a pour's Pour Over setting is Same Net Polygons Only (`POUROVERSTYLE=2`, as on all our boards
before `pour-settings`), Altium keeps the clearance around tracks of the pour's own net. With All
Same Net Objects (`POUROVERSTYLE=1`) it covers them. Both join vias by thermal reliefs. KiCad has no
such settings: it covers tracks and vias of the zone's net. So each pour that we write as a zone has
a note, and a refill in KiCad 10.0.8 gives more copper, in mm2:

| Board | Side | Saved by Altium | After a refill |
|---|---|---|---|
| `pour-settings`, pour 8 (`2`) | Top | 50.415 | 54.723 |
| `pour-settings`, pour 9 (`1`) | Top | 54.423 | 54.723 |
| `small-board` | Top | 1172.409 | 1175.888 |
| `dense-board` | Top | 994.184 | 1021.044 |
| `dense-board` | Bottom | 1189.963 | 1213.552 |

To see that this is the cause, we filled copies of `dense-board` again with an area without fill
around each GND track, as wide as the clearance, with each GND via as a pad, and with the spokes of
all pads turned as Altium draws them. That gave 996.793 on the top and 1189.800 on the bottom.

No net of these boards loses a connection by a refill. A loose track in a pour, as in pour 8, is joined
by it.

We check the cause-specific own-net refill note against the exact zone. Added copper must stay
inside its outline and beside its own-net tracks and vias on that layer. Track reach is half
its width plus zone clearance; via reach is half its layer diameter plus the thermal gap.
An unknown gap authorizes only the via disc. Pads authorize no added copper.

For lost saved fill, we count the refill and the written pads and vias of the same net and
layer as present copper, without subtracting drills. Altium saves spoke ends under a pad to
its center; KiCad stops them at its edge. We use only pad shapes the acceptance check already
outlines; unknown shapes authorize nothing.

KiCad rounds the corners of a fill with half the minimum width as the radius, and a gap around a
square corner of another net with the clearance as the radius. We allow what these two settings
take away or add at a corner, plus 0.005 mm for different chords. Lost copper must be that close
to the refill or own-net pad/via edges; copper added beyond reach must be that close to the reach
or saved-fill edges. Outside the zone outline we allow only KiCad's whole nanometers. We prove each whole strip piece, subdividing to
0.002 mm when needed; sample points cannot authorize an area. A vanished thin neck away from
remaining copper and turned thermal spokes stay `wrong`. Missing notes, distant additions,
and ambiguous zone matches also stay `wrong`.

The proof and its work bounds are in
[the acceptance check](neutral-format/kicad-acceptance.md#refilling-gaps-beside-own-net-tracks-and-vias).
