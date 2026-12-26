Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

The header 20230121 of an older file, where a ~ is an empty text and the body style is called
convert.

old-header.net is the netlist that KiCad 10.0.9 wrote for it (kicad-cli sch export netlist, KiCad's own
format), unchanged. The schematic is written by fixtures/kicad-sch/build.py, which holds every
position; the grid is 1.27 mm. fixtures/kicad-sch/run.sh makes both again.
