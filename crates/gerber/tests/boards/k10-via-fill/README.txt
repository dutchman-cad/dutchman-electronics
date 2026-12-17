Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

k10-via-fill: a 4-layer test board with a different IPC-4761 via protection on each via

KiCad version: 10.0.8 (file version 20260206), made with KiCad's own Python scripting.
Board: 40 x 30 mm, outline from (100, 100) to (140, 130) mm in KiCad coordinates (Y down).
Layers: F.Cu, In1.Cu, In2.Cu, B.Cu, KiCad's default 4-layer stackup (no stackup section saved).
Copper: a GND plane on all four copper layers (1 mm in from the edge); every via is on net GND, so each barrel joins copper on the layers it spans.

Vias (all 0.3 mm drill, 0.6 mm diameter, net GND):
  V1  (110, 110)  through F.Cu-B.Cu    plain: not filled, not capped, not plugged, not tented, not covered
  V2  (120, 110)  through F.Cu-B.Cu    filled only                      (IPC-4761 Type V)
  V3  (130, 110)  through F.Cu-B.Cu    filled and capped                (IPC-4761 Type VII)
  V4  (110, 120)  through F.Cu-B.Cu    plugged front and back, not filled (IPC-4761 Type III-b)
  V5  (120, 120)  blind   F.Cu-In1.Cu  filled                           (IPC-4761 Type V on a blind via)
Every protection is set on the via itself (not "from board"); the board-level default is (filling no).
In the .kicad_pcb each via carries (tenting), (capping), (covering), (plugging) and (filling) entries.

Plating thickness: KiCad 10.0.8 does not let a board set it. The stackup has no plating field, the file format has no token for it,
and the scripting API only reads it (BOARD_DESIGN_SETTINGS.GetHolePlatingThickness() = 0.020 mm, KiCad's fixed value).
So this board uses KiCad's fixed 0.020 mm.

What each export carries about via protection:
  k10-via-fill.kicad_pcb   all of it, per via
  k10-via-fill.tgz         ODB++: KiCad writes protection layers to the matrix (FILLING_F.CU, CAPPING_F.CU, PLUGGING_FRONT, PLUGGING_BACK)
  k10-via-fill.xml         IPC-2581: holes and via pads only (platingStatus="VIA"); KiCad 10.0.8 writes no fill, cap or plug data
  gerber/                  Gerber X2 copper, mask, silk and outline layers, job file (k10-via-fill-job.gbrjob), Excellon drill
                           files (k10-via-fill.drl through, k10-via-fill-front-in1.drl for the blind F.Cu-In1.Cu span) and drill
                           maps; no fill, cap or plug attributes
  k10-via-fill.step        STEP board model

Licence: CC0 1.0 Universal. An original design made for this test set; no part of it comes from anyone else's board.
To the extent possible under law, the authors have waived all copyright and related rights to this work.
