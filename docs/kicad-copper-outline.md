# Copper and the STEP outline writer

We measured the top-copper residuals on our original CC0 `pad-arcs` and
`k10-text-vars` boards with KiCad **10.0.8**, used only as a tool. The
[silkscreen chord and circle rules](kicad-step-outline.md) explain the copper
text's broad circle, but cannot explain the custom-pad rings. We therefore
leave production copper geometry unchanged. We have not established a complete
alternative copper writer rule, or a change that fixes both rows without
regressing a passing row.

## Input and method

`fixtures/kicad/copper_outline_probe.py` calls
`ConvertBrdLayerToPolygonalContours(F_Cu, ...)` and `Simplify()` and records
all outer and hole vertices in millimeters, Y up. We compare these raw
polygons with the horizontal pad/copper face wires of the existing KiCad
10.0.8 STEP exports. We inspect both faces of each sheet only to confirm
edge direction; the duplicated wires are not two independent measurements.
No KiCad source, SDK, or external board was used.

The board SHA-256 values match this checkout:

| Board | SHA-256 |
|---|---|
| pad-arcs | `3c15a4827e25c999d49a50cbc7061ef7e977d7409442fe9c712619ca1d594272` |
| k10-text-vars | `377ca966f71f68d00fdca67f70df3b91e9e8080c475792208253d814ebd4a103` |

We retain three raw outer rings in
`crates/dutchman-electronics/tests/data/kicad-copper-outlines.json`.
The focused tests apply the existing Rust writer to those measured inputs;
they do not change package output or test expectations for existing boards.

## Copper text agrees

The `u` at the worst point of `k10-text-vars` has 61 raw vertices and 36
after the 0.003 mm chord pass. Four successive kept vertices are:

```
(109.545231, -159.731361)
(109.436801, -159.781607)
(109.183497, -159.781607)
(109.158285, -159.772971)
```

The existing circle rule accepts this run. Its first, earlier-middle, and
last vertices give center **(109.31028158511, -159.3664622548)** and radius
**0.433995762377 mm**, the center, radius, and endpoints of the STEP edge.
This supports sharing the rule for this glyph once our generated copper
text polygons and the other copper rows have been validated. It does not
establish that applying the writer to all copper preserves passing rows.

## Pad rings disagree before the circle pass

Each top pad ring has 41 raw outer vertices; the chord pass keeps 40.
We enumerate every cyclic run of four through 41 kept vertices, regardless
of circle-pass start or seam, and apply the existing circle eligibility and
first/middle/last fit. Each ring admits 1480 candidates:

| Ring | Candidate radius range mm | STEP radius mm |
|---|---:|---:|
| U1, center (118, -108) | 1.34998914–1.35000673 | 1.09314938 |
| U2, center (116.392305, -116) | 1.34998191–1.35001300 | about 1.14018 |

These ranges were evaluated independently from the measured vertices with
translated three-point circle arithmetic. The Rust regression tests check
that all eligible circles stay within 0.0001 mm of radius 1.35, and that
the candidate counts agree. Changing only the circle-pass start cannot
produce the measured smaller circles.

On U1 the raw ring has these vertices (zero-based capture indices):

```
28 (116.654162, -108.105920)
29 (116.654162, -107.896584)
30 (116.654162, -107.894080)
34 (116.973452, -107.123245)
```

Vertex 29 is exactly on the chord from 28 to 30. Our silkscreen chord pass
removes it. KiCad's copper STEP instead retains **29 and 30** as the ends
of a **6.280894677359 radian** circular edge, closed by their **0.002504 mm**
straight seam. That edge's center is **(117.74731066139, -107.895332)** and
its radius is **1.093149378358 mm**. The circle through raw vertices 29,
30, and 34 reproduces that center and radius within 0.00001 mm. This
three-point agreement is an observation, not a demonstrated selection rule.

The retained endpoint alone disproves applying the silkscreen chord pass
to this raw copper ring: the later circle pass cannot restore a discarded
vertex. We have isolated a difference in preparation or fitting; we have
not established which additional preprocessing KiCad uses for pads, or
why it selects this particular circle. Tracks and zones need their own
controlled cases before we can generalize a copper rule.

## Reproduction and pending comparison

Run the capture script in KiCad 10.0.8's Python environment, using only the
two repository CC0 boards, and save stdout as `raw.json`:

