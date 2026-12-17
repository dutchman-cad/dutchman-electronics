# Eagle test boards

We test the Eagle XML reader on openly licensed open-hardware boards that their
makers publish and on original CC0 boards made in Fusion Electronics. Standalone Eagle is no longer
available (see [sources](sources.md)), and published boards cover two- and
four-layer stacks, blind vias, panels, and real-world quirks that a small
synthetic set would miss.

## Fusion Electronics test boards

Unlike the pinned set below, these boards are committed: they are original CC0
test boards that a contributor made in Fusion Electronics from scripts, one
feature apart, and released under CC0 1.0 (each README.txt starts with the CC0
line). They live in `crates/eagle-brd/tests/boards/fusion/<name>/` with the
exported `.brd`, Fusion's own 3D PCB export (`.step`), the script that built the
design (`.scr`), for a design with parts the schematic (`.sch`) and the script
that built it (`.sch.scr`), the `README.txt` and an `expected.json` with the
numbers the design was built to. The library the part scripts call
(`../lib/fixtures.scr`, made into `fixtures.lbr`) is in
`crates/eagle-brd/tests/boards/fusion/lib/`. `crates/eagle-brd/tests/fusion.rs` reads every folder there
and measures the reader per feature; to add a design, copy its folder. The set now includes
f01–f06 and f08–f13 (twelve boards). f08 adds the
recorded four-layer stack, f09 a blind via, f10 the FIXT3 part, f11 a separate
two-sheet schematic, f12 non-default design rules, and f13 six via sizes with the
fabrication files Fusion made from them (`cam/`). The supplied f09 has no
buried via. Version/date placeholders in the five new README records remain
unconfirmed. Results
and what the files carry are in [Fusion Electronics](fusion.md).

Refreshed export measurements (file-inspection projections, pending CI):

| Feature | Matched |
|---|---|
| Copper layer count | 11 of 11 |
| Stack thickness | 6 of 11 |
| Individual copper thickness | 15 of 20 |
| Dielectric gaps | 15 of 15 |
| Saved rectangular polygon boundary plus half-width (XML evidence) | 6 of 6 |

The new f08 setup fixes its former two-layer count. Its unchanged array entry
15 still records 0.035 mm copper, so its foil and total thickness differ from
the design record, as in f09–f12. The refreshed STEP files remain references;
the board reader does not consume them.

## Rules

- Only boards under a license CONTRIBUTING.md accepts for others' open hardware:
  CC0 1.0, CC BY 4.0 or CC BY-SA 4.0. No version 3.0 licenses, no NC or ND
  variants, no repository without a license file.
- Each board comes from the maker's own published repository, pinned to a commit,
  with its SHA-256 recorded. Never from another tool's source tree.
- We commit no board file. `fixtures/eagle/fetch.sh` downloads the pinned set
  into an empty folder outside the repository and refuses any file whose SHA-256
  differs. Nothing downloaded is run. Tests that need the boards skip with a
  message when the folder is absent; CI fetches it.
- `fixtures/eagle/boards.tsv` lists each board (repository, commit, path, SHA-256,
  license id) and `fixtures/eagle/ATTRIBUTION.md` gives the attribution each
  license asks for: creator, license, source, and that we only read the file.
- Expected numbers come from the board as its maker's tools report it (outline
  size, copper layer count, part count) or from counting elements in the XML,
  never from our own reader's output.

## The set

All are SparkFun hardware under CC BY-SA 4.0 ("SparkFun hardware is released
under Creative Commons Share-alike 4.0 International", each repository's
LICENSE.md). Sizes are of the pinned file.

| Board | Repository, commit, path | Eagle version | What it covers |
|---|---|---|---|
| WS2812 Breakout | sparkfun/WS2812_Breakout @80e00a06f276, Hardware/SparkFunws2812bBreakout.brd | 6.6.0 | Smallest board (38 KB): outline, two layers, a few parts |
| Tiny AVR Programmer | sparkfun/Tiny-AVR-Programmer @8169e041d0f3, Hardware/Tiny_Programmer.brd | 6.5.0 | Early XML version, 31 curved wires |
| OpenLog | sparkfun/OpenLog @140fe56ee7d3, hardware/OpenLog.brd | 7.5.0 | Two layers, pours, through vias |
| Pro Micro | sparkfun/Pro_Micro @df836f3bf295, Hardware/v13/SparkFun_Pro_Micro.brd | 7.3.0 | Many arcs (49 curved wires) |
| Qwiic Joystick | sparkfun/Qwiic_Joystick @872ce30c7db7, Hardware/Qwiic Joystick_Eagle/Qwiic Joystick.brd | 9.0.1 | Eagle 9 format |
| LiPo Fuel Gauge | sparkfun/Lipo_Fuel_Gauge @e3e707c39049, Hardware/SparkFun_Lipo_Fuel_Gauge.brd | 9.6.2 | Last standalone release |
| RedBot | sparkfun/RedBot @9a9ef921bd06, Hardware/RedBot.brd | 6.4 | Oldest; copper on layers 2 and 15 as well as 1 and 16 |
| MicroMod ESP32 | sparkfun/MicroMod_Processor_Board-ESP32 @0faa0480023b, Hardware/SparkFun_MicroMod_ESP32.brd | 9.6.2 | Four copper layers, through vias |
| Artemis | sparkfun/SparkFun_Artemis @e1d026549109, Hardware/SparkFun_Artemis.brd | 9.2.0 | Four copper layers, blind vias spanning 1-2 and 15-16 |
| Edge panel | sparkfun/SparkFun_Edge @9efcf61f2879, Production/SparkFun_TensorFlow_Ambiq_Apollo3-Panel.brd | 9.2.2 | Panel of boards; vias spanning 1-2 and 1-15 |

Full commits and SHA-256 values are in [`fixtures/eagle/boards.tsv`](../../fixtures/eagle/boards.tsv);
attribution is in [`fixtures/eagle/ATTRIBUTION.md`](../../fixtures/eagle/ATTRIBUTION.md).

## Not covered

- **Buried vias** (inner layer to inner layer): no board in either set has one, and
  we found none among the licensed public boards we checked. We list buried vias
  as untested; the reader reads their span as the file gives it and says so in a
  note until a public board with one is found.
- **Binary (pre-6) Eagle boards**: out of scope; the reader refuses them with a
  clear error.
- **Fusion Electronics designs beyond the set below**: the first designs are
  listed under "Fusion Electronics test boards"; features not yet in a design
  (see [Fusion Electronics](fusion.md)) are untested.
