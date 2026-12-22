# KiCad board writer

We target KiCad 10, file version `20260206`. This first, deliberately small
editable envelope contains board boundaries and cutouts made of lines, circular
arcs, and circles. Trimmed circular carriers remain circular; sweeps above 180
degrees become two exact arcs. We reflect Y into KiCad coordinates. We omit an
entire material region if any of its contours has unsupported geometry or a fill
rule, rather than publishing an open outline. Multiple material islands are
written, although the existing reader selects only the largest as its outline.

We also write nominal thickness and the layer table of stacks with any even number
of copper layers from 2 to 32, whose copper sides follow top, internal, and bottom
order. Names and order come from the strata, top to bottom: `F.Cu`, `In1.Cu`, `In2.Cu`,
and so on, then `B.Cu`. Tracks, vias, zones, copper regions, keepouts, and the stackup
all use these names. An odd count, more than 32 layers, another side order, or a layer
that is in the stack twice stays outside the envelope: we then write outer copper only,
and note each inner track, each via, each inner area, and the stackup. The physical
stackup is added only when every stratum has a known thickness. We preserve dielectric
and outer solder mask thicknesses.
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

We write circular through vias and partial-span vias on every stack we write.
Their order is enough; no thickness is needed.
Blind and buried vias use `blind`, and microvias of any span use `micro`. A buried via
also gets a `target.intent_flattened` note at its `via_type`, because KiCad 10.0.9 reads
`blind` as a blind via; its layer span is exact.
We preserve position, diameter, round plated drill, layer span, and named net.
Copper shapes must match on every spanned layer, and the drill span must agree.
Absent written layers, unknown spans, unknown nets, unequal shapes, and depth
drills receive encode loss notes. Process fields and identity
remain covered by loss notes.

We write footprint occurrences with reference, value, position, rotation, and side,
under the footprint's name, or its neutral ID when it has no name.
Centered rectangle, round rectangle (all corners), circle, and oval pads preserve
sizes and named nets. SMD copper follows the occurrence side. Through-hole pads
require equal shapes on every copper layer (a layer with the side `none` stands for
all copper and is not counted) and one centered round or axis-aligned
slot drill. Missing pad numbers become empty strings with an encode loss note.
Offsets, differing layer shapes, partial drill spans, and independently rotated
slots omit the pad with a note. Mask, paste, process settings, and other metadata
remain covered by aggregate footprint and component loss notes. We reflect local
coordinates for bottom placement and explicit mirrors; pad angles are absolute.
We write no `.kicad_pro`. Unknown values receive no invented
electrical or mechanical defaults. KiCad may apply its own application defaults
when opening a file whose settings are absent; those are not authored values.
Without a supported stack, the two copper layer table entries are structural declarations only.

## Loss accounting

We use `target.feature_dropped`, stage `encode`, with field paths for each excluded
nonempty board field and each excluded document field. Each graphic, text, copper
region, zone, keepout, dimension, table, barcode, body, frame, and board drill left
out also gets a note at its own path. The field notes include stackup,
layer metadata, net metadata, netclasses, rules, footprint metadata, component metadata, variants, groups,
drills, annotations, bodies, appearance,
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
within 0.001 mm.

## Layer numbers

Our CC0 boards `k10-four-layer`, `stackup-6layer-0p8-resaved`, and
`stackup-6layer-2p4-resaved` show the numbers of the layer table: `F.Cu` is 0, `B.Cu` is 2,
and `In1.Cu`, `In2.Cu`, and so on are 4, 6, and so on. Even numbers belong to copper and odd
ones to the other layers, so they never meet. Inner copper stands between `F.Cu` and `B.Cu`.

We checked the longer tables with KiCad 10.0.9, run as a program:

- We made boards with 6, 8, and 32 copper layers in its scripting and saved them. The
  tables go on in the same steps, up to `In30.Cu` with number 62.
- We loaded files in this writer's form with 6, 8, and 32 copper layers. Each had a track on
  every copper layer; through, blind, buried, and micro vias; a zone on two inner layers;
  and a full stackup. KiCad kept every layer, via span, and zone layer. The job files it
  exported name 6, 8, and 32 copper layers.
- It saved vias that scripting typed as buried with the word `buried`, and read that word
  back. None of our committed boards has it, and our reader does not know it yet, so we write `blind`.
- It kept microvias from an outer layer to the first or second inner layer, and between the first two
  inner layers.
- It refused tables with 3, 5, 31, and 33 copper layers. It accepted one with 34, but we
  stop at 32, the most we support.

The neutral `six-layer-board.json` example has two inner tracks, a plane, and four vias.
Readback tests compare all its numbers within 0.001 mm. Another test checks the layer
table for every even count from 2 to 32.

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
