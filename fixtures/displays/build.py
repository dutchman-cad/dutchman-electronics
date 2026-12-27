#!/usr/bin/env python3
"""Our CC0 display and motion fixtures, using only our existing knobs fixture syntax.

Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain):
https://creativecommons.org/publicdomain/zero/1.0/
Run from the repository root: python3 fixtures/displays/build.py
"""
import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location('knobs', ROOT / 'fixtures/knobs/build.py')
b = importlib.util.module_from_spec(spec)
spec.loader.exec_module(b)
OUT = ROOT / 'crates/dutchman-electronics/tests/boards/displays'
# Reference, value, x, y, turn, side, pin functions, nets, fields.
PARTS = [
    ('DS1', 'OLED 128x64 SSD1306 I2C', 112, 112, 90, 'F',
     ['GND', 'VCC', 'SCL', 'SDA'], ['GND', '+5V', 'CLOCK', 'DATA'], []),
    ('DS2', 'Character LCD 20x4 parallel', 125, 112, 0, 'B',
     ['RS', 'E', 'D0', 'D1'], ['RS', 'ENABLE', 'DB0', 'DB1'], []),
    ('DS3', 'TFT graphic display 240x320 SPI capacitive touch', 140, 112, 0, 'F',
     ['SCK', 'MOSI', 'CS', 'RST', 'DC', 'LED+', 'LED-', 'T_SCL', 'T_SDA'],
     ['SCLK', 'MOSI', 'SCREEN_CS', 'RESET', 'D_C', '+5V', 'GND', 'TCLK', 'TDATA'],
     [('Controller', 'ST7789'), ('Touch controller', 'FT6206')]),
    ('DS4', 'Panel', 160, 112, 0, 'F', ['1', '2'], ['GND', '+5V'], []),
    ('DS5', 'Segment display 4 digits', 112, 125, 0, 'F', ['1', '2'], ['SEG_A', 'SEG_B'], []),
    ('M1', 'Stepper motor', 125, 125, 30, 'B', ['A+', 'A-', 'B+', 'B-'],
     ['A_P', 'A_N', 'B_P', 'B_N'], []),
    ('M2', 'DC motor', 140, 125, 0, 'F', ['+', '-'], ['DRIVE', 'GND'], []),
    ('M3', 'Servo motor', 150, 125, 0, 'F', ['PWM', 'VCC', 'GND'],
     ['SERVO', '+5V', 'GND'], []),
    ('HAP1', 'ERM vibration motor', 165, 125, 0, 'F', ['+', '-'], ['+5V', 'HAP_N'], []),
    ('HAP2', 'LRA haptic', 112, 138, 0, 'B', ['+', '-'], ['SHAKE', 'GND'], []),
    ('HAP3', 'Vibrator', 125, 138, 0, 'F', ['1', '2'], ['UNPROVEN1', 'UNPROVEN2'], []),
    ('Q1', 'NPN', 140, 138, 0, 'F', ['B', 'E', 'C'], ['BASE', 'GND', 'HAP_N'], []),
    ('R1', '1k', 150, 138, 0, 'F', ['1', '2'], ['BASE', 'HAPTIC'], []),
    ('D1', '1N4148', 155, 138, 0, 'F', ['K', 'A'], ['+5V', 'HAP_N'], []),
    ('J1', 'Display motor connector', 165, 138, 0, 'F', ['1', '2'], ['CLOCK', 'DATA'], []),
    ('U2', 'Display controller SSD1306', 112, 145, 0, 'F', ['1', '2'], ['GND', '+5V'], []),
    ('U3', 'Stepper motor driver', 125, 145, 0, 'F', ['1', '2'], ['GND', '+5V'], []),
    ('ZZ1', 'Undisplayed motorized 128x64 20x4', 140, 145, 0, 'F', ['1', '2'], ['', ''], []),
    ('U1', 'MCU', 165, 145, 0, 'F', ['1', '2', '3', '4'], ['HAPTIC', 'SHAKE', 'DRIVE', 'SERVO'], []),
]


def places(count):
    return [(2 * i - count + 1, 0) for i in range(count)]


b.KICAD = [(ref, 'Test:Block_' + ref, val, x, y, turn, side, places(len(pins)),
            b.named([str(i + 1) for i in range(len(pins))], nets, pins), fields)
           for ref, val, x, y, turn, side, pins, nets, fields in PARTS]
b.KICAD_SYMBOLS = {
    'DS4': ('Graphic_epaper_display', 'Graphic epaper display 200x100', 25.4, [('Controller', 'EP42')],
            [('1', 'GND', 'GND'), ('2', 'VCC', '+5V')]),
}
b.PACKAGES = {'BLOCK-' + ref: list(zip([str(i + 1) for i in range(len(pins))], places(len(pins))))
              for ref, _, _, _, _, _, pins, _, _ in PARTS}
b.PACKAGES['HEADER-J1'] = b.PACKAGES.pop('BLOCK-J1')
b.EAGLE_PARTS = [(ref, ('HEADER-' if ref == 'J1' else 'BLOCK-') + ref, val,
                  x - 100, 150 - y, ('MR' if side == 'B' else 'R') + str(turn))
                 for ref, val, x, y, turn, side, _, _, _ in PARTS]
b.EAGLE_NETS = {}
for ref, _, _, _, _, _, pins, nets, _ in PARTS:
    for i, net in enumerate(nets):
        if net:
            b.EAGLE_NETS.setdefault(net, []).append((ref, str(i + 1)))
b.DEVICES = {ref: (('Graphic_epaper_display' if ref == 'DS4' else 'Part_' + ref),
                   ('HEADER-' if ref == 'J1' else 'BLOCK-') + ref,
                   [(pin, str(i + 1)) for i, pin in enumerate(pins)])
             for ref, _, _, _, _, _, pins, _, _ in PARTS}
b.SCH_DEVICES = {ref: (ref, ('Graphic epaper display 200x100' if ref == 'DS4' else val))
                 for ref, val, *_ in PARTS}


def eagle():
    text = b.eagle_board().replace('x2="60"', 'x2="85"').replace('x1="60"', 'x1="85"')
    text = text.replace('y2="35"', 'y2="50"').replace('y1="35"', 'y1="50"')
    # Board attributes already used by our board-data fixtures.
    for ref, _, _, _, _, _, _, _, fields in PARTS:
        if fields:
            lines = text.splitlines()
            for i, line in enumerate(lines):
                if line.startswith(f'<element name="{ref}" '):
                    lines[i] = line[:-2] + '>' + ''.join(
                        f'<attribute name="{k}" value="{v}"/>' for k, v in fields) + '</element>'
            text = '\n'.join(lines) + '\n'
    return text


if __name__ == '__main__':
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in [('displays.kicad_pcb', b.kicad()), ('displays.kicad_sch', b.kicad_schematic()),
                       ('displays-eagle.brd', eagle()), ('displays-eagle.sch', b.eagle_schematic())]:
        (OUT / name).write_text(text, encoding='utf-8')
