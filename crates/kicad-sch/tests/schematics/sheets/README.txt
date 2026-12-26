Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Nine sheets, up to three deep: sheet pins with and without a label of their name, names that two
sheets give, power and global labels over sheets, two sheets joined side by side, and sheets
that are not on the board, not in the parts list, or not populated.

sheets.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
