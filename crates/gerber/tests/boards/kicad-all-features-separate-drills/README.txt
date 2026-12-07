Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Drill files of our k10-all-features.kicad_pcb (crates/kicad-pcb/tests/boards/) as of main, exported with KiCad 10.0.8:
kicad-cli pcb export drill --format excellon --excellon-separate-th
KiCad named the files of through holes k10-all-features-PTH.drl (plated) and k10-all-features-NPTH.drl (unplated); the
blind and buried via files keep their span names (k10-all-features-front-in1.drl, k10-all-features-in1-in2.drl). The files
are as KiCad wrote them. Use them with the Gerber files in ../kicad-all-features-plain/.
