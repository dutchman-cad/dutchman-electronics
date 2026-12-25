Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Nets that no label names, so that a pin names them. U1 to U3 are one symbol with six pins (OUT,
IN, ~{RST}, A/B, 5, and SP ACE); U20 to U30 have one pin of each electrical type, joined with an
output pin of another part; U60 and U62 have a pin of the type no_connect on a wire with other
pins. The netlist holds 42 parts that are listed; #R1 is not.

pin-names.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
