Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-shaped fixture files, using the syntax of our existing CC0 knobs fixtures.
We designed these parts and connections solely for tests. No imported board or library.
Rebuild: python3 fixtures/displays/build.py

KiCad header 20260206, generator version 10.0; schematic header 20260306.
Eagle XML version 9.7.0. No downloaded files, model files, or external entities.
KiCad outline: rectangle (100,100) to (185,150) mm; thickness 1.6 mm.
Eagle outline: (0,0), (85,0), (85,50), (0,50) mm; thickness is not stated.
KiCad copper layers 0 and 2; mask 1 and 3; silkscreen 5 and 7; edge 25.
Eagle layers 1 Top, 16 Bottom, 20 Dimension, and 21 tPlace.
All pads are square SMD pads 0.8 by 0.8 mm. With n pads, pad i (one-based) is at
local (2*(i-1)-n+1, 0) mm. Thus every pad row is centered on the part.
Pads are numbered consecutively from 1. No drills, tracks, vias, or 3D models.
KiCad y counts down; neutral y is negative. Eagle placement is (x-100,150-y).
The KiCad rotation below is the saved rotation. Eagle uses R for top and MR for
bottom, at the same saved angle; neutral bottom rotation is 180 minus that angle.
Bottom z is 0; top z is the board body top when its thickness is known.

Part table: reference, value, KiCad x/y mm, saved angle degrees, side.
Each following pin is number: function = net (empty means no net).
DS1: OLED 128x64 SSD1306 I2C; (112, 112); 90; top.
  1: GND = GND; 2: VCC = +5V; 3: SCL = CLOCK; 4: SDA = DATA
DS2: Character LCD 20x4 parallel; (125, 112); 0; bottom.
  1: RS = RS; 2: E = ENABLE; 3: D0 = DB0; 4: D1 = DB1
DS3: TFT graphic display 240x320 SPI capacitive touch; (140, 112); 0; top.
  1: SCK = SCLK; 2: MOSI = MOSI; 3: CS = SCREEN_CS; 4: RST = RESET; 5: DC = D_C; 6: LED+ = +5V; 7: LED- = GND; 8: T_SCL = TCLK; 9: T_SDA = TDATA
  Field Controller: ST7789.
  Field Touch controller: FT6206.
DS4: Panel; (160, 112); 0; top.
  1: 1 = GND; 2: 2 = +5V
DS5: Segment display 4 digits; (112, 125); 0; top.
  1: 1 = SEG_A; 2: 2 = SEG_B
M1: Stepper motor; (125, 125); 30; bottom.
  1: A+ = A_P; 2: A- = A_N; 3: B+ = B_P; 4: B- = B_N
M2: DC motor; (140, 125); 0; top.
  1: + = DRIVE; 2: - = GND
M3: Servo motor; (150, 125); 0; top.
  1: PWM = SERVO; 2: VCC = +5V; 3: GND = GND
HAP1: ERM vibration motor; (165, 125); 0; top.
  1: + = +5V; 2: - = HAP_N
HAP2: LRA haptic; (112, 138); 0; bottom.
  1: + = SHAKE; 2: - = GND
HAP3: Vibrator; (125, 138); 0; top.
  1: 1 = UNPROVEN1; 2: 2 = UNPROVEN2
Q1: NPN; (140, 138); 0; top.
  1: B = BASE; 2: E = GND; 3: C = HAP_N
R1: 1k; (150, 138); 0; top.
  1: 1 = BASE; 2: 2 = HAPTIC
D1: 1N4148; (155, 138); 0; top.
  1: K = +5V; 2: A = HAP_N
J1: Display motor connector; (165, 138); 0; top.
  1: 1 = CLOCK; 2: 2 = DATA
U2: Display controller SSD1306; (112, 145); 0; top.
  1: 1 = GND; 2: 2 = +5V
U3: Stepper motor driver; (125, 145); 0; top.
  1: 1 = GND; 2: 2 = +5V
ZZ1: Undisplayed motorized 128x64 20x4; (140, 145); 0; top.
  1: 1 = no net; 2: 2 = no net
U1: MCU; (165, 145); 0; top.
  1: 1 = HAPTIC; 2: 2 = SHAKE; 3: 3 = DRIVE; 4: 4 = SERVO

Proof and expected answers:
DS1 is graphic OLED, 128 by 64 pixels, SSD1306, and I2C. Clock is CLOCK; data is DATA.
No backlight, touch, character grid, or digits are stated.
DS2 is character LCD, 20 columns by 4 rows, and parallel. Pixel count is unknown.
DS3 is graphic TFT, 240 by 320 pixels, ST7789, and SPI. Clock SCLK, data MOSI,
select SCREEN_CS, reset RESET, and dc D_C. Backlight is one unknown-color channel,
always powered from +5V to GND. No series resistance is stated. Touch is capacitive,
FT6206, clock TCLK, and data TDATA; other touch roles are unknown.
DS4 is proved by its matching schematic symbol Graphic_epaper_display and its value
Graphic epaper display 200x100. It is graphic epaper, 200 by 100 pixels. The KiCad
Controller field in its schematic states EP42; Eagle has no stated controller.
schematic part is at (25.4,25.4) mm, with pins spaced 2.54 mm downward; its root UUID
ends in 000000000001. Eagle symbols use a 2.54 mm pin spacing upward. Schematic
pin functions map to board pad numbers by the explicit connects table. DS4 is absent
without the schematic. Its layout value Panel alone proves nothing.
DS5 is a segment display with 4 digits; technology and dimensions are unknown.
Every display window and active area is null: neither board states those areas.
M1 is stepper, winding nets A_P, A_N, B_P, and B_N. M2 is DC with DRIVE and GND.
M3 is servo with signal SERVO, power +5V, and ground GND.
HAP1 is ERM only, not a general motor. Its plus is +5V and minus HAP_N. The NPN Q1
with B/E/C pins, R1 of 1k ohms, and D1 with K/A pins drive it high from HAPTIC.
HAP2 is LRA, with plus SHAKE and minus GND, driven high from SHAKE.
HAP3 is unknown kind with no proven polarity or on level. All unproven roles are null.
J1 is only a connector, U2 only a display controller chip, and U3 only a motor driver.
ZZ1 has only near-miss words and bare sizes and belongs in none of the new lists.
Eagle pin functions come from the matching schematic; KiCad stores them in the pads.
With bodies disabled every body is null. DS1 center is (112,-112) in KiCad and (12,38)
in Eagle, turned 90 degrees on top. M1 center is (125,-125,0) in KiCad and (25,25,0)
in Eagle, on bottom, with neutral turns 30 and 150 degrees respectively.

Boundary tests derive variations from these tables: contradictory display technologies,
dimensions, buses, and motor kinds; duplicate references; missing schematic; 10001 motor
parts (only the first 10000 listed); 513 pins (only 512 listed); 257-byte nets (null);
and an overflowing dimension (null). Each omission or conflict receives a grouped note.
