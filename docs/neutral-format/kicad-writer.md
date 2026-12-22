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
Centered rectangle, round rectangle (all corners), circle, and oval pads preserve
sizes and named nets. SMD copper follows the occurrence side. Through-hole pads
require equal shapes on every copper layer (a layer with the side `none` stands for
all copper and is not counted) and one centered round or axis-aligned
slot drill. Missing pad numbers become empty strings with an encode loss note.
Offsets, differing layer shapes, partial drill spans, and independently rotated
slots omit the pad with a note. Mask, paste, process settings, and other metadata
remain covered by aggregate footprint and component loss notes. We reflect local
coordinates for bottom placement and explicit mirrors; pad angles are absolute.
The project file has [its own section](#project-file). Unknown values receive no invented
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

## Project file

We write a `.kicad_pro` beside the board on request: `encode_project` returns its bytes
and notes apart from the board's, and `dutchman-board write-kicad` takes
`--project FILE`. KiCad takes a board's project from the file with the same stem.
Budget and strict mode work as they do for the board. The command writes both files or neither.

Our evidence is three CC0 files, each with a README. `fixtures/kicad/add_text_vars.py` wrote
`k10-all-features.kicad_pro` and `k10-text-vars.kicad_pro`, and KiCad 10.0.8 showed the variables
of the second one. KiCad 10.0.9 itself saved `k10-net-rules.kicad_pro`, with a different known
number in every net class value and board minimum. We write these keys and no others:

| Written key | From |
|---|---|
| `meta.filename` | The name of the project file |
| `meta.version` | Always 3, as in all three files |
| `text_variables` | The project's attributes, by name; left out when there are none |
| `net_settings.classes` | One entry for each net class: `name`, and `clearance`, `track_width`, `via_diameter`, `via_drill`, `diff_pair_width`, and `diff_pair_gap`, each only when the class states it |
| `net_settings.netclass_assignments` | The class names of each net, by the net's exact name |
| `board.design_settings.rules` | `min_clearance`, `min_track_width`, `min_via_diameter`, and `min_through_hole_diameter`, each only when a rule for the whole board states it |

KiCad resolves a `${NAME}` inside a value, so we keep it as it is. An attribute whose
name is empty or holds `$`, `{`, `}`, `:`, or a control character gets a note,
because no text could name it.

### Net classes

KiCad knows a class by its name, so the name takes the place of our ID. A class without a name
goes by its ID. A class with an empty name, or with a name another class already has, is left
out with a note, and so is the membership of its nets.

KiCad gives every net the class `Default`. When the board has no class of that name we write
none, and a note gives the values KiCad 10.0.9 then fills in: clearance 0.2, track width 0.2, via
diameter 0.6, via drill 0.3, pair width 0.2, and pair gap 0.25 mm. When the board has a `Default`
class that leaves a value out, KiCad leaves that value unset.

We never write `netclass_patterns`. A pattern is a wildcard: `A?` would also catch the net `AB`.

A net's classes are a set in the neutral document, without an order. We write a net in two
classes with both names, sorted, and with a note, because KiCad chooses which class wins: with
`Fast` and `USB` it took each value `Fast` states, whichever we wrote first. We leave `Default` out
beside another class. KiCad adds it to every net anyway, but when we named it there, its values
won over the other class. Nets with the same name are one net in KiCad and get the classes of
all of them, with a note when these differ.

### Board minimums

A rule is a board minimum only when its scope is the whole board. A rule with another scope, an
expression of another program, a length, or a differential pair keeps its note. So do the
preferred and largest track width, a rule's priority, and rules that state different values for
one minimum.

A via rule states a size, not a smallest size. We write it as the smallest via diameter and the
smallest through-hole drill, with a note at each value. The drill minimum also
covers the holes of pads.

A minimum the board does not state is left out, and KiCad 10.0.9 then uses clearance 0, track
width 0.2, via diameter 0.5, and through-hole drill 0.3 mm. The neutral format has no rule for the
other minimums in the saved file, such as hole clearance and copper to board edge.

KiCad 10.0.9 kept a minimum of 25 mm and replaced 25.1 mm with its own default. It kept a class
value of 2000 mm and turned 3000 mm into a negative one. Larger values than 25 and 2000 mm are
therefore left out with a note.

### What is left out

Each of these gets a `target.feature_dropped` note at its own path:

- Every differential pair. The project file has no place for one: KiCad pairs nets by their names.
- The attributes, source reference, and lock of a net class, and of a rule we write, and a rule's
  name.
- The project's ID and name. The note on the ID also covers the IDs of classes and rules.

These notes replace the board's general notes on the project, net classes, rules, and
differential pairs when both files are written.

### What KiCad reports

We made a pair of files by hand in the exact form we write, with the numbers of
`project-rules.json` and one track of 0.14 mm for each net, and opened it in the published KiCad
10.0.9 container. Lengths are in millimeters.

| Net | Classes in the file | Classes KiCad reports | Clearance |
|---|---|---|---|
| `GND` | `Default` | `Default` | 0.2 |
| `USB_P` and `USB_N` | `USB` | `USB`, then `Default` | 0.15 |
| `/A*`, `D[0]`, and `A?` | `USB` | `USB`, then `Default` | 0.15 |
| `SPARE`, `/AB`, `D0`, and `AB` | None | `Default` | 0.2 |
| `BOTH` | `Fast` (clearance 0.31) and `USB` | `Fast`, `USB`, then `Default` | 0.31 |

KiCad's design rule check reported every track against our minimum width of 0.15 mm.
This was a check by hand. In CI, tests compare our keys and values with the saved file within
0.001 mm, read the variables back with our reader, and require a note for each value left out.
