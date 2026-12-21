# KiCad board writer

We target KiCad 10, file version `20260206`. This first, deliberately small
editable envelope contains board boundaries and cutouts made of lines, circular
arcs, and circles. Trimmed circular carriers remain circular; sweeps above 180
degrees become two exact arcs. We reflect Y into KiCad coordinates. We omit an
entire material region if any of its contours has unsupported geometry or a fill
rule, rather than publishing an open outline. Multiple material islands are
written, although the existing reader selects only the largest as its outline.

We also write nominal thickness and ordered two- and four-layer copper stacks
when every stratum has a known thickness and copper sides follow top, internal,
and bottom order. We preserve dielectric and outer solder mask thicknesses.
Copper table entries use canonical names and signal declarations; other copper
purposes remain reported as losses. We leave dielectric type absent because the
neutral model does not distinguish core from prepreg. Independent application
acceptance of this incomplete fabrication description remains to verify.

We write named nets and fixed-width copper routes made of lines, arcs, and
circles. We split full circles and sweeps above 180 degrees into two exact arcs.
Route layers follow the supported physical stack; outer copper layers also work
without a stack. Unknown or deliberately unconnected net states, variable widths,
and unsupported curves omit the entire route with an encode note. Route metadata,
cap, and join fields receive separate loss notes. Net aliases, classes, ties,
pin membership, and identity remain covered by the aggregate net loss note.

We write through vias on two-copper-layer boards with known top-to-bottom spans,
matching centered circular copper shapes, one centered plated round through drill,
and a named net. We preserve position, diameter, drill diameter, layers, and net.
Unknown spans, unknown nets, blind vias, buried vias, microvias, unequal shapes,
and multilayer via stacks remain outside this envelope and receive encode notes.
Padstack process fields, drill metadata, fill, and identity receive loss notes.

We write footprint occurrences with reference, value, position, rotation, and side.
Centered rectangle, round rectangle (all corners), circle, and oval pads preserve
sizes and named nets. SMD copper follows the occurrence side. Through-hole pads
require equal shapes on every copper layer and one centered round or axis-aligned
slot drill. Missing pad numbers become empty strings with an encode loss note.
Offsets, differing layer shapes, partial drill spans, and independently rotated
slots omit the pad with a note. Mask, paste, process settings, and other metadata
remain covered by aggregate footprint and component loss notes. We reflect local
coordinates for bottom placement and explicit mirrors; pad angles are absolute.
Blind and buried vias remain deferred with encode notes. We write no `.kicad_pro`. Unknown values receive no invented
electrical or mechanical defaults. KiCad may apply its own application defaults
when opening a file whose settings are absent; those are not authored values.
Without a supported stack, the two copper layer table entries are structural declarations only.

## Loss accounting

We use `target.feature_dropped`, stage `encode`, with field paths for each excluded
nonempty board field and each excluded document field. This includes stackup,
layers, nets, netclasses, rules, footprints, components, variants, groups, routes,
vias, zones, copper regions, keepouts, drills, annotations, bodies, appearance,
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
| `via`, `at`, `size`, `drill`, `layers`, and via `net` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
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
semantics are not fully mapped. Unknown stratum thickness leaves the stack
unwritten. Opening the output in KiCad remains to verify.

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
