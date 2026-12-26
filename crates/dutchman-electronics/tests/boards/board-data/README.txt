Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Boards for the board data file (docs/board-data.md), written by fixtures/board-data/build.py,
which holds every part, value, pad, pin name, and net. All lengths are mm. Boards are 1.6 mm
thick. The KiCad boards' places are given as KiCad counts them, with Y down; in the board data
Y is up, so y = 110 in the file is y = -110. Each plain LED on the KiCad board has a 0603 body
0.45 mm high. With no stack-up in the file and both mask layers listed, the reader's default puts
the planes that parts stand on at z = 1.595 and z = -0.085, so the top of a lens is at z = 2.045
on the top face and z = -0.535 on the bottom face.

leds.kicad_pcb

| Ref | Color   | At (x, y)  | Expected |
|-----|---------|------------|----------|
| D1  | red     | 110, -110  | low on /LED1, rail +3V3, 330 ohm through R1; label PWR |
| D2  | green   | 110, -114  | high on /LED2, 1000 ohm through R2 |
| D3  | unknown | 110, -118  | always, rail +5V, 4700 ohm through R3 |
| D4  | blue    | 110, -122  | high on /CTRL, rail +5V, 220 ohm, through R4, Q1, R5 |
| D5  | red     | 110, -126  | unknown (no pin names), rail +3V3, 330 ohm |
| D6  | unknown | 110, -130  | low on /LED6, rail +3V3 |
| D7  | red, green | 140, -110 | red low on /R (330 ohm), green low on /G (470 ohm), rail +3V3 |
| D8  | yellow  | 140, -118  | bottom face; low on /LED8, rail +3V3, 330 ohm |
| D9  | red     | 140, -122  | unknown (a ring of resistors at the anode) |
| U2  | red, green, blue | 140, -132 | WS2812, first of the chain: in /DATA, out CHAIN |
| U3  | red, green, blue | 150, -132 | WS2812, second of the chain: in CHAIN |

D10 is a 1N4148 and not an LED.

no-leds.kicad_pcb: a 1N4148 and a resistor. No board data file.

eagle-leds.brd (Y up, pads named A and C where a package names them)

| Ref | Color   | At (x, y) | Expected |
|-----|---------|-----------|----------|
| D1  | red     | 10, 10    | low on LED1, rail +3V3, 330 ohm through R1 |
| D2  | green   | 10, 14    | high on LED2, 1000 ohm through R2 |
| D3  | unknown | 10, 18    | bottom face; always, rail +3V3, no resistor |
| D4  | red     | 10, 22    | unknown (pads 1 and 2), rail +3V3, 220 ohm through R4 |

The library names no LED; the package names (CHIPLED_0603, LED0603) do.

eagle-sch.brd with eagle-sch.sch (every pad is a number; the schematic names the pins)

| Ref | Color | At (x, y) | Expected |
|-----|-------|-----------|----------|
| D1  | red   | 10, 10    | high on CTRL, rail +3V3, 330 ohm, through R1, Q1, R2; from the schematic |
| D2  | green (the schematic's device set LED-GREEN) | 10, 14 | high on LED2, no resistor |

kicad-sch.kicad_pcb with kicad-sch.kicad_sch (the board has no pin names and no value for R1)

| Ref | Color | At (x, y)  | Expected |
|-----|-------|------------|----------|
| D1  | green (the schematic's Color field) | 110, -110 | low on /SIG, rail MAIN (a power symbol), 330 ohm through R1; from the schematic |
