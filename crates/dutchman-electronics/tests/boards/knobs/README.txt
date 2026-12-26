Original test boards made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

python3 fixtures/knobs/build.py writes these files. All dimensions are in millimeters. All pads
are 0.8 by 0.8 squares. tests/knobs.rs checks the answers below.

knobs.kicad_pcb and knobs.kicad_sch
The outline runs from (100,100) to (185,150). Thickness is 1.6. The board counts Y down, and the
design counts it up. The schematic holds only ENC2 and K1. Pad offsets are those of the
footprint before its turn. "Center" is the answer in the design. Its z is 1.51 on top (the top
of the board solid) and 0 on the bottom.

- ENC1, rotary encoder with a switch, at (112,112), turned by 90 degrees, on top. Pads A (-3,-2)
  on ENC_A, B (-3,2) on ENC_B, C (-3,0) on GND, S1 (5,-1) on KNOB, and S2 (5,1) on GND. Center
  (112,-111). The button joins S1 and S2. Field Detents is 24, and the description says 12 pulses
  per turn.
- ENC2 at (112,130) on the bottom. Pads 1, 2, and 3 at X -2, 0, and 2 on ENC2_A, GND, and ENC2_B.
  Only the schematic says that it is a rotary encoder and that the pads are A, C, and B, with 30
  detents and 15 pulses per turn. It has no button. Center (112,-130).
- SW1, DIP switch, at (130,112), turned by 30 degrees. Pads 1 to 4 at X -3.5 and Y -3.81, -1.27,
  1.27, and 3.81, and pads 5 to 8 at X 3.5 back up. Ways: 1 with 8, 2 with 7, 3 with 6, and 4 with
  5. Pads 1 to 4 are on AD0 to AD3, and the others on GND. Center (130,-112).
- SW2, slide switch, at (130,125). Pads 1, 2, and 3 at X -2, 0, and 2 are NC (no net), COM (VOUT),
  and NO (VBATT). Positions: 2 with 1, then 2 with 3. Center (130,-125).
- SW3, toggle switch, SPST, at (130,132). Pads 1 and 2 at X -2 and 2 on MODE and GND. Positions:
  open, then 1 with 2.
- SW4, rotary switch with three throws, at (130,139). Pads COM, 1, 2, and 3. The numbers do not say
  which position they are, so its positions are unknown.
- K1 at (145,112). Pads 1 to 5. Only the schematic says that it is a relay: 1 is COIL+, 2 is COIL-,
  3 is COM, 4 is NO, and 5 is NC. The board has no net on pad 5. Center (145,-113.5).
- BZ1, active buzzer, at (145,128). Pad 1 is + on +5V, and pad 2 is - on BZ_N. Diode D1 lies beside
  it. Transistor Q1 joins BZ_N to GND, and R1 joins its base to BEEP. It sounds while BEEP is high.
- LS1, speaker, at (145,138) on the bottom. Pad 1 on GND and pad 2 on SPK, without pin names. It has
  current while SPK is high.
- BZ2, sounder, at (145,143). Pad 1 on BZ2_N and pad 2 on +5V. It sounds while BZ2_N is low.
- U1 is the chip that all the driven nets go to.
- Not in the lists: J1 (a connector with the value Relay), U2 (a switch regulator in a DIP
  package), U3 (a chip that reads a rotary encoder), and RL3 and SW5, whose references alone
  prove nothing. SW6 is a push button.

knobs-eagle.brd and knobs-eagle.sch
The outline runs from (0,0) to (60,35). Y counts up. The schematic holds only S1 and K1.

- ENC1, rotary encoder, at (10,10) with rotation MR90, on the bottom. The same pads as ENC1 above,
  on TURN_A, TURN_B, GND, PRESS, and GND. Center (10,11). The value says 20 detents.
- S1 at (25,10), turned by 90 degrees. The pads of SW1 above. Only the schematic says that it is
  a DIP switch. The ways are the same.
- K1 at (40,8). Only the schematic says that it is a relay. Its coil is 1 and 2. Its poles are 3, 4,
  and 5, and 6, 7, and 8, each in the order COM, NO, and NC.
- S2, toggle switch, at (10,25). Pads NC, COM, and NO at X -2, 0, and 2.
- SG1, passive buzzer, at (25,25). Pad + at X -2 on TONE, and pad - at X 2 on GND. It has current
  while TONE is high.
- Not in the lists: J1 (a connector for a relay) and IC1 (a switch regulator in a DIP package).

The tests also change the files in memory: names that contradict each other, a DIP switch with
another numbering, repeated references, and boards that go past the limits.
