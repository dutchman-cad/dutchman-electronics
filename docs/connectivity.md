# Copper connectivity

Every successful `dutchman-electronics read` package checks the neutral board's
copper before choosing which layers to draw. The check adds Warning notes:

- `OPEN: net SIG has 2 copper islands` means the named net has disconnected copper.
- `SHORT: copper island joins nets GND and SIG` means different named nets touch.

Unnamed copper participates in connections but does not appear in findings. A net
with only one item has one island. Nets with no copper in the model are absent.
This checks the copper that readers retained, including saved region fills; it
does not route missing connections, refill zones, or check minimum clearances.
It is an advisory geometric check, rather than a replacement for the source
editor's design rule check.

## Geometry

On each copper layer, overlapping or touching areas form an island. Tracks have
round ends and their stated width. The check includes track arcs and rotated pads. It also includes separate pad
shapes on bottom or inner layers, polygon pads, region holes, and drilled openings.
Vias connect their stated layer span, or all copper layers for a through via.
Plated through-hole pads connect their layer shapes through the barrel. Unplated
holes do not connect layers. Merely overlapping in XY on different layers does
not connect copper. Separate contours of an unplated polygon pad remain separate
unless their copper touches. The check uses the model's existing representation
of all-layer pads and physical copper layers, without interpreting format names.

On a `Plane` layer, a pad land without an `inner` entry for that layer, and
every via land, is implied rather than stated. Against copper of another named
net, only the plated barrel decides contact: its drill outline is treated as a
filled area. This avoids a false short when a plane clears the barrel but its
clearance is smaller than the reused outer land. Same-net relief spokes and
unnamed copper can still touch the implied land. Stated inner shapes and all
`Copper` layers keep the usual land contact behavior.

A pad with an empty shape list or zero dimensions contributes no land on that
layer. A hole covering its entire land leaves no ring. Plated holes still connect
through their barrels, including a via whose hole is as large as its diameter;
unplated holes with no remaining ring contribute no copper. A drill partly
crossing a land boundary
withholds the check because the ring would not be a valid polygon. Empty shape
lists describe known empty copper; an invalid or empty contour does not.

Circular boundaries use chords with at most 0.0001 mm radial error. Contacts
within that distance can be sensitive to the approximation. Coordinates must be
finite and within 10 million millimeters of the origin. Contours are expected to
be valid areas supplied by the reader; this check does not repair polygons.

An R-tree on each layer selects overlapping bounding boxes before polygon contact
tests. Union/find collects islands, including connections through plated holes.
There is no scan comparing every item with every other item. Limits are 200,000
source items and expanded pieces, 256 layers, 1,000,000 sampled vertices, and
20,000,000 work units. Each candidate costs a unit; each contact test also costs
the product of its vertex counts. Drill attachment and containment tests are
charged to the same budget. Original contour counts multiplied by layer
count are conservatively bounded before copying geometry. An arc may use at most
100,000 chords. Dense overlaps therefore stop at a bounded budget.

If geometry is unusable or any limit is exceeded, the entire check is withheld.
A Dropped note gives the specific reason, for example
`Copper connectivity was not checked: more than 20,000,000 contact work units`
or `Copper connectivity was not checked: a contour has fewer than three points`.
These are connectivity refusals, without a file-reading error prefix. No partial
opens, shorts, or counts are returned.

The CC0 Altium `dense-board` has 112 pads, 162 track segments, 40 vias, and two
GND pours; `all-features` retains those and adds pads, vias, and two planes.
Their pad and via dimensions are usable (the original vias are 0.600 mm across
with 0.300 mm holes). Their many pour contacts exceed the contact-work budget,
rather than making them unreadable boards. The budget remains in place.

## JSON

The package manifest includes this field, even if copper overlays are hidden:

```json
{
  "connectivity": {
    "complete": true,
    "nets": [{"net": "GND", "islands": 1}, {"net": "SIG", "islands": 2}],
    "shorts": [["GND", "SIG"]]
  }
}
```

Net entries and names within each short are sorted. Each short entry describes
one island; multiple islands may short the same pair of nets. When `complete` is
false, both lists are empty, and the notes explain why. This status covers this
check only; reader notes may separately describe omitted source data.

Regression tests use synthetic copper, the existing KiCad `zone-thermal` CC0
board (a GND thermal-relief connection and a cleared SIG via), and Fusion's CC0
`f02-track-via` board (one SIG route through a via). Altium's `plane-polygon-connect` checks
that its GND pads do not short the VCC plane and that each net remains one island.
Synthetic tests cover implied and stated plane lands, barrel contact, same-net
relief spokes, empty pad layers, ringless holes, and specific refusal reasons.
