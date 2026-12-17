Openly licensed board by others, not CC0. License: CC-BY-SA-4.0, https://creativecommons.org/licenses/by-sa/4.0/

SAVITAR V2, an open-hardware line-follower robot board by alexandrumot, used here as a real-world four-layer test case with copper zones on both inner layers, custom-shaped pads, and two separate board outlines in one file. It is NOT CC0.

License: Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0), https://creativecommons.org/licenses/by-sa/4.0/ . The full text is in LICENSE-CC-BY-SA-4.0.txt, copied from the project.
Attribution (what CC BY-SA 4.0 asks for): "SAVITAR V2" (SAVITAR-V2-LFR) by alexandrumot (https://github.com/alexandrumot/SAVITAR-V2-LFR), licensed under CC BY-SA 4.0. We did not change the file. ShareAlike: this file, and any adapted copy of it, stays under CC BY-SA 4.0. The license covers this board file only; the Apache-2.0 license of the rest of the repository does not apply to it, and reading the file with our code does not make our code a derivative of it.

Source: https://github.com/alexandrumot/SAVITAR-V2-LFR , file SAVITAR_V2.kicad_pcb, commit 33fbc5cd43492b8bc5d26f21037e572d5a07c295 (default branch on 2026-12-16; the project has no release tags).

How the file in this folder was made: it is the project's file, byte for byte, as KiCad 10 wrote it (file version 20260206). We did not re-save it. The project and settings files are not included. The footprint libraries and 3D models it names are not in this folder.

Privacy: the board file was scanned for paths, e-mail addresses, computer names and user names before it was committed: none. It has no title block. (One part description ends in "@en-us", a language tag, not an address.)

Numbers, as KiCad 10 gives them for the file in this folder (pcbnew Python, not our reader):
- Outline (Edge.Cuts): 50 items (19 lines and 31 arcs, width 0.254), forming two separate closed contours and no cutouts: a main board of 83.602 x 45.990 mm on the line centers (from (186.7, 52.998) to (270.302, 98.988) in KiCad's page coordinates; Y points down), holding 97 footprints, and a long sensor board of 128.834 x 24.834 mm (from (164.659, 25.253) to (293.493, 50.087)), holding 65 footprints. The sizes come from the line and arc numbers in the file; KiCad's own polygon outline of the main board measures 83.604 x 45.990 because it replaces arcs by short lines.
- Thickness: 1.600 mm (general thickness and the sum of the stack-up table). The stack-up has prepreg 0.1, In1.Cu 0.035, core 1.24, In2.Cu 0.035, prepreg 0.1 between the 0.035 outer copper layers, so the dielectric plus inner copper is 1.51 mm.
- Copper layers: 4 (F.Cu, In1.Cu, In2.Cu, B.Cu; the inner layers are named GND1.Cu and GND2.Cu, the outer ones SIG1.Cu and SIG2.Cu).
- Footprints: 164, 148 on the top side and 16 on the bottom. For example DEMUX1 74HC238D653, DRV1 SOP65P640X120-17N, FPC1 FPC-SMD_23P-P0.50_JS_AFD01-S23FCA-00, SW1 TS1187ABAB.
- Pads: 623, 2 of them with a custom shape. Tracks: 891. Vias: 230. Arc tracks: 0. Zones: 6 (counted per layer: 5 on F.Cu, 1 on In1.Cu, 1 on In2.Cu, 1 on B.Cu, so some zones span several layers). Nets: 170.
