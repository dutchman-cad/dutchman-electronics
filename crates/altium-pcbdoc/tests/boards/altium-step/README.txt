Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Altium's own STEP export of 20 of our test boards (see #198), to check the outline, the drilled
holes and the component placement we write against Altium's. Each <board>.step is an export of
../<board>.PcbDoc exactly as committed on 2026-12-02 (all-features with step 15), made from a
file copy that was opened, exported and closed without saving. all-features was opened through a
copy of its project, all-features.PrjPcb. The exports of our own CC0 boards are CC0 too.

Made in Altium Designer 26.12.2 with File > Export > STEP 3D, a file name, then the Export
Options dialog (export-dialog.png). Its settings, Altium's defaults, the same for all 20:
    Export Folded Board          on, Rate 0%
    Skip Free 3D Bodies          off
    Skip Hidden 3D Bodies        off
    Export As Single Part        off
    Components With 3D Bodies    Export All
    3D Bodies Export Options     Export both
    Pad Holes                    Export All (choices: Export All / Export Selected)
    Component Suffix             None
There is no via-hole option. Despite Pad Holes: Export All, these exports omit via drills
and non-round pad holes, including all-features SQH (square, side 0.700 mm); the board author
confirmed the dialog choices and omission in #248.
The dialog has no layer options: its Advanced section only says that copper representations come
with Altium MCAD CoDesigner. So each file holds the board body (named PCB, a solid "Board" with its
outline, cutouts and drilled holes) and the 3D bodies of the components, and no copper, solder
mask or silkscreen. A board without components is about 10.6 KB.

Boards: one-resistor, one-track, one-via, one-fill, one-region, one-pour, one-text,
one-ttf-text, one-bottom-resistor, one-oval-pad, pad-shapes, pad-shapes-custom,
mask-expansion-0-15, pad-mask-overrides, vias-tenting, outline-with-arcs, outline-with-hole,
four-layer, stroke-fonts, all-features.

The files are written by Open CASCADE 7.9 inside Altium: the header names only 'Author' and
'Open CASCADE'. Altium names each component's product by its designator, and some products by an
8-digit number of its own, which changes with every export. A privacy scan of all 20 found no
path, user name or licence data.
