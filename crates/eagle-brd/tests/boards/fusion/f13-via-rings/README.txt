Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
Built in Autodesk Fusion 2707.1.23
2026-12-15

f13-via-rings: six through vias on 4 copper layers, from a ring smaller than its hole to one above the rule's size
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
Parts: 0
Nets: 1 SIG
Tracks: 0; length per layer: none; width classes: none
Vias: 6
  SIG at (6, 15) drill 0.2 diameter 0.254 through
  SIG at (12, 15) drill 0.508 diameter 0.254 through
  SIG at (18, 15) drill 0.3 diameter automatic through
  SIG at (24, 15) drill 0.3 diameter 0.4 through
  SIG at (30, 15) drill 0.3 diameter 0.6 through
  SIG at (36, 15) drill 0.3 diameter 0.8 through
Holes: unplated 0 []; plated pad drills 0 []
Polygons: none
Texts: 0

The XML export may drop (to confirm in Fusion):
  - layer thicknesses (the .brd may keep only the layer setup string)
  - Fusion-only data: cloud library links, manufacturing settings

Via ring diameters read from the files in cam/ (mm):
  id position  drill  saved      Top      Inner 2  Inner 15 Bottom
  A  (6, 15)  0.2    0.254      0.2540   0.6064   0.6064   0.2540  
  B  (12, 15)  0.508  0.254      0.2540   0.9144   0.9144   0.2540  
  C  (18, 15)  0.3    automatic  0.7064   0.7064   0.7064   0.7064  
  D  (24, 15)  0.3    0.4        0.4000   0.7064   0.7064   0.4000  
  E  (30, 15)  0.3    0.6        0.6000   0.7064   0.7064   0.6000  
  F  (36, 15)  0.3    0.8        0.8000   0.7064   0.7064   0.8000  

Outer layers: the saved diameter, even when it is below the rule's minimum ring (A, D) or smaller than the hole (B).
Only the via with no saved diameter (C) gets the rule's size there.
Inner layers: always the rule's size, drill + 2 x max(8 mil, 25 % of the drill), whatever diameter is saved (E and F give 0.7064 too).
Fusion refused nothing and changed no size on entry; the .brd holds every diameter as entered.
Rules in the .brd: rlMinViaOuter and rlMinViaInner 8mil, rlMaxViaOuter and rlMaxViaInner 20mil, rvViaOuter and rvViaInner 0.25.

cam/ was made with Fusion's own default 4-layer CAM job (example_4_layer.cam), no setting changed. gerber_job.gbrjob lost its
Owner line and its project name is this design's name; the empty part list is left out. Every other file is as exported.
