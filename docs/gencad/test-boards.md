# GenCAD test boards

**Status, December 24, 2026:** the exports are made. We used the command line of KiCad 10.0.9 in place of its dialog; the files lie in one folder, and [its README.txt](../../crates/gencad/tests/boards/README.txt) has the command, the options, and the SHA-256 of each. `fixtures/gencad/export.sh` makes them again. What follows is the plan as it was.

A later step needs paired files: a KiCad board with numbers its maker wrote down, and the GenCAD export of that same board. We export from our own CC0 boards so the files are ours to share under CC0. Nothing here changes a board or its README.txt.

## Boards to export

All are in `crates/kicad-pcb/tests/boards/`. Each README.txt has the numbers to compare.

| Board | Used for roadmap step |
|---|---|
| `k10-outline-shapes.kicad_pcb` | 1: outline lines and arcs |
| `k10-empty-outline.kicad_pcb` | 1: a plain rectangle (the export has its four lines) |
| `k10-pad-shapes.kicad_pcb` | 2: pad shapes |
| `k10-pad-shapes-turned.kicad_pcb` | 2 and 4: rotated pads and rotation direction |
| `k10-oval-drills.kicad_pcb` | 2: drills |
| `k10-padstack.kicad_pcb` | 2: padstack layers |
| `k10-one-track-arc-via.kicad_pcb` | 3 and 5: tracks, arcs, via, net |
| `k10-one-thru-hole-pads.kicad_pcb` | 4: through-hole parts |
| `k10-one-resistor.kicad_pcb` | 4: one placed part |
| `k10-one-bottom-resistor.kicad_pcb` | 4: bottom side and mirror |
| `k10-four-layer.kicad_pcb` | 2 and 3: inner layers |

Two extra boards, to learn the unknowns in [plan.md](plan.md) by changing one thing: `k10-one-resistor` with the part moved to a negative coordinate, and the same board at a non-zero rotation. A later lane makes them from the board script, with their own README.txt and the CC0 line.

## How to export

Use KiCad 10.0.8, the same version that wrote the boards. In the PCB editor choose File > Export > GenCAD. For each board make **every export in the table** (the option names below are the dialog's; write down exactly what the dialog shows in your version).

| Run | Settings to record |
|---|---|
| A (defaults) | Leave every box as the dialog opens; record each box's state. |
| B (one change) | Same as A, flip only one option, for example flipping the bottom-side parts or unique pin names; record which. |
| C (origin) | Same as A, with the board's auxiliary origin option on and then off (two files); record the origin the board uses. |

Rules:

1. One option changes per run, so a diff of two exports shows what that option does.
2. Name files `<board>.<run>.cad` (for example `k10-one-resistor.A.cad`). Put them beside a `<board>.<run>.settings.txt` that lists every option and its state, the KiCad version, and the export date.
3. Export from the committed `.kicad_pcb` unchanged. Do not re-save a board first.
4. Each export directory gets a README.txt that starts with the CC0 line from CONTRIBUTING.md and says the files are KiCad's export of the named board.
5. Record the SHA-256 of every file in that README.txt.

## What the later lane does with them

It adds `crates/gencad/tests/boards/<board>/` with the `.cad` files, and a test per roadmap step that reads the `.cad` and compares it with the numbers in the KiCad board's README.txt, with a tolerance of 0.001 mm. It also reads the `.kicad_pcb` through the KiCad reader and compares the two boards.
