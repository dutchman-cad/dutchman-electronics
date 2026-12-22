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

The reader cuts one hole for each via and pad, so holes that lie close together overlap, as
around the vias at (10.9, 17) and (10.6, 18) on `all-features`. We join such holes into one
([copper.rs](../../crates/board-neutral/src/copper.rs)). The lines and arcs stay exact; we only
cut them where they meet. A hole across the outline becomes a notch, and copper that the holes
cut off becomes a region of its own in the same object. The same holds for every filled copper
region. If contours cannot be joined, the region stays as it was read. A contour that crosses
itself is [taken apart first](adapters.md#contours-that-cross-themselves).

## In Circuit JSON

Each plane is a saved `brep` pour on `inner1` to `inner8`, named by the order of the strata,
with its net. Arcs stay exact as bulged edges. See [the writer](tscircuit-writer.md).

## In KiCad

Each region is a filled polygon with its net on its inner layer, on a four-layer stack. Holes
join the edge through zero-width bridges, and arcs stay exact, so the covered area is the same.
A `target.intent_flattened` note reports the bridges. A plane is not a zone, because the source
gives us final copper. See [the writer](kicad-writer.md).
