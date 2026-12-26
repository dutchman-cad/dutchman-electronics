Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Parts with several units, fields that differ between the units, body styles, another function
chosen for a pin, stacked pin numbers ([3-5] and [7,9]), a symbol with its own copy in the file
(R17), one without a library symbol (U9), one that two projects list (R92), and parts that are
not on the board, not in the parts list, or not populated.

units.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
