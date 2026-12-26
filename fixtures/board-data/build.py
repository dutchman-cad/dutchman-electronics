#!/usr/bin/env python3
"""Writes the board data test boards from the tables below.

Original test boards made for Dutchman Electronics. Released under CC0 1.0 (public domain):
https://creativecommons.org/publicdomain/zero/1.0/

The KiCad boards use the tokens of KiCad's published file format. The Eagle boards use only
elements and attributes that our own Fusion boards save (crates/eagle-brd/tests/boards/fusion).

Run from the repository root: python3 fixtures/board-data/build.py
"""
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / 'crates/dutchman-electronics/tests/boards/board-data'

# Pads of a two-pad 0603 part: 1.6 mm apart, 0.9 x 0.95 mm.
CHIP = [(-0.8, 0.0), (0.8, 0.0)]
THREE = [(-1.3, 0.0), (0.0, 0.0), (1.3, 0.0)]
FOUR = [(-2.4, 1.6), (-2.4, -1.6), (2.4, -1.6), (2.4, 1.6)]


def part(ref, footprint, value, x, y, pads, side='F'):
    """pads: (number, net, pin name)."""
    return (ref, footprint, value, x, y, pads, side)


def chip_led(ref, value, x, y, cathode, anode, side='F', names=('K', 'A')):
    return part(ref, 'LED_SMD:LED_0603_1608Metric', value, x, y,
                [('1', cathode, names[0]), ('2', anode, names[1])], side)


def resistor(ref, value, x, y, a, b):
    return part(ref, 'Resistor_SMD:R_0603_1608Metric', value, x, y, [('1', a, ''), ('2', b, '')])


LIT = [
    chip_led('D1', 'RED', 110, 110, '/LED1', 'N1'),
    resistor('R1', '330', 114, 110, 'N1', '+3V3'),
    chip_led('D2', 'GRN', 110, 114, 'GND', 'N2'),
    resistor('R2', '1k', 114, 114, 'N2', '/LED2'),
    chip_led('D3', 'LED', 110, 118, 'GND', 'N3'),
    resistor('R3', '4k7', 114, 118, 'N3', '+5V'),
    chip_led('D4', 'BLUE', 110, 122, 'N4K', 'N4A'),
    resistor('R4', '220', 114, 122, 'N4A', '+5V'),
    part('Q1', 'Package_TO_SOT_SMD:SOT-23', 'NPN', 118, 122,
         [('1', 'BASE', 'B'), ('2', 'GND', 'E'), ('3', 'N4K', 'C')]),
    resistor('R5', '1k', 122, 122, 'BASE', '/CTRL'),
    resistor('R6', '10k', 126, 122, 'BASE', 'GND'),
    # No pin names: which pad is the anode is not proven.
    chip_led('D5', 'RED', 110, 126, 'GND', 'N5', names=('', '')),
    resistor('R7', '330', 114, 126, 'N5', '+3V3'),
    # No color anywhere.
    chip_led('D6', 'D6', 110, 130, '/LED6', '+3V3'),
    part('D7', 'LED_SMD:LED_Bicolor', 'RED/GREEN', 140, 110,
         [('1', 'N7R', 'R'), ('2', '+3V3', 'A'), ('3', 'N7G', 'G')]),
    resistor('R8', '330', 144, 110, 'N7R', '/R'),
    resistor('R9', '470', 144, 112, 'N7G', '/G'),
    chip_led('D8', 'YELLOW', 140, 118, '/LED8', 'N8', side='B'),
    resistor('R10', '330', 144, 118, 'N8', '+3V3'),
    # Resistors in a ring at the anode: the walk has to end.
    chip_led('D9', 'RED', 140, 122, 'GND', 'N9'),
    resistor('R11', '100', 144, 122, 'N9', 'L1'),
    resistor('R12', '100', 148, 122, 'L1', 'L2'),
    resistor('R13', '100', 152, 122, 'L2', 'N9'),
    # A diode that is no LED.
    part('D10', 'Diode_SMD:D_0603_1608Metric', '1N4148', 140, 126,
         [('1', '/LED1', 'K'), ('2', 'GND', 'A')]),
    # An addressable chain; the second part comes first in the file.
    part('U3', 'LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm', 'WS2812B', 150, 132,
         [('1', '+5V', 'VDD'), ('2', '', 'DOUT'), ('3', 'GND', 'VSS'), ('4', 'CHAIN', 'DIN')]),
    part('U2', 'LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm', 'WS2812B', 140, 132,
         [('1', '+5V', 'VDD'), ('2', 'CHAIN', 'DOUT'), ('3', 'GND', 'VSS'), ('4', '/DATA', 'DIN')]),
    part('U1', 'Package_SO:SOIC-8_3.9x4.9mm_P1.27mm', 'MCU', 125, 134,
         [('1', '/LED1', ''), ('2', '/LED2', ''), ('3', '/CTRL', ''), ('4', '/LED6', ''),
          ('5', '/R', ''), ('6', '/G', ''), ('7', '/LED8', ''), ('8', '/DATA', '')]),
]

