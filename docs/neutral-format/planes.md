# Internal planes

An Altium internal plane is copper on an inner layer. The reader builds it from the saved
split-plane outline, the plane rules, and the holes that pass through it
([plane reader](../../crates/altium-pcbdoc/src/planes.rs)). This page says what happens to
that copper on its way through the neutral document into KiCad and Circuit JSON.

Three of our CC0 boards have planes. Areas are in mm². The area read comes from the recorded
outline, holes, and plane rules in the boards'
[README.txt](../../crates/altium-pcbdoc/tests/boards/README.txt), and for `all-features` from
the holes in [Altium's own Gerber files](../../crates/altium-pcbdoc/tests/gerber/README.txt) of
its planes. It does not come from our reader; the tests compare the two.

| Board | Plane | Net | Area read | Before | Circuit JSON | KiCad |
|---|---|---|---|---|---|---|
| `four-layer-planes` | Layer 1 | GND | 1415.630 | 0 | 1415.630 | 1415.630 |
| `four-layer-planes` | Layer 2, left of the split | VCC | 700.747 | 0 | 700.747 | 700.747 |
| `four-layer-planes` | Layer 2, right of the split | none | 699.974 | 0 | 699.974 | 699.974 |
| `plane-polygon-connect` | Layer 1 | GND | 1412.697 | 0 | 1412.697 | 1412.697 |
| `plane-polygon-connect` | Layer 2, left of the split | VCC | 696.129 | 0 | 696.129 | 696.129 |
| `plane-polygon-connect` | Layer 2, right of the split | none | 699.974 | 0 | 699.974 | 699.974 |
| `all-features` | Layer 1 | GND | 1281.539 | 0 | 1281.539 | 1281.539 |
| `all-features` | Layer 2 | +3V3 | 1270.827 | 0 | 1270.827 | 1270.827 |

The tests allow each edge to move by 0.001 mm, so an area may differ by the length of its
edges times 0.001 mm.

## In the neutral document

Each plane, or each part of a split plane, is one copper region on its inner layer, with its
net, its outline, and its clearances and thermal reliefs as holes. A part without a net is
[on no net](adapters.md#copper-on-no-net) when the file says so of all its copper, as
`four-layer-planes` does. It is not a zone: the source gives us final copper, and we do not make
up pour settings.

The reader cuts no hole for a blind or buried via in a plane that its span does not reach. It
cuts one hole for each other via and pad, so holes that lie close together overlap, as
around the vias at (10.9, 17) and (10.6, 18) on `all-features`. We join such holes into one
([copper.rs](../../crates/board-neutral/src/copper.rs)). The lines and arcs stay exact; we only
cut them where they meet. A hole across the outline becomes a notch, and copper that the holes
cut off becomes a region of its own in the same object. The same holds for every filled copper
region. If contours cannot be joined, the region stays as it was read. A contour that crosses
itself is [taken apart first](adapters.md#contours-that-cross-themselves).

## Splits inside splits

Altium saves a split that lies inside another one as a region of its own, and the outer region
keeps its full outline. The reader cuts the inner region out of the outer one, with the split
lines around it as wide as they are drawn. If no split line lies around it, the outer region keeps
the plane clearance from it, and a warning says so. That can leave copper out, but it cannot make a
short.

No board of ours has such a split yet. We measured it on an openly licensed board, where KiCad's
check found the plane shorted to the nets inside it before this change, and no short after it. The
[plane tests](../../crates/altium-pcbdoc/src/planes.rs) build one with known numbers.

A small piece of plane that the clearances around it cut off stays in the board as an area of its
own. KiCad reports it as an open connection, as it is in the source.

## Vias and plated pads on a plane

A via or plated pad has no ring of its own on an internal plane. Altium's own Gerber files of
our planes show this for each kind of joint. Those files are negative, so what they draw is where
copper is missing.

| Hole | Where our boards have one | What the plane file draws | Ring |
|---|---|---|---|
| Via, not joined | `all-features` and `plane-polygon-connect` | One solid disc, wider than the hole | None |
| Via, thermal relief | `all-features` and `plane-polygon-connect` | A ring-shaped gap with four spokes; the copper inside it is the plane's own, up to the hole | None |
| Plated pad, not joined | `N` of `plane-polygon-connect`; `OCT`, `RND`, and `SQH` of `all-features` | One solid shape, wider than the hole | None |
| Plated pad, thermal relief | `R` of `plane-polygon-connect`; the header of `all-features` | As for the via | None |
| Plated pad, joined directly | `D` of `plane-polygon-connect`; `DIR` of `all-features` | Nothing: the plane runs up to the hole | None |

A plane keeps its clearance from the hole, not from the pad: a round hole has a round gap, a slot a
longer one, and `SQH`, which has a square hole, a square one.

A pad may have a middle size of its own. That is its copper on the mid layers that are not planes,
where the saved pours keep clear of it.

So the neutral padstack says `no_copper` on each plane that the hole passes. Position, span,
hole, net, and the rings on signal layers stay. A pad for which the source draws copper on the
plane keeps it. The plane's region already has the clearance or relief cut out, and it touches the
hole where the plane joins it.

Where a plane joins a hole, its copper runs under the whole ring that a land of the via's or pad's
size would have. KiCad's copy then shows no difference between such a ring and the plane, and
[the check](kicad-acceptance.md#tracks-and-vias) counts none.

Three cases are on no board of ours: a via that a plane joins directly, a partial-span via that
ends on a plane, and an unplated hole with copper through a plane. All three follow the rule
above. For the unplated pad this rests on the plated ones alone: our reader has no pad size for
a plane layer and gave the plane the size of the top, which shorted an unplated pad with a ring to a
plane without its net.

A connect rule for vias only (`IsVia`) with a better priority than the board-wide rule says how
vias join their plane. With `Direct`, a plane runs up to each via of its net. We measured this on
one openly licensed board against its maker's plane Gerber, which leaves the copper whole at every
via of the plane's net ([provenance log](../provenance-log.md)). A rule with any other narrower scope, such as one for a net, is still not read, and a note
names it.

## In Circuit JSON

Each plane is a saved `brep` pour on `inner1` to `inner8`, named by the order of the strata,
with its net. Arcs stay exact as bulged edges. See [the writer](tscircuit-writer.md).

A via or plated pad lists the plane in its `layers` when the plane's copper covers its hole and
has its net. A plane that keeps away from the hole is not listed. The format has one ring size for
all listed layers and cannot say that a ring is absent, so a `target.intent_flattened` note at
`padstack/layers` says where we list a layer without one.

## In KiCad

Each region is a filled polygon with its net on its inner layer, on a four-layer stack. Holes
join the edge through zero-width bridges, and arcs stay exact, so the covered area is the same.
A `target.intent_flattened` note reports the bridges. A plane is not a zone, because the source
gives us final copper. KiCad 10.0.9 counts a filled shape as connected copper, so the plane joins
its pads and vias [without being a zone](kicad-writer.md#copper-that-kicad-joins). See
[the writer](kicad-writer.md).

Vias and plated pads are written so that KiCad draws no ring on a plane. A plane that reaches a
hole joins it without one. We ran KiCad
10.0.9 on our three boards with and without this. With rings, its design rule check found vias
and pads too close to a plane or shorted to it: 4 on `four-layer-planes`, 2 on
`plane-polygon-connect`, and 29 on `all-features`. Without rings it found none of these. Holes
that a plane joins stay connected. Pad `N` of `plane-polygon-connect` is now open, as in the
source; its ring had joined it to the plane. See
[rings on some layers](kicad-writer.md#rings-on-some-layers-only).
