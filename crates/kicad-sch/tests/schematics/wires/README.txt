Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Wires that cross with and without a junction, wires that end in the middle of another, pins on
wires and on pins, labels where wires cross, no-connect marks, a slanted wire, and a wire end
0.00004 mm (R36) and 0.00006 mm (R37) beside a pin.

wires.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