NO_LEDS = [
    part('D1', 'Diode_SMD:D_0603_1608Metric', '1N4148', 110, 110,
         [('1', 'GND', 'K'), ('2', 'N1', 'A')]),
    resistor('R1', '330', 114, 110, 'N1', '+3V3'),
]


# A board without pin names or resistor values, and the schematic that has them.
SCH_LIT = [
    chip_led('D1', 'LED', 110, 110, '/SIG', 'N1', names=('', '')),
    resistor('R1', '', 114, 110, 'N1', 'MAIN'),
    part('U1', 'Package_SO:SOIC-8_3.9x4.9mm_P1.27mm', 'MCU', 125, 110, [('1', '/SIG', '')]),
]
# Reference: (symbol, value, x, extra fields, {pin number: net}). Every part sits at y = 25.4.
SCH_SYMBOLS = {
    'D1': ('LED', 'LED', 25.4, [('Color', 'Green')], {'1': 'SIG', '2': 'N1'}),
    'R1': ('R', '330', 50.8, [], {'1': 'N1', '2': None}),
}


def kicad_schematic():
    root = '00000001-0000-4000-8000-000000000001'
    font = '(effects (font (size 1.27 1.27)))'
    count = [1]

    def uuid():
        count[0] += 1
        return f'00000001-0000-4000-8000-{count[0]:012d}'

    def fields(reference, value, x, y, extra=()):
        return ' '.join(
            f'(property "{name}" "{text}" (at {x} {y} 0) {font})'
            for name, text in [('Reference', reference), ('Value', value), ('Footprint', ''),
                               ('Datasheet', ''), ('Description', ''), *extra])

    def library(name, reference, pins, power=''):
        drawn = ' '.join(
            f'(pin {kind} line (at 0 {y} {turn}) (length 1.27) (name "{pin}" {font})'
            f' (number "{number}" {font}))'
            for number, pin, kind, y, turn in pins)
        return (f'(symbol "test:{name}" {power} (exclude_from_sim no) (in_bom yes)'
                f' (on_board yes) {fields(reference, name, 0, 0)} (symbol "{name}_1_1" {drawn}))')

    def placed(symbol, reference, value, x, y, extra=()):
        return (f'(symbol (lib_id "test:{symbol}") (at {x} {y} 0) (unit 1) (body_style 1)'
                f' (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no) (uuid "{uuid()}")'
                f' {fields(reference, value, x, y, extra)} (instances (project "kicad-sch"'
                f' (path "/{root}" (reference "{reference}") (unit 1)))))')

    two = [('1', '', 'passive', 3.81, 270), ('2', '', 'passive', -3.81, 90)]
    led = [('1', 'K', 'passive', 3.81, 270), ('2', 'A', 'passive', -3.81, 90)]
    out = ['(kicad_sch (version 20260306) (generator "dutchman_test")'
           f' (generator_version "10.0") (uuid "{root}") (paper "A4")',
           '(lib_symbols',
           library('LED', 'D', led),
           library('R', 'R', two),
           library('MAIN', '#PWR', [('1', '', 'power_in', 0, 90)], '(power global)'),
           ')']
    for reference, (symbol, value, x, extra, pins) in SCH_SYMBOLS.items():
        out.append(placed(symbol, reference, value, x, 25.4, extra))
        for number, net in pins.items():
            y = 21.59 if number == '1' else 29.21
            if net is None:
                out.append(placed('MAIN', '#PWR01', 'MAIN', x, y))
            else:
                out.append(f'(global_label "{net}" (shape input) (at {x} {y} 0) {font}'
                           f' (uuid "{uuid()}"))')
    out.append('(sheet_instances (path "/" (page "1"))))')
    return '\n'.join(out) + '\n'


