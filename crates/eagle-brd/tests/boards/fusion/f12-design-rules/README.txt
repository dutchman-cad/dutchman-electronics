Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
FUSION-VERSION
DATE

f12-design-rules: a non-default rule set (mask expansion, restring, clearances)
Units: mm and degrees. Values are computed from the design table (gen.py).

Board outline: 50 x 30, area 1489.497787 mm2
  arc: center (46, 26) radius 4, 0 to 90 deg
  cut-out: center (44, 8) diameter 3
Copper layers: 4, stack thickness 1.505 mm
  Top (copper): 0.035
  prepreg1 (prepreg): 0.2
  Route2 (copper): 0.0175
  core (core): 1
  Route15 (copper): 0.0175
  prepreg2 (prepreg): 0.2
  Bottom (copper): 0.035
Parts: 7
  R1 value 10k package R0603 at (20, 20) rot 0 side top
  J1 value HDR2 package TH2 at (8, 22) rot 0 side top
  R2 value 1k package R0603 at (30, 6) rot 90 side top
  R3 value 2k2 package R0603 at (36, 6) rot 270 side top
  R4 value 4k7 package R0603 at (12, 16) rot 90 side bottom
  R5 value 100k package R0603 at (16, 16) rot 270 side bottom
  U1 value FIXT3 package FIXT3 at (38, 10) rot 0 side top
Nets: 3 B1, GND, SIG
Tracks: 3; length per layer: Bottom 12, Top 18.283185; width classes: 0.25, 0.4
Vias: 2
  SIG at (24, 12) drill 0.3 diameter 0.6 through
  B1 at (45, 14) drill 0.2 diameter 0.45 blind span [1, 2] (Eagle layers [1, 2])
Holes: unplated 1 [2.0]; plated pad drills 2 [0.9, 0.9]
  In Fusion's STEP export both plated drills measure 0.02285625 (cylinder radius 0.0011428125 cm):
  the saved library holds the scripted sizes times 0.0254.
Polygons: {'Top': 1}
  GND on Top isolate 0.5 width 0.2
Texts: 0
Schematic: {"sheets": 2, "sheet_parts": {"1": ["R1", "R2", "R3", "J1"], "2": ["R4", "R5", "U1"]}, "bus": "D[0..1]", "bus_count": 1, "stub_nets": ["D0", "D1"]}
Rules: mdCopperDimension=0.5, mdPadPad=0.2, mdPadVia=0.2, mdSmdPad=0.2, mdSmdSmd=0.2, mdSmdVia=0.2, mdViaVia=0.2, mdWirePad=0.2, mdWireVia=0.2, mdWireWire=0.2, mlMaxStopFrame=0.1, mlMinStopFrame=0.1, rlMaxPadTop=0.2, rlMaxViaOuter=0.15, rlMinPadTop=0.2, rlMinViaOuter=0.15

The XML export may drop (to confirm in Fusion):
  - 3D package link of FIXT3 (the 3D PCB STEP carries the model, the .brd only the package)
  - layer thicknesses (the .brd may keep only the layer setup string)
  - some design rules (check which keys survive in the <designrules> block)
  - sheet split, bus and net stubs (live only in the .sch)
  - Fusion-only data: cloud library links, manufacturing settings
