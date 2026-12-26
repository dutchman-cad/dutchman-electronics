Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

One symbol with pins at 8.89 mm right, 6.35 mm up, and 3.81 mm right with 2.54 mm up of its
origin, placed as U1 to U12 in the four turns without a mirror, with mirror x, and with mirror
y. Labels stand on every place a pin could be, so the net names say where the pins are.

turns.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
