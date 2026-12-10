# ODB++ fixture plan

We export the same CC0 boards as for IPC-2581 with KiCad 10.0.8 as a program only. The
exports are in `crates/odbpp/tests/boards/`, one `<board>/` tree each with a
`<board>.README.txt` (source, checksums, command, and settings). Board paths are relative
to `crates/kicad-pcb/tests/boards/`.

The numbers each export must reproduce are those of the IPC-2581 fixture of the same name,
listed in [docs/ipc2581/fixtures.md](../ipc2581/fixtures.md) (rows F1 to F11), whose
authority is each board's own README. Lengths and positions within 0.001 mm; counts,
sides, layer spans, designators, and text exactly.

| Fixture | Export | Tests |
|---|---|---|
| F1 | `k10-empty-outline/` | outline only; step, matrix, units |
| F2 | `k10-outline-shapes/` | outline arc and three cutouts |
| F3 | `k10-one-track-arc-via/` | tracks, exact arc, through via, drill tools |
| F4 | `k10-via-tenting-spans/` | four copper layers, blind, and buried spans, tenting |
| F5 | `k10-one-resistor/` | top SMD part, pads, BOM value |
| F6 | `k10-one-bottom-resistor/` | bottom rotated part |
| F7 | `k10-one-thru-hole-pads/` | plated pads and an unplated hole |
| F8 | `k10-one-zone/` | saved pour fill and its clearance |
| F9 | `k10-silkscreen/` | silkscreen lines, arc, circle, polygon, and text |
| F10 | `k10-four-layer-stackup/` | physical stack and dielectric layers |
| F11 | `k10-model-placements/` | top and bottom rotated placements |

## Export recipe

```sh
kicad-cli pcb export odb --precision 6 --units mm --compression none -o <board> <board>.kicad_pcb
```

Uncompressed, so each file can be read and compared directly. KiCad also writes
`fonts/standard`, a stroke font table identical in every export; we leave it out (its hash
is in each README) and the reader must not need it.

## First observations (to be measured, not assumed)

From `k10-one-track-arc-via/`: `misc/info` gives `ODB_VERSION_MAJOR=8`,
`ODB_VERSION_MINOR=1` and `UNITS=MM`; `matrix/matrix` lists the step and every layer with
its row, context, type, and polarity; each layer has `features` (and `attrlist`), drill
layers a `tools` file; `steps/pcb/eda/data` and `steps/pcb/netlists/cadnet/netlist` exist.
The F3 top copper features show its via as a pad at (140, −120), the track from (110, −110)
to (120, −110), and the arc from (130, −110) to (135, −115) about (130, −115), so the frame
looks like IPC-2581's x = 100 + X, y = −(100 + Y). That must be measured on every fixture
before any reader step relies on it.