def kicad(parts):
    out = ['(kicad_pcb', '\t(version 20260206)', '\t(generator "pcbnew")',
           '\t(generator_version "10.0")', '\t(general (thickness 1.6))', '\t(paper "A4")',
           '\t(layers', '\t\t(0 "F.Cu" signal)', '\t\t(2 "B.Cu" signal)',
           '\t\t(1 "F.Mask" user)', '\t\t(3 "B.Mask" user)',
           '\t\t(5 "F.SilkS" user "F.Silkscreen")', '\t\t(7 "B.SilkS" user "B.Silkscreen")',
           '\t\t(25 "Edge.Cuts" user)', '\t)']
    for ref, footprint, value, x, y, pads, side in parts:
        places = {2: CHIP, 3: THREE, 4: FOUR}.get(len(pads))
        if places is None:
            places = [(-2.7 if i < 4 else 2.7, 1.905 - (i % 4) * 1.27) for i in range(len(pads))]
        out += [f'\t(footprint "{footprint}"', f'\t\t(layer "{side}.Cu")', f'\t\t(at {x} {y})',
                f'\t\t(property "Reference" "{ref}" (at 0 0 0) (layer "{side}.SilkS") (hide yes))',
                f'\t\t(property "Value" "{value}" (at 0 0 0) (layer "{side}.SilkS") (hide yes))']
        if ref == 'D1' and len(parts) > 2:
            out.append(f'\t\t(fp_text user "PWR" (at 0 -1.5 0) (layer "{side}.SilkS")'
                       ' (effects (font (size 1 1) (thickness 0.15))))')
        for (number, net, name), (px, py) in zip(pads, places):
            size = '1.2 1.2' if len(pads) == 4 else '0.9 0.95' if len(pads) < 4 else '1.5 0.6'
            line = (f'\t\t(pad "{number}" smd rect (at {px} {py}) (size {size})'
                    f' (layers "{side}.Cu" "{side}.Mask" "{side}.Paste")')
            if net:
                line += f' (net "{net}")'
            if name:
                line += f' (pinfunction "{name}_{number}") (pintype "passive")'
            out.append(line + ')')
        out.append('\t)')
    out += ['\t(gr_rect (start 100 100) (end 160 140) (stroke (width 0.05) (type solid))'
            ' (fill no) (layer "Edge.Cuts"))', ')']
    return '\n'.join(out) + '\n'


# Eagle: the package's pad names, and each element's (name, package, value, x, y, rot).
PACKAGES = {
    'CHIPLED_0603': [('A', -0.8), ('C', 0.8)],
    'LED0603': [('1', -0.8), ('2', 0.8)],
    'R0603': [('1', -0.8), ('2', 0.8)],
    'SOT23': [('1', -1.3), ('2', 0.0), ('3', 1.3)],
    'CONN4': [('1', -3.0), ('2', -1.0), ('3', 1.0), ('4', 3.0)],
}
EAGLE_PARTS = [
    ('D1', 'CHIPLED_0603', 'RED', 10, 10, 'R0'),
    ('R1', 'R0603', '330', 14, 10, 'R0'),
    ('D2', 'CHIPLED_0603', 'GREEN', 10, 14, 'R0'),
    ('R2', 'R0603', '1k', 14, 14, 'R0'),
    ('D3', 'CHIPLED_0603', '', 10, 18, 'MR0'),
    ('D4', 'LED0603', 'RED', 10, 22, 'R90'),
    ('R4', 'R0603', '220', 14, 22, 'R0'),
    ('J1', 'CONN4', '', 30, 10, 'R0'),
]
EAGLE_NETS = {
    'GND': [('D2', 'C'), ('D3', 'C'), ('D4', '2'), ('J1', '4')],
    '+3V3': [('R1', '2'), ('D3', 'A'), ('R4', '2')],
    'LED1': [('D1', 'C'), ('J1', '1')],
    'LED2': [('R2', '2'), ('J1', '2')],
    'N1': [('D1', 'A'), ('R1', '1')],
    'N2': [('D2', 'A'), ('R2', '1')],
    'N4': [('D4', '1'), ('R4', '1')],
}


def eagle_board(parts, nets):
    out = ['<?xml version="1.0" encoding="utf-8"?>', '<!DOCTYPE eagle SYSTEM "eagle.dtd">',
           '<eagle version="9.7.0">', '<drawing>', '<layers>']
    for number, name in [(1, 'Top'), (16, 'Bottom'), (20, 'Dimension'), (21, 'tPlace')]:
        out.append(f'<layer number="{number}" name="{name}" color="4" fill="1" visible="yes"'
                   ' active="yes"/>')
    out += ['</layers>', '<board>', '<plain>']
    corners = [(0, 0), (40, 0), (40, 30), (0, 30)]
    for (x1, y1), (x2, y2) in zip(corners, corners[1:] + corners[:1]):
        out.append(f'<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="0" layer="20"/>')
    out += ['</plain>', '<libraries>', '<library name="parts">', '<packages>']
    for name, pads in PACKAGES.items():
        out.append(f'<package name="{name}">')
        out += [f'<smd name="{pad}" x="{x}" y="0" dx="0.9" dy="0.95" layer="1"/>'
                for pad, x in pads]
        out.append('</package>')
    out += ['</packages>', '</library>', '</libraries>', '<elements>']
    for name, package, value, x, y, rot in parts:
        out.append(f'<element name="{name}" library="parts" package="{package}" value="{value}"'
                   f' x="{x}" y="{y}" rot="{rot}"/>')
    out += ['</elements>', '<signals>']
    for net, pads in nets.items():
        out.append(f'<signal name="{net}">')
        out += [f'<contactref element="{element}" pad="{pad}"/>' for element, pad in pads]
        out.append('</signal>')
    out += ['</signals>', '</board>', '</drawing>', '</eagle>']
    return '\n'.join(out) + '\n'


