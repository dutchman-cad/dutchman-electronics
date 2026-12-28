# Copper connectivity

Every successful `dutchman-electronics read` package checks the neutral board's
copper before choosing which layers to draw. The check adds Warning notes:

- `OPEN: net SIG has 2 copper islands` means the named net has disconnected copper.
- `OPEN for want of a fill: 12 net(s) are in separate copper islands` means that the file holds
  no fill for the zones of these nets, so the copper that joins them is missing. They share one
  note. Fill the zones in your design program, save, and read the file again. A zone that was
  filled and stayed empty does not count, and its net keeps a line of its own.
- `SHORT: copper island joins nets GND and SIG` means different named nets touch.

An island counts toward an open only when it holds a pad, via, track, or arc. An
island of region copper alone, such as the dead copper a pour keeps when "remove
dead copper" is off, connects nothing and needs no connection, so it is not an
open. It is counted per net in `isolated` with an Info note:
`net GND has 3 copper area(s) joined to no pad, via, or track`.

Unnamed copper participates in connections but does not appear in findings. A net
with only one item has one island. Nets with no copper in the model are absent.
This checks the copper that readers retained, including saved region fills; it
does not route missing connections, refill zones, or check minimum clearances.
It is an advisory geometric check, rather than a replacement for the source
editor's design rule check.

## Geometry

On each copper layer, overlapping or touching areas form an island. Tracks have
round ends and their stated width. A track or arc of zero width is no copper: it is left out of
the check, and an Info note counts such tracks. So is a filled area whose outline encloses
nothing, its sides all straight and on one line, and an Info note counts such areas. A track or arc
with a negative width, or with a number that is not finite, is left out too, and a Warning note
counts those: nobody can say where their copper is, so an open or a short may be missed.

A drill removes every bit of copper inside it. So a track or track arc that lies wholly in a
hole, clear of its edge, is no island of its net, and no short, when nothing outside the drill
joins it. An Info note counts such tracks. Design programs often leave such a stub: the end of a
track that runs to the middle of a pad. A track that reaches the edge of the hole or past it
still counts, so a real gap beside a hole is reported. This step has a work allowance of its own,
of the same size as the check's; past it, such tracks count as copper.

The check includes track arcs and rotated pads. It also includes separate pad
shapes on bottom or inner layers, polygon pads, region holes, and drilled openings.
Vias connect their stated layer span, or all copper layers for a through via.
Plated through-hole pads connect their layer shapes through the barrel. Unplated
holes do not connect layers. Merely overlapping in XY on different layers does
not connect copper. Separate contours of an unplated polygon pad remain separate
unless their copper touches. The check uses the model's existing representation
of all-layer pads and physical copper layers, without interpreting format names.

