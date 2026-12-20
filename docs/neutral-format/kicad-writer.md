# KiCad board writer

We target KiCad 10, file version `20260206`. This first, deliberately small
editable envelope contains board boundaries and cutouts made of lines, circular
arcs, and circles. Trimmed circular carriers remain circular; sweeps above 180
degrees become two exact arcs. We reflect Y into KiCad coordinates. We omit an
entire material region if any of its contours has unsupported geometry or a fill
rule, rather than publishing an open outline. Multiple material islands are
written, although the existing reader selects only the largest as its outline.

We write no `.kicad_pro`. We do not yet write copper stackup or thickness, nets,
tracks, vias, footprints, pads, reference, or value. These are deferred envelope
extensions, not claimed limitations of KiCad. Unknown values receive no invented
electrical or mechanical defaults. KiCad may apply its own application defaults
when opening a file whose settings are absent; those are not authored values.
The two copper layer table entries are structural declarations only.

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
| `gr_line`, `gr_arc`, `gr_circle`, `start`, `mid`, `end`, `center`, `stroke`, `width`, `type`, and `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |

We follow the forms in `k10-outline-shapes.kicad_pcb` and its README, plus the
reader's published-document-based token handling. Edge stroke width 0.1 is a
rendering choice, not a substrate dimension. No footprint tokens are written.
Tests use the CC0 neutral examples, parse the output as S-expressions, compare
known line coordinates and arc radii, and require identical bytes across runs.
Opening the output in KiCad remains to verify.
