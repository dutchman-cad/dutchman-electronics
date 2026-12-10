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

The Rust assertions run in CI; the measurements above came from the raw
polygons and existing STEP edges. We do not claim a new 342-row result.
The baseline at this stage was **336 PASS / 6 FAIL**. Later measurements
are recorded in [the residuals](kicad-layer-residuals.md).

For any future production candidate, run the full KiCad layer comparison.
Require both copper residuals to pass and
all 336 baseline passing rows to retain their status, with unchanged limits.
Also verify the Altium package byte-identity test. First isolate the pad
writer's seam retention with controlled CC0 variants; applying the existing
silkscreen writer wholesale is already ruled out by the retained endpoint.

## Controlled copper-rule results (KiCad 10.0.8)

We measured all 52 original CC0 boards using `copper_rule_capture.py` and
`copper_rule_edges.py`. We retain the compact results in
`crates/dutchman-electronics/tests/data/kicad-copper-rule-evidence.json`:
source/filled hashes, raw vertex counts, and upper-face wire summaries for
all 52 cases, plus full XY raw rings and measured edges for 20 cases.
We exclude PCB faces and duplicated lower sheet faces. Pads end at Z=1.55 mm;
graphics/zones end at Z=1.545 mm. Separate wires may overlap: they are not
a united copper boundary. No STEP files are retained.

### What the probes establish

* All four custom-pad chord controls keep all five vertices. Graphics keep
  four at 0.001 and 0.0029 mm, five at 0.0031 and 0.005 mm. The measured
  0.003 mm graphic chord threshold therefore cannot apply to these pads.
* Circle raw counts are 16, 24, 40, 48 for diameters 0.5, 1, 2.7, 4.3 mm;
  oval counts are 20, 28, 44, 52; roundrect counts are 20, 20, 32, 40.
  STEP gives one full circle, two semicircles plus two lines, and four
  quarter circles plus four lines, respectively. Rectangles keep four lines.
  Centered drilling preserves these outer wires. These four sizes do not
  uniquely establish a general arc-segment count formula.
* Custom rings of width 0.2, 0.3, 0.4 mm all have 41 raw outer vertices.
  Width 0.2 exports two seam lines plus a 1.29999798 mm circle spanning
  6.126105 radians. Widths 0.3 and 0.4 instead export a short line between
  vertices 29/30 and circles of radius 1.093149378358 and 1.14421610 mm,
  spanning 6.28089468 and 6.273264 radians. All centered drill pairs keep
  exactly the same outer edges. The 0.3 mm ring reproduces the original
  `pad-arcs` U1 center/radius after translation, without requiring a drill.
* Bypassing the chord pass still fails. We enumerate every cyclic raw run
  of four through 41 vertices, apply the existing silkscreen circle
  eligibility rules, and fit first/earlier-middle/last. There are 703,
  741, 741 eligible candidates for widths 0.2, 0.3, 0.4. Their radius ranges
  are 1.29998539–1.30002268, 1.34733591–1.35407615, and
  1.38804297–1.40389362 mm. The last two ranges exclude the measured
  smaller STEP circles by over 0.2 mm. Changing the run's seam cannot fix
  this. We have not measured the alternative eligibility/point-selection
  rule that would explain those circles.
* Zone-solid raw united copper has only a 12-vertex outer ring, yet STEP
  retains a separate circular pad sheet. Clearance-zone raw rings have
  40/13/58 vertices; STEP retains a separate pad plus zone outer/hole
  wires (12 lines and a circle of radius 1.555294 mm). A writer acting
  only on the captured united polygon cannot explain all separate sheets.
* The offset-drill probes translate the exported pad geometry by +1.3 mm
  or +1.2 mm in X, while the drill stays at (110,-110). The ordinary circle
  is clipped by the 0.125 mm plated-hole boundary into four circular edges.
  The custom ring keeps the same erroneous outer fit after translation.
  These captures contain pre-drill united polygons, separate pad sheets,
  and additional hole/plating wires; they do not isolate whether a chord
  pass precedes a drill cut. We cannot infer that order from them.

The proposed universal silkscreen writer fails the pad controls; the
proposed pad exception (skip chords, use the existing circle rule) fails
two ring widths. Neither reproduces every probe, let alone both original
failing rows. The original text `u` agreement and U2 mismatch above still
stand. We have not established a single complete rule, so we leave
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
# With cadquery-ocp; our STEP helper must be on the import path:
PYTHONPATH=tools/layer-compare python3 fixtures/kicad/copper_rule_edges.py \
  /tmp/copper-rule-output --out /tmp/copper-rule-output/edges.json
python3 fixtures/kicad/copper_rule_evidence.py /tmp/copper-rule-output/edges.json \
  /tmp/copper-rule-evidence.json
