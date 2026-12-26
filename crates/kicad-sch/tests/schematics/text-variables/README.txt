Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Text variables in fields, labels, a sheet name, a sheet pin, and a power symbol, on two sheets
with different title blocks. The project file beside it holds the variable PV.

text-variables.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
