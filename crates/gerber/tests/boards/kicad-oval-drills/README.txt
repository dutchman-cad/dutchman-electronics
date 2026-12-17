Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

kicad-oval-drills: the fab outputs of our KiCad board k10-oval-drills (crates/kicad-pcb/tests/boards/k10-oval-drills.kicad_pcb, the board of issue #160 item 9, as of commit 1fd8fed with U2's pad 3; its README.txt gives every slot as KiCad has it), for the Gerber reader's slots. Gerber X2 with the Gerber job file, and Excellon drill files with the slots written both ways KiCad offers.

Exported with KiCad 10.0.8's kicad-cli on Windows, from a folder holding a copy of k10-oval-drills.kicad_pcb, into fresh folders `out` and `route`:

    kicad-cli pcb export gerbers --output out/ --layers F.Cu,B.Cu,F.SilkS,B.SilkS,F.Mask,B.Mask,F.Paste,B.Paste,Edge.Cuts k10-oval-drills.kicad_pcb
    kicad-cli pcb export drill --output out/ --format excellon --drill-origin absolute --excellon-zeros-format decimal --excellon-oval-format alternate --excellon-units mm --excellon-separate-th k10-oval-drills.kicad_pcb
    kicad-cli pcb export drill --output route/ --format excellon --drill-origin absolute --excellon-zeros-format decimal --excellon-oval-format route --excellon-units mm --excellon-separate-th k10-oval-drills.kicad_pcb

The Gerber X3 component layers were added later (issue 316), with the same KiCad 10.0.8 kicad-cli on Windows, from the same copy of the board (unchanged since commit 1fd8fed), into `out`:

    kicad-cli pcb export pos --format gerber --side front --output out/k10-oval-drills-top-pos.gbr k10-oval-drills.kicad_pcb
    kicad-cli pcb export pos --format gerber --side back --output out/k10-oval-drills-bottom-pos.gbr k10-oval-drills.kicad_pcb

The gerbers command keeps KiCad's defaults otherwise (X2 and netlist attributes on, precision 6, mm, Protel extensions, absolute coordinates) and writes the job file by itself. The files of `out` are in this folder, those of `route` in route/.

Coordinates are KiCad's page coordinates in mm with Y up: the board's corner (100, 100) on KiCad's page (Y down) is (100, -100) here, and the outline is the rectangle to (150, -130). Gerber coordinates have 6 decimals; the Excellon files give 3, so KiCad's slot ends are rounded to 0.001 mm (KiCad's (21.2359, 20.5196) is X121.236Y-120.52).

The files and their X2 file function (the job file's FilesAttributes give the same, spelled `SolderMask` and `SolderPaste`):

| file | KiCad layer | .FileFunction | .FilePolarity |
|---|---|---|---|
| k10-oval-drills-F_Cu.gtl | F.Cu | Copper,L1,Top | Positive |
| k10-oval-drills-B_Cu.gbl | B.Cu | Copper,L2,Bot | Positive |
| k10-oval-drills-F_Silkscreen.gto | F.SilkS | Legend,Top | Positive |
| k10-oval-drills-B_Silkscreen.gbo | B.SilkS | Legend,Bot | Positive |
| k10-oval-drills-F_Mask.gts | F.Mask | Soldermask,Top | Negative |
| k10-oval-drills-B_Mask.gbs | B.Mask | Soldermask,Bot | Negative |
| k10-oval-drills-F_Paste.gtp | F.Paste | Paste,Top | Positive |
| k10-oval-drills-B_Paste.gbp | B.Paste | Paste,Bot | Positive |
| k10-oval-drills-Edge_Cuts.gm1 | Edge.Cuts | Profile,NP | (none) |
| k10-oval-drills-job.gbrjob | (job file) | | |
| k10-oval-drills-top-pos.gbr | top-side parts | Component,L1,Top | Positive |
| k10-oval-drills-bottom-pos.gbr | bottom-side parts | Component,L2,Bot | Positive |
| k10-oval-drills-PTH.drl | plated slots, G85 | Plated,1,2,PTH | |
| k10-oval-drills-NPTH.drl | the non-plated slot, G85 | NonPlated,1,2,NPTH | |
| route/k10-oval-drills-PTH.drl | plated slots, routed | Plated,1,2,PTH | |
| route/k10-oval-drills-NPTH.drl | the non-plated slot, routed | NonPlated,1,2,NPTH | |

The slots. Each is one tool hit from one end circle's center to the other's, the tool as wide as the slot (T1C0.800 plated, T1C1.000 non-plated); the slot's length is that distance plus the tool's diameter. In the G85 files a slot is one line, `X109.4Y-110.0G85X110.6Y-110.0`; in route/ it is `G00X109.4Y-110.0`, `M15`, `G01X110.6Y-110.0`, `M16`. Each slot is followed by `G05` (back to drilling). The 9 slots (pad, as in the board's README.txt; ends as the files give them):

| pad | plated | from | to | width |
|---|---|---|---|---|
| U1 pad 1 | yes | (109.4, -110) | (110.6, -110) | 0.8 |
| U1 pad 2 | yes | (118, -109.4) | (118, -110.6) | 0.8 |
| U1 pad 3, turned 30 | yes | (125.48, -110.3) | (126.52, -109.7) | 0.8 |
| U1 pad 4, drill offset | yes | (133.6, -110) | (134.4, -110) | 0.8 |
| U1 pad 6, turned 90, drill offset | yes | (110, -118.4) | (110, -117.6) | 0.8 |
| U1 unplated hole | no | (140.3, -110) | (141.7, -110) | 1.0 |
| U2 pad 1 (bottom, turned) | yes | (128.984, -124.3) | (127.944, -123.7) | 0.8 |
| U2 pad 2 (bottom, turned) | yes | (121.236, -120.52) | (121.836, -119.48) | 0.8 |
| U2 pad 3 (bottom, turned, drill offset) | yes | (122.846, -126.53) | (122.154, -126.13) | 0.8 |

The drills of U1's pads 4 and 6 and U2's pad 3 stay at the pads' positions; their copper (in the Gerber copper and mask layers) is set off 0.4 from the hole, as the board's README.txt says. U2's pad 3 is flashed as `RotRect,3.000000X2.000000X150.000000` at X122153590Y-126130127, KiCad's copper center (22.1536, 26.1301) on the page. The job file gives 2 copper layers, 1.6 mm, finish None, and names only the Gerber files, not the drill files.

What was changed after the export (with a script, nothing else touched):
- The export time, in every TF.CreationDate (Gerber, Excellon, job file) and in the comment lines (`G04 Created by KiCad (PCBNEW 10.0.8) date ...`, `; DRILL file KiCad 10.0.8 date ...`): set to 2026-11-29 00:00:00, time zone +00:00.
- The project GUID, in every TF.ProjectId and the job file's ProjectId: set to 00000000-0000-0000-0000-000000000000.
- No paths or user names were in the files; TF.SameCoordinates is `Original` (no GUID). The generator (KiCad, Pcbnew, 10.0.8) was kept.
- The component layers were changed the same way (CreationDate, the date comment and the ProjectId GUID), and nothing else.

The component layers: one ComponentMain flash per part with .C, .CFtp, .CLbN, .CMnt and .CRot (no .CVal: the board's values are empty; no .CHgt). U1 Slots on the top at (125, -110), not turned, .CRot 0; U2 Slots on the bottom at (125, -122), turned 150 on the board, written .CRot -30: a bottom-side rotation other than 90 or -90, which tells the two readings of the bottom side's rotation zero apart (docs/gerber-sources.md). The job file does not name these files (KiCad's position export does not touch it).
