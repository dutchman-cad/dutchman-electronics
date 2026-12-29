# IPC-2581 fixture plan

We export our existing CC0 boards with KiCad 10.0.8 as a program only.
The exports are in `crates/ipc2581/tests/boards/`, one `<board>.xml` with a
`<board>.README.txt` each (source, checksums, command, and settings). All board paths below are relative to
`crates/kicad-pcb/tests/boards/`; each named `.kicad_pcb` exists there.
Each `k10-` README delegates its numbers to the same name without `k10-`.
Those paired READMEs are the authority for every number below.

## First exports

Coordinates below are the README's millimeters relative to page (100,100),
with Y down. The existing neutral reference is x = 100 + X, y = -(100 + Y).
We must measure the export origin, axis directions, and angles before using
that reference; we must not assume the XML uses KiCad's stored frame.
Lengths and positions must reproduce the README within 0.001 mm. Counts,
sides, layer spans, designators, and text must match exactly.

| Fixture | Board path | Numbers to reproduce from its README.txt |
|---|---|---|
| F1: outline only | `k10-empty-outline.kicad_pcb` | Rectangle (0,0)–(50,30), thickness 1.6, two copper layers; no copper or parts. |
| F2: arc and cutouts | `k10-outline-shapes.kicad_pcb` | Four lines and a radius-4 corner arc about (46,4), from (46,0) to (50,4). Three cutouts: radius 1.5 circle at (10,15), rectangle (20,10)–(28,14), triangle (35,20), (42,20), (38.5,26). Outer area 1496.566 mm² as rounded in README; thickness 1.6. |
| F3: tracks/arcs/through via | `k10-one-track-arc-via.kicad_pcb` | Top track (10,10)–(20,10), width 0.5; bottom (10,20)–(30,20), width 0.4; top quarter arc radius 5 about (30,15), (30,10)–(35,15), width 0.3. Via (40,20), diameter 0.8, drill 0.4. |
| F4: via spans | `k10-via-tenting-spans.kicad_pcb` | Four copper layers F.Cu/In1.Cu/In2.Cu/B.Cu; thickness 1.6. Seven vias at y=15, x=5,10,15,20,25,30,35, diameter 0.8/drill 0.4. First five through; x=30 blind F.Cu–In1.Cu; x=35 buried In1.Cu–In2.Cu. Covered sides respectively both, both, neither, top, bottom, then board-default both for the last two. |
| F5: top SMD | `k10-one-resistor.kicad_pcb` | R1, test:R_0603, value 10k at (25,15), top, 0°. Two rectangular pads 0.9 × 0.95 at (24.2,15)/(25.8,15). R1 silk text height 1.27, stroke 0.15. |
| F6: bottom rotated SMD | `k10-one-bottom-resistor.kicad_pcb` | R1 at (25,15), bottom, 90°; 0.9 × 0.95 pads at (25,15.8)/(25,14.2), turned 90°. |
| F7: through-hole pads | `k10-one-thru-hole-pads.kicad_pcb` | J1 at (25,15), top; pad 1 round 1.8/drill 1.0 at (20,15), plated; pad 2 oval 2.0 × 1.4/drill 0.8 at (25,15), plated; unnumbered unplated round 2.0/drill 2.0 at (30,15). Copper on every copper layer. |
| F8: pour | `k10-one-zone.kicad_pcb` | Top GND pour bounded by (5,5)–(45,25), outline area 800 mm², minimum width 0.25, clearance 0.5; SIG via at (25,15), diameter 0.8/drill 0.4; fill clearance radius 0.9. Use the saved filled geometry, not the zone boundary as copper. |
| F9: text/silk | `k10-silkscreen.kicad_pcb` | Top line (5,5)–(15,5), width 0.15; arc radius 3 about (20,8), width 0.2; circle (35,8), radius 2, width 0.15; triangle (5,20),(12,20),(8.5,26); HELLO at (30,22), height 1.5, stroke 0.2, centered, 0°. |
| F10: physical stack | `k10-four-layer-stackup.kicad_pcb` | 50 × 30; F.Cu/In1.Cu/In2.Cu/B.Cu. Top-to-bottom thicknesses: mask 0.01, copper 0.035, FR4 prepreg 0.2, copper 0.0175, FR4 core 1.075, copper 0.0175, FR4 prepreg 0.2, copper 0.035, mask 0.01; total 1.6. Silk/paste add no thickness. |
| F11: placement transforms | `k10-model-placements.kicad_pcb` | U1 bottom (12,15) 90°, U2 bottom (25,15) -90°, U3 top (38,15) 0°, U4 top (38,25) 90°. Pad pairs: U1 (11.5,17)/(13.5,14); U2 (25.5,13)/(23.5,16); U3 (36,15.5)/(39,13.5); U4 (38.5,27)/(36.5,24). Pad sizes 1 × 1 and 1.5 × 0.8. Model offsets/rotations and reference translations are in model-placements.README.txt; measure whether exports retain any bodies before planning their decoding. |
| F12: resolvable models | `k10-model-placements-library.kicad_pcb` (in `crates/ipc2581/tests/boards/sources/`) | F11 with each part's model set to KiCad's library `R_0603_1608Metric.step`, so every body resolves; everything else as F11. |

F1–F10 are small focused boards. F11 adds independent top/bottom rotated
placements so a symmetric resistor cannot hide a mirroring error. We compare
F1 with each focused addition; where existing boards change several features,
we make a new CC0 pair changing only one thing before inferring a layout.

## Export recipe and record

We use KiCad 10.0.8 (`kicad-cli version` reports `10.0.8`). Its
`kicad-cli pcb export ipc2581 --help` lists `--version` (IPC-2581 revision,
default `C`), `--units` (default `mm`), `--precision` (default 6), `--compress`,
BOM column choices, and `--variant`. Our baseline command is:

```sh
kicad-cli pcb export ipc2581 --version C --units mm --precision 6 -o <board>.xml <board>.kicad_pcb
```

uncompressed, with no BOM column options and no variant (the default variant).
On December 7, 2026 this wrote `<IPC-2581 revision="C" ...>` with
`units="MILLIMETER"` for `k10-empty-outline` (9127 bytes) and
`k10-via-tenting-spans` (24726 bytes), naming no paths or people; each export does record its own
write time in `HistoryRecord`. We keep revision B exports (`--version B`) with
their revision C twins in `crates/ipc2581/tests/twins`; the README files record
their sources and measurements. The [revision differences](format-notes.md#revision-b)
explain which fields differ and why unplaced slots are omitted.

Each export README must include the source path and SHA-256, output SHA-256,
exact executable version, full command, and help snapshot, revision actually
written, units, precision, compression, origin/offset, layer/part selection,
BOM field mapping (designator, value, footprint, manufacturer, and part number
where available), variant/DNP handling, and every other option/default.
Record absent settings as unavailable, not guessed. Preserve source saved fills;
record any refill or save as a separate derivation. Confirm no private paths or
identifiers survive before sharing. The committed exports are in
`crates/ipc2581/tests/boards/` with their source attribution and this line at
the top of each README:

```text
Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
```

If the exporter omits a feature, record the omission and seek a controlled
fixture rather than teaching the reader a fabricated representation. Later we
export our own Altium boards with their contributor, keeping the same CC0,
privacy, exact-number, and option records, including the Altium version. We use
neither customer boards nor vendor sample boards and never upload boards.
