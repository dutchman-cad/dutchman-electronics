Openly licensed board by others, not CC0. License: CC-BY-SA-4.0, https://creativecommons.org/licenses/by-sa/4.0/

Tux Keychain, an open-hardware board by electron271, used here as a real-world six-copper-layer test case with a many-cornered freeform outline, custom-shaped pads, and one zone shared by the inner layers. It is NOT CC0.

License: Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0), https://creativecommons.org/licenses/by-sa/4.0/ . The full text is in LICENSE-CC-BY-SA-4.0.txt, copied from the project.
Attribution (what CC BY-SA 4.0 asks for): "Tux Keychain" (tuxkeychain) by electron271 (https://github.com/electron271/tuxkeychain), licensed under CC BY-SA 4.0. We did not change the file. ShareAlike: this file, and any adapted copy of it, stays under CC BY-SA 4.0. The license covers this board file only; the Apache-2.0 license of the rest of the repository does not apply to it, and reading the file with our code does not make our code a derivative of it.
The project's own README names the sources it builds on, and we pass them on: the Allwinner F1C100s and JW5211 symbols and footprints are from https://github.com/thirtythreeforty/3340_kicad , the schematic is heavily based on thirtythreeforty's business card design (https://www.thirtythreeforty.net/posts/2019/12/my-business-card-runs-linux/businesscard.pdf), and the Tux shape is by Larry Ewing and The GIMP (https://isc.tamu.edu/~lewing/linux/).

Source: https://github.com/electron271/tuxkeychain , file tuxkeychain.kicad_pcb, commit b04b8d2f5e35be7d8466fca8ecbf0ac3087b2bdf (default branch on 2026-12-16; the project has no release tags). The board's own revision is 2 (title block), dated 2025-05-20.

How the file in this folder was made: it is the project's file, byte for byte, as KiCad 9 wrote it (file version 20241229). We did not re-save it. The project and settings files are not included. The footprint libraries and 3D models it names are not in this folder.

Privacy: the board file was scanned for paths, e-mail addresses, computer names and user names before it was committed: none. Its title block holds only the project's public name, revision, date and organization name (the attribution above).

Numbers, as KiCad 9.0 gives them for the file in this folder (pcbnew Python, not our reader):
- Outline (Edge.Cuts): 1 item, a closed polygon of 490 corners (width 0.05) in the shape of Tux, no cutouts. Size on the line centers 50.000 x 60.000 mm (50.050 x 60.050 including the line width). In KiCad's page coordinates the center lines run from (88.5, 51.7) to (138.5, 111.7); Y points down.
- Thickness: 1.600 mm (general thickness and the sum of the stack-up table). The stack-up has five dielectric layers (0.1, 0.535, 0.1, 0.535, 0.1) between six copper layers of 0.035, so the dielectric plus inner copper is 1.51 mm.
- Copper layers: 6 (F.Cu, In1.Cu to In4.Cu, B.Cu).
- Footprints: 56, 53 on the top side and 3 on the bottom. For example U4 QFN-88_EP_10x10_Pitch0.4mm, U6 SOIC-8_5.3x5.3mm_P1.27mm, J3 Jushuo_AFC07-S15FCA-00_1x15-1MP_P0.50_Horizontal, Y1 Crystal_SMD_3225-4Pin_3.2x2.5mm, and logo and graphics footprints with no designator.
- Pads: 246, 2 of them with a custom shape. Tracks: 562. Vias: 82. Arc tracks: 0. Zones: 1 (on five of the six layers). Nets: 77.
