Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

One file used twice as the sheets Left and Right, each with a further sheet inside. Its file is
in the folder sub, and the inner one is found from there. The parts of the left use are R100 to
R108, those of the right one R200 to R208.

repeated-sheet.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
