Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
FUSION-VERSION
DATE

f05-bottom-rotated: parts at 90 and 270 degrees, top and bottom
Units: mm and degrees. Values are computed from the design table (gen.py).

Board outline: 50 x 30, area 1489.497787 mm2
  arc: center (46, 26) radius 4, 0 to 90 deg
  cut-out: center (44, 8) diameter 3
Copper layers: 2, stack thickness 1.57 mm (Fusion's default: 1.5 mm core + 0.035 mm copper each side)
Parts: 6
  R1 value 10k package R0603 at (20, 20) rot 0 side top
  J1 value HDR2 package TH2 at (8, 22) rot 0 side top
  R2 value 1k package R0603 at (30, 6) rot 90 side top
  R3 value 2k2 package R0603 at (36, 6) rot 270 side top
  R4 value 4k7 package R0603 at (12, 16) rot 90 side bottom
  R5 value 100k package R0603 at (16, 16) rot 270 side bottom
Nets: 1 SIG
Tracks: 3; length per layer: Bottom 12, Top 18.283185; width classes: 0.25, 0.4
Vias: 1
  SIG at (24, 12) drill 0.3 diameter 0.6 through
Holes: unplated 1 [2.0]; plated pad drills 2 [0.9, 0.9]
Polygons: none
Texts: 0

The XML export may drop (to confirm in Fusion):
  - Fusion-only data: cloud library links, manufacturing settings

Saved smashed text attributes observed in the XML export (board coordinates):
  R2 NAME: (29.96698125, 5.959359375), size 1.27, layer 25, R90
  R2 VALUE 1k: (30.05841875, 5.959359375), size 1.27, layer 27, R90
  R4 NAME: (12.03301875, 15.959359375), size 1.27, layer 26, MR90
  R4 VALUE 4k7: (11.94158125, 15.959359375), size 1.27, layer 28, MR90
We use these saved positions instead of the package NAME and VALUE defaults.
MR90 becomes mirrored text with a 270-degree turn in the neutral model.
