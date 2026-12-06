Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Exported from our k10-all-features.kicad_pcb as of main with KiCad 10.0.8:
kicad-cli pcb export gerbers --no-x2 --no-netlist
kicad-cli pcb export drill --format excellon
The Gerber layer files have every attribute line (G04 #@!, %TF, %TA, %TO, %TD) removed, and the job file is left out,
so each layer's role comes from its file name. The three drill files are as KiCad wrote them: `--no-x2` leaves
their `; #@! TF.FileFunction` comments in, which say which layers the holes span and whether they are plated.
Known dimensions are those in ../kicad-all-features/README.txt.