# A board whose pads are numbers, with the schematic that names them. The values and the
# resistors' places are on the board; the pin names and D2's color only in the schematic.
SCH_PARTS = [
    ('D1', 'LED0603', 'RED', 10, 10, 'R0'),
    ('D2', 'LED0603', '', 10, 14, 'R0'),
    ('R1', 'R0603', '330', 14, 10, 'R0'),
    ('R2', 'R0603', '1k', 14, 14, 'R0'),
    ('Q1', 'SOT23', 'NPN', 20, 10, 'R0'),
    ('J1', 'CONN4', '', 30, 10, 'R0'),
]
SCH_NETS = {
    '+3V3': [('R1', '1')],
    'GND': [('Q1', '2'), ('D2', '1')],
    'CTRL': [('J1', '1')],
    'LED2': [('J1', '2'), ('D2', '2')],
    'N1': [('R1', '2'), ('D1', '2')],
    'N2': [('D1', '1'), ('Q1', '3')],
    'BASE': [('Q1', '1'), ('R2', '1')],
    'J': [('J1', '3')],
}
SCH_NETS['CTRL'].append(('R2', '2'))
# Device set: (symbol, package, [(pin, pad)]).
DEVICES = {
    'LED': ('LED', 'LED0603', [('A', '2'), ('C', '1')]),
    'LED-GREEN': ('LED', 'LED0603', [('A', '2'), ('C', '1')]),
    'RES': ('R', 'R0603', [('1', '1'), ('2', '2')]),
    'NPN': ('NPN', 'SOT23', [('B', '1'), ('E', '2'), ('C', '3')]),
    'CONN': ('CONN4', 'CONN4', [('1', '1'), ('2', '2'), ('3', '3'), ('4', '4')]),
}
SCH_DEVICES = {'D1': 'LED', 'D2': 'LED-GREEN', 'R1': 'RES', 'R2': 'RES', 'Q1': 'NPN',
               'J1': 'CONN'}


def eagle_schematic():
    out = ['<?xml version="1.0" encoding="utf-8"?>', '<!DOCTYPE eagle SYSTEM "eagle.dtd">',
           '<eagle version="9.7.0">', '<drawing>', '<schematic>', '<libraries>',
           '<library name="parts">', '<symbols>']
    symbols = {symbol: [pin for pin, _ in connects]
               for symbol, _, connects in DEVICES.values()}
    for name, pins in symbols.items():
        out.append(f'<symbol name="{name}">')
        out += [f'<pin name="{pin}" x="0" y="{2.54 * i}" length="short" direction="pas"/>'
                for i, pin in enumerate(pins)]
        out.append('</symbol>')
    out += ['</symbols>', '<devicesets>']
    for name, (symbol, package, connects) in DEVICES.items():
        out += [f'<deviceset name="{name}">', '<gates>',
                f'<gate name="G$1" symbol="{symbol}" x="0" y="0"/>', '</gates>', '<devices>',
                f'<device name="" package="{package}">', '<connects>']
        out += [f'<connect gate="G$1" pin="{pin}" pad="{pad}"/>' for pin, pad in connects]
        out += ['</connects>', '</device>', '</devices>', '</deviceset>']
    out += ['</devicesets>', '</library>', '</libraries>', '<parts>']
    for name, _, value, _, _, _ in SCH_PARTS:
        out.append(f'<part name="{name}" library="parts" deviceset="{SCH_DEVICES[name]}"'
                   f' device="" value="{value}"/>')
    out += ['</parts>', '<sheets>', '<sheet>', '</sheet>', '</sheets>', '</schematic>',
            '</drawing>', '</eagle>']
    return '\n'.join(out) + '\n'


if __name__ == '__main__':
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / 'leds.kicad_pcb').write_text(kicad(LIT), encoding='utf-8')
    (OUT / 'kicad-sch.kicad_pcb').write_text(kicad(SCH_LIT), encoding='utf-8')
    (OUT / 'kicad-sch.kicad_sch').write_text(kicad_schematic(), encoding='utf-8')
    (OUT / 'no-leds.kicad_pcb').write_text(kicad(NO_LEDS), encoding='utf-8')
    (OUT / 'eagle-leds.brd').write_text(eagle_board(EAGLE_PARTS, EAGLE_NETS), encoding='utf-8')
    (OUT / 'eagle-sch.brd').write_text(eagle_board(SCH_PARTS, SCH_NETS), encoding='utf-8')
    (OUT / 'eagle-sch.sch').write_text(eagle_schematic(), encoding='utf-8')