python3 fixtures/kicad/test_copper_rule_probe.py
python3 fixtures/kicad/test_copper_rule_evidence.py
```

The six evidence tests verify all source hashes, threshold controls,
candidate ranges, drill independence, separate zone/pad sheets and size
sweeps. The five input checks verify the retained boards and generator.
We removed the raw measurement folder after reducing and checking it.
We did not run the full comparison for this step. The baseline at this stage was **336 PASS / 6 FAIL**,
with no production or existing expectation change and no new harness claim.
Any future candidate must reproduce all measurements and both original
copper failures, retain all 336 passing rows under unchanged limits, and
preserve Altium package byte identity.

## Face and solid validity on pad-arcs

We checked each top pad solid of the KiCad 10.0.8 export with
OpenCascade's `BRepCheck_Analyzer(solid).IsValid()`, independently of the
polygon comparison. **U1 pad 3 and U2 pad 3 are invalid solids.** These are
exactly the two annuli described in the board README, centered at
(118, -108) and (116.392305, -116) mm. Other top pad solids are valid.
Re-exporting the same board with `--no-optimize-step` leaves both invalid
and gives the same volumes; that option does not resolve this case.

The upper and lower faces of each invalid solid have the same wires:

| Pad | Outer fitted center mm | Outer radius mm | Hole center mm | Hole radius mm |
|---|---|---|---|---|
| U1.3 | (117.74731066139, -107.895332) | 1.093149378358 | (118, -108) | 1.055080 |
| U2.3 | (116.16180574867, -116.012079966) | 1.140180665609 | (116.392305, -116) | 1.055080 |

For U1.3 the center separation is about 0.2735 mm. Adding the hole radius
exceeds the outer radius: the hole crosses the outer boundary. It cannot
be the hole of a valid annular face. U2.3 has the same containment failure.
The board instead specifies concentric radii 1.35 and 1.05 mm, with a
separate circular anchor of radius 0.25 mm. Our rendered ring area is
2.261337 mm², close to the exact `pi * (1.35² - 1.05²)` = 2.261947 mm².

| Pad | Repaired comparison face area mm² | STEP solid volume mm³ | Area × 0.040 mm mm³ |
|---|---:|---:|---:|
| U1.3 ring | 0.719937 | 0.010276998632 | 0.02879748 |
| U2.3 ring | 0.833998 | 0.023476260282 | 0.03335992 |

These face areas come from the comparison's tessellation and invalid-polygon
repair, rather than valid prism faces. Replacing our rings with those repaired
polygons would remove about 2.969 mm², but would still not match the exported
volumes at the measured 0.040 mm pad thickness. We cannot treat this as
missing source geometry or safely correct it by shrinking the reader's pads.

The other main residual is U1.2/U2.2: each valid exported arc stroke has
area about 2.36485 mm² versus our 2.38662 mm², a difference of about
0.04354 mm² combined. The half disks and filled dots contribute only
about 0.0014 mm² combined in the opposite direction. Thus the annuli
account for almost all of the reported 3.01 mm² excess.

We retain a regression in `overlay/tests.rs`,
`custom_pad_rings_keep_their_annulus_and_separate_anchor`, using the original
CC0 board. We isolate all three ring pads, including the passing bottom one,
and check their separate anchors, annular coverage, empty annular interiors,
and derived area `pi * (1.35² - 1.05² + 0.25²)` = 2.458296 mm². The area
tolerance is 0.0015 mm² for sampled curves; radial checks use 0.001 mm.
No renderer change, reference substitution, comparison limit change, or
Altium expectation update follows from these invalid reference solids.

### Auditing the ring controls

We can reproduce the eight ring-related rows independently with
`python3 tools/layer-compare/copper_rings.py <module> --output <directory>`.
This uses fresh exports with the same options and limits as the full comparison.
`audit.json` retains area, boundary distance, and circular-edge counts from the
ordinary comparison, and adds independent OpenCascade copper-sheet validity
counts. Barrels remain excluded. Invalid solids do not become passing rows.

The retained 10.0.8 circle measurements already show a containment failure on
both centered-drill variants of the 0.3 and 0.4 mm controls. The distance between
the fitted outer and inner centers, plus the inner radius, exceeds the outer
radius by **0.235440 mm** and **0.132825 mm**, respectively. We derive these
values directly from the retained centers and radii; the regression in
`fixtures/kicad/test_copper_rule_evidence.py` checks them within 0.000001 mm.
These are geometric containment measurements, not new boundary comparisons.
The offset custom ring retains the same fitted outer circle after translation.
We keep its mismatch visible rather than replace valid source copper with a
repaired invalid reference face. The smaller residual on the 0.2 mm controls
and `ring-fit-20` remains a separate unresolved fitting difference.
