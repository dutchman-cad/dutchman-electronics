Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote these files by hand. All dimensions are in millimeters. All pads
are 1 by 1 squares. All parts have zero rotation.

controls.kicad_pcb
The outline runs from (100,100) to (160,140). Thickness is 1.6.
The board counts Y down. We give file coordinates here.
- TP1 at (105,105) on the bottom has pad 1 at offset (1,2) on RESET.
  The point in the design is (106,-107,-0.04). We use the default
  0.035 copper and 0.005 extra pad copper in docs/kicad-stackup.md.
- The remaining parts are on top at Y = 110. SW1 at X = 110 has pad 1
  (NO, RESET) at offset (-1,0) and pad 2 (COM, GND) at (1,0).
  It closes 2 to 1. SW2 at X = 120 uses the same offsets for START
  and GND. Its numbers alone leave the action unknown.
- SJ1 at X = 130 has pads 1 and 2 on A and B at X offsets -0.5 and 0.5.
  Its footprint says the solder jumper is bridged.
- JP1 at X = 140 has header pins 1, 2, and 3 on A, SEL, and B at X
  offsets -2, 0, and 2. Positions are 1 to 2 and 2 to 3. State unknown.
- J1 at X = 150 has TX and RX at X offsets -1 and 1. It is a connector.

controls.brd and controls.sch
The outline runs from (0,0) to (40,30). All parts are on top at Y = 5.
- TP1 at X = 5 has pad P on START at offset (1,0), giving (6,5).
- SW1, SJ1, and JP1 at X = 10, 15, and 20 have pads 1 and 2 at X
  offsets -1 and 1. SW1 and SJ1 have START and GND. JP1 has START
  on both pads. That leaves its kind and state unknown.
- Only the schematic names SW1 as a push button. Its symbol pins NO
  and COM at (0,0) and (0,2.54) map to pads 1 and 2. It closes 2 to 1.
- SJ1 is an open solder jumper. Each jumper has position 1 to 2.

We also vary the text in memory. We check duplicate references, conflicting
contact names, an Open value against a Bridged footprint, and an explicit
Normally_Open button beside an LED. We check that Button_Cell and OPEN_DRAIN
alone give no evidence of a push button or an open jumper.
