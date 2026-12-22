# KiCad board writer

We target KiCad 10, file version `20260206`. This first, deliberately small
editable envelope contains board boundaries and cutouts made of lines, circular
arcs, and circles. Trimmed circular carriers remain circular; sweeps above 180
degrees become two exact arcs. We reflect Y into KiCad coordinates. We omit an
entire material region if any of its contours has unsupported geometry or a fill
rule, rather than publishing an open outline. Multiple material islands are
written, although the existing reader selects only the largest as its outline.

We also write nominal thickness and the layer table of two- and four-layer copper
stacks whose copper sides follow top, internal, and bottom order. The physical
stackup is added only when every stratum has a known thickness. We preserve dielectric and outer solder mask thicknesses.
Copper table entries use canonical names and signal declarations; other copper
purposes remain reported as losses. We leave dielectric type absent because the
neutral model does not distinguish core from prepreg. Independent application
acceptance of this incomplete fabrication description remains to verify.

We write fixed-width copper routes made of lines, arcs, and circles, with their
nets. A net is named only on the objects that carry it: KiCad 10.0.9 refuses a file
with a list of nets. We split full circles and sweeps above 180 degrees into two exact arcs.
Route layers follow the order of the copper strata, with or without their
thicknesses; outer copper layers also work without a stack. Unknown or deliberately unconnected net states, variable widths,
and unsupported curves omit the entire route with an encode note. Route metadata,
cap, and join fields receive separate loss notes. Net aliases, classes, ties,
pin membership, and identity remain covered by the aggregate net loss note.

We write circular through vias and partial-span vias on two- and four-layer stacks.
Their order is enough; no thickness is needed.
Blind and buried vias use `blind`; top-to-first-internal microvias use `micro`.
We preserve position, diameter, round plated drill, layer span, and named net.
Copper shapes must match on every spanned layer, and the drill span must agree.
Absent written layers, unknown spans, unknown nets, unequal shapes, depth drills, and
other microvia spans receive encode loss notes. Process fields and identity
remain covered by loss notes.

