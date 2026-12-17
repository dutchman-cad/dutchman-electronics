Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
Fusion Electronics 2707.1.23 (Fusion Personal, macOS)
2026-12-09

f02-track-via: one top track, one bottom track, a through via and a track arc
Units: mm and degrees. Values are computed from the design table.

Board outline: 50 x 30, area 1489.497787 mm2
  arc: center (46, 26) radius 4, 0 to 90 deg
  cut-out: center (44, 8) diameter 3
Copper layers: 2, stack thickness 1.57 mm (1.5 mm core plus 0.035 mm copper on each side; not set by rules)
Parts: 0
Nets: 1 SIG
Tracks: 3; length per layer: Bottom 12, Top 18.283185; width classes: 0.25, 0.4
Vias: 1
  SIG at (24, 12) drill 0.3 diameter 0.6 through
Holes: unplated 0 []; plated pad drills 0 []
Polygons: none
Texts: 0

The XML export may drop (to confirm in Fusion):
  - Fusion-only data: cloud library links, manufacturing settings

Made in Fusion Electronics 2707.1.23 (2026-12-09): the .scr ran with no failed command; the files are
f02-track-via.brd (Eagle XML board, Fusion's own export); its 3D PCB export is added once it is re-exported. No schematic:
this design has none. Checked against expected.json: outline,
corner arc, 3 mm cut-out (a layer-20 circle in the XML), the three tracks (Top 18.283185, Bottom 12.0) and the via all match.
