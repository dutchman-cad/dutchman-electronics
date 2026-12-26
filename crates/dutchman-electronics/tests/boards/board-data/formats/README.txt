Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We made these small LED layouts from our CC0 test files in the readers' tests/boards
folders. Lengths below are in millimeters and angles are in degrees. Each LED is D1.

- blue.dipxml uses the surface pads of DipTrace 04-bottom. The board is 50 by 30.
  D1 is on the bottom at (15, 10), turned 1.5708 radians in the file. Pads 1 and 2
  are 1.2 by 1.4 at local x = -1 and 1, y = 0. The value is LED blue. Neither pad
  has a net.
- rail.cad and amber.xml use the GenCAD and IPC-2581 layouts of k10-one-resistor.
  The board is 50 by 30. D1 is on top at (125, -115), turned 0. The pads are
  0.9 by 0.95 at (124.2, -115) and (125.8, -115). In GenCAD we give D1 the value
  LED and connect K to GND and A to VCC. It is always lit and its color is unknown.
  In IPC-2581 the parts list says Amber. Pads 1 and 2 have no nets.
- red.fz uses the part and drawing of Fritzing two-parts. We pack it with part.demo.fzp
  and svg.pcb.demo.svg. D1 replaces U1 on top with the same pads and the value LED red.
  Pin 1 is at (6.35, 7.62). No supply is connected.
- components replaces steps/pcb/layers/comp_+_top/components in our ODB++ job
  k10-one-resistor. The place and pads match amber.xml. The value is LED green.
- circuit.lp replaces circuit/circuit.lp in our LibrePCB version-2 project.
  D1 replaces U1 at (10, 10) on top, turned 90. The value is LED yellow.
  We keep the original pads, GND, and OUT. Neither project gives D1 a supply.
- outline.json uses the EasyEDA Standard outline records in docs/easyeda/plan.md.
  The rectangle is 100 by 50 file units (25.4 by 12.7), with no parts.