We write footprint occurrences with reference, value, position, rotation, and side,
under the footprint's name, or its neutral ID when it has no name.
Missing pad numbers become empty strings with an encode loss note. Pad shapes, holes,
mask, and paste have [their own section](#pads-mask-and-holes). Process settings and other
metadata remain covered by aggregate footprint and component loss notes. We reflect local
coordinates for bottom placement and explicit mirrors; pad angles are absolute.
We write no `.kicad_pro`. Unknown values receive no invented
electrical or mechanical defaults. KiCad may apply its own application defaults
when opening a file whose settings are absent; those are not authored values.
Without a supported stack, the two copper layer table entries are structural declarations only.

## Loss accounting

We use `target.feature_dropped`, stage `encode`, with field paths for each excluded
nonempty board field and each excluded document field. Each graphic, text, copper
region, zone, keepout, dimension, table, barcode, body, and frame left
out also gets a note at its own path. The field notes include stackup,
layer metadata, net metadata, netclasses, rules, footprint metadata, component metadata, variants, groups,
annotations, bodies, appearance,
frame, project metadata, resources, extensions, and source fidelity. Unsupported
boundary regions receive a separate path. Identity and project metadata are not
mapped, so even an outline-only document has a project loss. Strict mode refuses
these losses and inherited losses before returning bytes. No sidecar is implied.
We validate first and check the output budget before returning the artifact.

## Token evidence

We use only the existing reader notes and original CC0 saves. The documented
pages already cited in `crates/kicad-pcb/README.md` are:

| Written tokens | Documented page |
|---|---|
| Parentheses, quoted strings, and decimal numbers | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `kicad_pcb`, `version`, `generator`, and `layers` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `footprint`, `property`, `Reference`, `Value`, `pad`, `smd`, `thru_hole`, `np_thru_hole`, `rect`, `roundrect`, `roundrect_rratio`, `circle`, `oval`, `at`, `size`, `layers`, and `drill` | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `custom`, `trapezoid`, `rect_delta`, `chamfer`, `chamfer_ratio`, `options`, `anchor`, `primitives`, `padstack`, and drill `offset` | The CC0 boards named under [Pads, mask, and holes](#pads-mask-and-holes) |
| `solder_mask_margin`, `solder_paste_margin`, `fp_poly`, and `fp_circle` | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `via`, `blind`, `micro`, `at`, `size`, `drill`, `layers`, and via `net` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `net`, `segment`, `arc`, `start`, `mid`, `end`, `width`, and `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `general`, `thickness`, `setup`, `stackup`, and stack `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `gr_line`, `gr_arc`, `gr_circle`, `start`, `mid`, `end`, `center`, `stroke`, `width`, `type`, and `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |

We follow the forms in `k10-outline-shapes.kicad_pcb` and its README, plus the
reader's published-document-based token handling. Edge stroke width 0.1 is a
rendering choice, not a substrate dimension. Footprint forms follow the CC0 `k10-one-resistor`, `k10-one-bottom-resistor`,
`k10-pad-shapes`, and `k10-oval-drills` boards and their recorded dimensions.
Tests use the CC0 neutral examples, parse the output as S-expressions, compare
known line coordinates and arc radii, and require identical bytes across runs.
Stack tests also use the exact dimensions in `k10-four-layer-stackup.README.txt`
and `four-layer-stackup.README.txt`, comparing copper thickness and depth from the
laminate datum within 0.001 mm. The two-layer neutral example supplies its own
known dimensions. We keep aggregate layer and stackup loss notes because source
identities, materials, electrical properties, Z metadata, pairing, and fabrication
semantics are not fully mapped. Unknown stratum thickness leaves the physical
stackup unwritten; the layer table stays. [KiCad itself opens every converted Altium
board](kicad-acceptance.md) in CI.

We follow named-net route forms in `k10-one-track-arc-via.kicad_pcb`.
Round-trip tests use its recorded line coordinates, layer names, arc center,
radius, widths, and net names within 0.001 mm. The existing neutral examples
also exercise deterministic source-less output. Major arcs have a separate exact
splitting test. We have not verified application opening and saving for these
electrical objects; independent application acceptance remains pending.

Through-via evidence is `k10-one-track-arc-via.kicad_pcb` and its README:
page position (140, 120), diameter 0.8 mm, drill 0.4 mm, F.Cu to B.Cu,
and GND. We test neutral output by reading it back and comparing those numbers
within 0.001 mm, plus layer names and net names. Negative tests require omission
and encode notes for missing span, net, drill, or copper shape. Footprint readback tests compare both sides, rotated local placement, pad sizes,
round drills, slot drills, and named nets within 0.001 mm.

Partial-span evidence comes from the CC0 `k10-via-tenting-spans` and
`k10-via-fill` boards: both blind and buried spans use `blind`.
The CC0 `k10-all-features` board supplies `micro` at (130, 150),
diameter 0.5 mm, drill 0.2 mm, F.Cu to In1.Cu, on SIG.
The neutral `four-layer-vias.json` example records these dimensions and the
blind and buried dimensions from `via-tenting-spans.README.txt`.
Readback tests compare positions, diameters, drills, layer names, and nets
within 0.001 mm. Other microvia spans remain outside the tested envelope.

## Copper regions, zones, and keepouts

We write each area only in a form that our CC0 KiCad 10 boards show. All corners
keep their exact coordinates, with Y reflected.

| Neutral object | Written form | Board that shows it |
|---|---|---|
| Copper region | `gr_poly` or `gr_circle` with `fill yes` and stroke width 0 | `k10-copper-shapes`; the `arc` inside `pts` is in pad 8 of `k10-all-features` |
| Zone net, layer, clearance, and minimum width | `net`, `layer`, `connect_pads` with `clearance`, and `min_thickness` | `k10-one-zone`; no `net` token means no net, as in `k10-footprint-zone` |
| Thermal relief | `thermal_gap` and `thermal_bridge_width` in `fill` | `k10-zone-thermal` |
| Hatched fill | `mode hatch`, `hatch_thickness`, `hatch_gap`, and `hatch_orientation` in `fill` | `k10-feature-sweep` |
| Saved fill | `filled_polygon` | `k10-one-zone` and `k10-zone-cutout` |
| Keepout | A `zone` with `keepout`: `tracks`, `vias`, `pads`, `copperpour`, and `footprints` | `k10-footprint-zone` and `k10-feature-sweep` |

A copper region stays a graphic and never becomes a zone. It may hold lines and
circular arcs; an arc of more than 180 degrees becomes two exact arcs. Its net is a
`net` token after the layer: KiCad 10.0.9 saves a filled polygon and circle that way when
its scripting gives them a net, and saves no token without one. Holes are written as
below when every contour is straight. A region with a curved contour and a hole, a fill
rule, or another curve is omitted with a note.

KiCad saves a fill with holes as one ring, with a zero-width bridge to each hole
(`k10-zone-cutout`). We write holes that way in copper regions, saved fills, zone
boundaries, and keepouts. The covered area is exact. None of our boards shows a hole in a zone
*boundary*, so there the separate hole contour is reported as `target.intent_flattened`,
and refilling such a zone in KiCad remains to verify.

A zone on several layers becomes one zone for each layer, as `k10-via-fill` has them,
with a `target.intent_flattened` note. A keepout is divided in the same way. The hatch
gap is the neutral pitch less the line width: our hatched board has 0.5 mm lines and
1 mm gaps, and its saved fill repeats every 1.5 mm.

These stay outside the envelope, each with a note:

- Zone priority, tie behavior, and island removal. Our boards show no priority and
  only one island mode, whose meaning they do not tell.
- Pad connections other than thermal relief, the spoke count, and the spoke angle.
  KiCad may then apply relief to the zone.
- Zones and keepouts with curved contours, a fill rule, or holes that touch or cross.
  A zone with several boundary regions is also omitted.
- Outline fills, and hatches at angles other than 0 or 45 degrees. A square grid looks
  the same from both sides only at those angles, and our board shows only 45.
- Saved fills that are stale or of unknown validity. The zone is written unfilled.
- Keepouts that allow instead of prohibit, rule overrides, and layers other than copper.

An unknown value is left out with a note. `hatch edge 0.5` is how KiCad draws the
boundary on the screen; it is our display choice, as all our boards have it, and not a
design value. The tests read `copper-areas.json` back and compare the net, layer, and
area of each fill and copper region within 0.001 mm (0.001 mm2 for areas). The reader
only counts keepouts, so we check the corners and layer of the rule area in the parsed
file. Opening the output in KiCad remains to verify.

## Pads, mask, and holes

A KiCad pad has its hole at the pad position. The drill offset moves the copper off the hole, and
every layer turns with the pad. We choose that frame for each pad, so the geometry stays exact.

| Neutral pad | Written form | Board that shows it |
|---|---|---|
| Offset copper, or a hole off the pad center | `offset` in `drill`; the pad sits at its hole | `k10-oval-drills` |
| A slot turned from its copper | The pad takes the angle of the slot; copper that is not round is drawn as a custom shape | `k10-oval-drills` and `k10-pad-shapes-turned` |
| Chamfered corners | `roundrect` with `chamfer_ratio` and `chamfer`, and a rounding of 0 | `k10-pad-shapes` and `k10-pad-shapes-turned` |
| Trapezoid | `trapezoid` with `rect_delta` | `k10-pad-shapes` and `k10-pad-shapes-turned` |
| Polygon, custom outline, or a rectangle with only some corners rounded | `custom` with filled `gr_poly` primitives, lines, and arcs | `k10-pad-shapes`; the arc is in pad 8 of `k10-all-features` |
| A back or inner shape of its own | `padstack` in the mode `front_inner_back` | `k10-padstack` |
| Unplated hole without copper | `np_thru_hole` with the size of the hole | `k10-oval-drills` and `k10-all-features` |
| Standalone unplated hole | The same pad in a footprint of its own | `k10-footprint-zone` shows a footprint with an unplated hole |

A custom pad needs an anchor, which is copper too. Ours is a round one inside the shape, so it
adds nothing: at the hole or pad center when the copper is wide enough there, else at a wider
place. A pad without a hole then sits at that place, or at its offset copper. Whenever the
KiCad pad position is not the neutral pad center, a `target.intent_flattened` note at
`position` says so. The copper and the hole do not move.

A standalone hole is never a cut-out of the board. KiCad drills only pads and vias, so the hole
gets a footprint. Its name `neutral:board_drill` is ours, its reference stays empty, and a
`target.intent_flattened` note calls both synthetic.

### Mask and paste

| Neutral value | Written form |
|---|---|
| Tented side, or no opening | The pad does not name that mask layer |
| Not tented, or a margin | The pad names `F.Mask`, `B.Mask`, or `*.Mask`, with `solder_mask_margin` when the margin is known |
| Drawn mask opening | A filled `fp_poly` or `fp_circle` on the mask layer in the footprint, with a `target.intent_flattened` note |
| Paste equal to the copper, or a paste margin | The pad names `F.Paste` or `B.Paste`, with `solder_paste_margin` when the margin is known |
| Unknown | No layer is named, and a note at `mask/top`, `mask/bottom`, or `paste` says so. KiCad then shows the pad covered, or without paste |

`k10-mask-shapes` shows the filled polygon in a flipped footprint, and every pad of our boards
shows the layer names. No KiCad 10 board of ours sets a margin: the two margin tokens and
`fp_circle` come from the documented page
https://dev-docs.kicad.org/en/file-formats/sexpr-intro/, as our reader uses them. The mask layers
and paste layers of the board stand in the layer table with the numbers our boards have.

These stay outside the envelope, each with a note:

- Custom shapes with holes, differences, a fill rule, or curves other than lines and arcs.
- Padstacks whose layers have different offsets, chamfered corners on the back or inside,
  different inner shapes, or a custom shape on some layers only.
- Pads with a hole and without a known shape on every copper layer, several holes, partial
  spans, back-drills, square holes, custom holes, and holes whose plating is unknown.
- Plated holes without copper. None of our boards has one, so a plated standalone hole is
  left out.
- Pads without a hole whose copper is on the far side or on several layers.
- Different mask margins on the two sides of one pad: KiCad has one value, so we write none.
- Margin ratios, paste shapes other than the copper, and paste on pads with a hole.

The tests read each shape back on the top and the bottom, turned by 0, 90, and 30 degrees, and
compare edge points, area, hole, and mask opening within 0.001 mm (0.001 mm2 for areas). Others
write the pads of `k10-padstack`, `k10-oval-drills`, and part of `k10-pad-shapes-turned` from
their README numbers and compare them with the files KiCad saved. The mask drawings on the
board itself, outside a footprint, are graphics and are not written here.