On a `Plane` layer, a pad land without an `inner` entry for that layer, and
every via land, is implied rather than stated, and it is not copper: the plane's
own holes say how it meets each hole. A connected hole has plane copper up to its
barrel (directly, or inside a relief's spokes); an isolated one has a clearance.
So against copper of any net, the same net and copper without a net name
included, only the plated barrel decides contact: its drill outline is treated
as a filled area. This avoids a false short when a plane clears the barrel but
its clearance is smaller than the reused outer land, and a false connection when
a plane's own rules leave a pad of its net unconnected. Stated inner shapes and
all `Copper` layers keep the usual land contact behavior.

A pad with an empty shape list or zero dimensions contributes no land on that
layer. A hole covering its entire land leaves no ring. Plated holes still connect
through their barrels, including a via whose hole is as large as its diameter;
unplated holes with no remaining ring contribute no copper. A drill partly
crossing a land boundary
withholds the check because the ring would not be a valid polygon. A drill that
only touches the boundary, or passes it by at most 0.0002 mm, does not cross it:
a slot as large as its oval pad takes the whole land. Empty shape
lists describe known empty copper; an invalid or empty contour does not.

Round shapes are exact. We keep each as a core and a radius around it: a point for a
via, a round pad, or a round drill; a line for a straight track, an oblong pad, or a slot;
an arc for an arc track; and a smaller rectangle for a pad with rounded corners. Two shapes
touch when their cores are no farther apart than the sum of the radii, and touching counts
as contact. Distances up to 0.000000001 mm more than that count too, so that rounding
does not part copper that just touches. A land with a hole touches what its outer shape
touches, except copper that lies in the hole and clear of the hole's edge.

Other areas (region copper, and pads with drawn outlines) are polygons with holes. Their
arcs use chords with at most 0.0001 mm radial error, and contacts within that distance can be
sensitive to the approximation. An outline or a region that is one whole circle without holes
is a disc. Each point of a polygon is stored once. Coordinates must be
finite and within 10 million millimeters of the origin. Contours are expected to
be valid areas supplied by the reader; this check does not repair polygons, except for the holes of an area.

A point of an area is copper when it lies inside the outline and in none of the holes. Holes may
overlap, cover each other, or reach past the outline, as the clearances of close vias on a plane do.
We merge the holes that touch or cross each other, leave out those that another hole covers or that
lie outside, and cut the ones that reach the outline from it. This can cut an area into parts. Each
part is a piece of copper of its own, so two vias on different parts are open unless other copper
joins them. Parts that meet only in a point are apart. We drop parts smaller than 0.000001 mm².
Merging rounds to a grid, so contacts of such an area count up to a 33-millionth of its size, and
never more than 0.0001 mm. An area whose holes keep apart stays as it is, point for point.

In `isolated`, a part that touches nothing doesn't count when another part of its area touches
something. When no part touches anything, the area counts once.

We check one physical copper layer at a time. Conservative source boxes divide each layer
into groups that cannot touch each other. Only a group's geometry is held at once, and we drop
it before moving on. Polygon edges get an R-tree only when a contact test needs them.
Union/find keeps the net joins and plated-hole links between groups and layers.
There is no scan comparing every item with every other item. The limits are:

- 200,000 source items, and 200,000 pieces of copper once each item is on its layers.
- 256 layers.
- 1,000,000 polygon points held for one group, including intermediate outlines. Round shapes
  have none and a pad with rounded corners has five. Points are released between groups and
  layers, so a board can have several times this many points in total. A single contour still
  has at most 1,000,000 segments, and an area has at most 1,000,000 holes.
- 100,000 chords in one arc of a polygon.
- 20,000,000 total work units across the whole board; this limit never resets between groups
  or layers. Source-box scans, candidate pairs, generated points, contact tests, and hole
  merging all share it. Source boxes and layer masks have one entry per source item.

Each polygon's edges have their own R-tree, so a contact test compares only nearby edges.
Every distance or pair of edges compared costs a unit, and so does every group of edges (at
most six boxes) opened on the way there. When no edges are near, one point of each shape
decides whether it lies inside the other, found by counting the edges a ray from that point
crosses on its way to the nearer side, one unit each. Drill tests are charged to the same
budget, and so is merging holes, before it starts: a few units for each edge, and more for each
place where edges cross. Source boxes are scanned before any curve points are worked out.
Dense overlaps therefore stop at a bounded budget.

If a group exceeds a point, piece, or work limit, we withhold counts and findings for its
nets and keep answers for unaffected nets. Nearby copper whose source boxes belong to the
same group is also left out. We follow plated-hole links and shorts to withhold every net
whose answer may depend on omitted copper, including links through copper without a net.
This is conservative: overlapping boxes can withhold nets whose copper does not touch.
A Dropped note names each affected layer and the limit, and another names the affected nets
(up to ten names, followed by the number of other nets). `complete` is false even when other
nets have answers. A total work limit leaves out the remaining groups and layers too.

Unusable geometry, more than 200,000 source items, or more than 256 layers still withholds
the entire check. A Dropped note gives the specific reason, for example
`Copper connectivity was not checked: a contour has fewer than three points`.
These are connectivity refusals, without a file-reading error prefix.
Readers assigning net names from unnamed copper require a complete answer and return an
error if any group is left out; they use the same layer processing with higher limits.

The CC0 Altium `dense-board` (112 pads, 162 track segments, 40 vias, and two GND
pours) and `all-features`, which adds pads, vias, and two planes, are tested to
stay within the budget.

## Shorts that the source has

`convert` compares the copper of the source file and names what is already shorted there, with
the layer and a place in millimeters, Y up (for a KiCad board Y down, as KiCad shows it). There is
one note for each pair of nets, for at most 20 pairs; the rest are counted. The notes go into the
report and the `--notes` file, not into the converted board. In the `--notes` file, each note about
a pair of nets also has the paths of the tracks, vias, pads, zones, and copper drawings that touch,
at every place and not only the one in its text: up to 100 pieces of copper, and the number of
those past that.

- Compared: tracks, vias, pads, plated holes, copper drawings, and the fills that the file stores
  (Altium pours, KiCad zones). Copper closer than 0.0001 mm touches.
- Overlapping holes of an area count as described under Geometry.
- Left out: fills that we work out ourselves (Eagle polygons, Altium internal planes), and text on
  copper.
- On an inner layer, the ring of a via or drilled pad counts only where a track of its net joins
  it, or where the file states a shape for that layer: a design program may leave out a ring that
  nothing joins. The hole itself always counts. So a short of such a ring can be missed.
- Where pads of one part, or pads and a copper drawing of one part, join two nets, the note says so in
  milder words, since net ties, solder jumpers, and antennas do this by design. We can't tell from the
  file whether it is meant.
- Work is bounded. When the bound is reached, a note says that the check is not complete.

## JSON

The package manifest includes this field, even if copper overlays are hidden:

```json
{
  "connectivity": {
    "complete": true,
    "nets": [{"net": "GND", "islands": 1}, {"net": "SIG", "islands": 2}],
    "isolated": [{"net": "GND", "areas": 3}],
    "shorts": [["GND", "SIG"]]
  }
}
```

Net entries and names within each short are sorted. Each short entry describes
one island; multiple islands may short the same pair of nets. When `complete` is
false, the lists contain only unaffected nets, and the notes explain what was left out. This status covers this
check only; reader notes may separately describe omitted source data.

Regression tests use synthetic copper, the existing KiCad `zone-thermal` CC0
board (a GND thermal-relief connection and a cleared SIG via), and Fusion's CC0
`f02-track-via` board (one SIG route through a via). Altium's `plane-polygon-connect` checks
that its GND pads do not short the VCC plane, and that the one GND pad its rules leave
unconnected is reported as a second island.
Synthetic tests cover implied and stated plane lands, barrel contact, same-net
relief spokes, empty pad layers, ringless holes, and specific refusal reasons.
The tests also keep an older form of the check, which samples every round shape into points.
Both get the same findings on boards generated from a fixed seed: random copper, and pairs of
shapes at many angles that overlap by 0.001 mm or are 0.001 mm apart. The older form takes holes
as they are, so areas with overlapping holes are compared with plain sample points instead.

We also audit all CC0 Fusion boards and the configured public Eagle fixture set for shorts and incomplete checks, printing isolated-area counts for review.

Generated regression tests exercise a board beyond the former point limit with a deliberate
short and open, a single oversized pour, and small point and work budgets. The previous
whole-board scan remains available behind the `connectivity-reference` test feature for
fixture comparisons wherever it finishes. The sampled-round-shape and overlapping-hole
comparisons remain in place. Runtime and peak memory for the new large-board test have not
been measured.