```
python3 fixtures/kicad/copper_outline_probe.py \
  crates/kicad-pcb/tests/boards/pad-arcs.kicad_pcb \
  crates/kicad-pcb/tests/boards/k10-text-vars.kicad_pcb > raw.json
```

The retained fixture selects `raw["pad-arcs"][9][0]` as `pad-arcs-u1`,
`raw["pad-arcs"][4][0]` as `pad-arcs-u2`, and
`raw["k10-text-vars"][1][0]` as `k10-text-vars-u`. The capture version and
board hashes above fix this ordering. The Rust tests are
`copper_text_u_uses_the_measured_silkscreen_circle_rule` and
`copper_ring_refits_cannot_come_from_the_silkscreen_writer` in
`overlay/step_outline.rs`.

The Rust assertions run in CI. The STEP edge readings above came from the
KiCad 10.0.8 STEP exports. The full KiCad layer comparison that gave the earlier
336 PASS / 6 FAIL baseline is not measured now: its tool was removed because it
depended on OpenCascade and Shapely, which this project no longer uses.

Any future production candidate must fix both copper residuals without
regressing a passing row, and must keep the Altium package byte-identity test
passing. First isolate the pad writer's seam retention with controlled CC0
variants; applying the existing silkscreen writer wholesale is already ruled
out by the retained endpoint.

## Controlled copper-rule results (KiCad 10.0.8)

We captured the raw copper polygons of all 52 original CC0 boards using `copper_rule_capture.py`. The compact summaries are in
`crates/dutchman-electronics/tests/data/kicad-copper-rule-evidence.json`:
source/filled hashes and raw vertex counts for all 52 cases.

Not measured now: the STEP wire summaries, fitted edges, candidate radius ranges, and the conclusions drawn from them (which chord and circle rules the pads follow) came from a STEP reader that was removed, because it depended on OpenCascade, which this project no longer uses. We withdrew those results. Only the raw counts below came from the KiCad capture.

### What the raw capture shows

* Circle raw counts are 16, 24, 40, 48 for diameters 0.5, 1, 2.7, 4.3 mm;
  oval counts are 20, 28, 44, 52; roundrect counts are 20, 20, 32, 40.
* Custom rings of width 0.2, 0.3, 0.4 mm all have 41 raw outer vertices.
* Zone-solid raw united copper has only a 12-vertex outer ring.
  Clearance-zone raw rings have 40/13/58 vertices.

We have not established a single complete copper rule, so we leave
production unchanged. This is not a claim that no possible rule exists.

### Retained fixtures and reproduction

We keep **20** boards: eight chord controls, six ring/drill controls, four
zone controls, and two offset-drill controls. Their full geometry supports
the counterexamples and tests. We omit the 32 ordinary size/shape boards;
the JSON summaries retain their counts and fitted edges, and the generator
can recreate their original bytes (all 52 source hashes are tested).
Default generation writes only the retained subset; use `--all` in a
separate folder for the complete experiment:

```sh
python3 fixtures/kicad/copper_rule_probe.py --all --out /tmp/copper-rule-input
# In KiCad 10.0.8's Python environment:
python3 fixtures/kicad/copper_rule_capture.py /tmp/copper-rule-input /tmp/copper-rule-output
python3 fixtures/kicad/test_copper_rule_probe.py
```

The five input checks verify the retained boards and generator.
We did not change production or any existing expectation in this step.

## Face and solid validity on pad-arcs

Not measured now: we had checked each top pad solid of the KiCad 10.0.8 export for validity with OpenCascade, and compared repaired face areas with exported solid volumes. We withdrew those results, because OpenCascade is no longer used in this project. What stays is what the board itself specifies: U1 pad 3 and U2 pad 3 are annuli centered at (118, -108) and (116.392305, -116) mm, with concentric radii 1.35 and 1.05 mm and a separate circular anchor of radius 0.25 mm. The exact ring area is `pi * (1.35² - 1.05²)` = 2.261947 mm².

We retain a regression in `overlay/tests.rs`,
`custom_pad_rings_keep_their_annulus_and_separate_anchor`, using the original
CC0 board. We isolate all three ring pads, including the passing bottom one,
and check their separate anchors, annular coverage, empty annular interiors,
and derived area `pi * (1.35² - 1.05² + 0.25²)` = 2.458296 mm². The area
tolerance is 0.0015 mm² for sampled curves; radial checks use 0.001 mm.
No renderer change, reference substitution, or comparison limit change follows.
