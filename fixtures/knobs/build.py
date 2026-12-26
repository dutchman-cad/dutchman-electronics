#!/usr/bin/env python3
"""Writes the test boards with encoders, switches, relays, and buzzers from the tables below.

Original test boards made for Dutchman Electronics. Released under CC0 1.0 (public domain):
https://creativecommons.org/publicdomain/zero/1.0/

The files use only tokens, elements, and attributes that our other test boards have
(fixtures/board-data/build.py). The answers are in the README.txt beside the boards.

Run from the repository root: python3 fixtures/knobs/build.py
"""
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / 'crates/dutchman-electronics/tests/boards/knobs'

ENCODER = [(-3, -2), (-3, 2), (-3, 0), (5, -1), (5, 1)]
# 1 to 4 down the left side, and 5 to 8 back up the right one.
DIP = [(-3.5, 1.27 * (2 * i - 3)) for i in range(4)]
DIP += [(3.5, y) for _, y in reversed(DIP)]
PAIR = [(-2, 0), (2, 0)]
ROW = [(-2, 0), (0, 0), (2, 0)]
CHIP = [(-0.8, 0), (0.8, 0)]


def grid(count):
    """Two columns, for parts whose pads need no meaning."""
    return [(-2.7 if i % 2 else 2.7, 1.5 * (i // 2)) for i in range(count)]


def named(names, nets, functions=None):
    """Pads with a number, a net, and the pin function that the board stores."""
    functions = functions or [''] * len(names)
    return list(zip(names, nets, functions))


NUMBERS = [str(i) for i in range(1, 17)]

# (reference, footprint, value, x, y, turn, side, places, pads, fields). Y counts down.
KICAD = [
    ('ENC1', 'Rotary_Encoder:RotaryEncoder_Switch_Vertical', 'EC11', 112, 112, 90, 'F', ENCODER,
     named(['A', 'B', 'C', 'S1', 'S2'], ['ENC_A', 'ENC_B', 'GND', 'KNOB', 'GND']),
     [('Detents', '24'), ('Description', 'Knob with 12 pulses per turn')]),
    ('ENC2', 'Mechanical:Knob_3Pin', 'EC12', 112, 130, 0, 'B', ROW,
     named(NUMBERS, ['ENC2_A', 'GND', 'ENC2_B']), []),
    ('SW1', 'Button_Switch_SMD:SW_DIP_SPSTx04_Slide', 'ADDRESS', 130, 112, 30, 'F', DIP,
     named(NUMBERS, ['AD0', 'AD1', 'AD2', 'AD3', 'GND', 'GND', 'GND', 'GND']), []),
    ('SW2', 'Button_Switch_SMD:SW_Slide_SPDT', 'POWER', 130, 125, 0, 'F', ROW,
     named(NUMBERS, ['', 'VOUT', 'VBATT'], ['NC', 'COM', 'NO']), []),
    ('SW3', 'Switch:SW_Toggle_SPST', 'MODE', 130, 132, 0, 'F', PAIR,
     named(NUMBERS, ['MODE', 'GND']), []),
    ('SW4', 'Switch:Rotary_Switch_SP3T', 'RANGE', 130, 139, 0, 'F', grid(4),
     named(['COM', '1', '2', '3'], ['GND', 'P1', 'P2', 'P3']), []),
    ('K1', 'Module:Five_Pins', 'G5', 145, 112, 0, 'F', grid(5),
     named(NUMBERS, ['+5V', 'COIL_N', 'LINE', 'LOAD', '']), []),
    # An active buzzer that a transistor switches, with its diode.
    ('BZ1', 'Buzzer_Beeper:Buzzer_12x9.5', 'Active buzzer', 145, 128, 0, 'F', PAIR,
     named(NUMBERS, ['+5V', 'BZ_N'], ['+', '-']), []),
    ('D1', 'Diode_SMD:D_0603', '1N4148', 145, 131, 0, 'F', CHIP,
     named(NUMBERS, ['+5V', 'BZ_N'], ['K', 'A']), []),
    ('Q1', 'Package_TO_SOT_SMD:SOT-23', 'NPN', 152, 128, 0, 'F', ROW,
     named(NUMBERS, ['BASE', 'GND', 'BZ_N'], ['B', 'E', 'C']), []),
    ('R1', 'Resistor_SMD:R_0603', '1k', 152, 132, 0, 'F', CHIP,
     named(NUMBERS, ['BASE', 'BEEP']), []),
    # No pin names: the circuit alone says what switches these two.
    ('LS1', 'Audio:Speaker_20mm', '8 ohm', 145, 138, 0, 'B', PAIR,
     named(NUMBERS, ['GND', 'SPK']), []),
    ('BZ2', 'Buzzer_Beeper:Sounder', 'TONE', 145, 143, 0, 'F', PAIR,
     named(NUMBERS, ['BZ2_N', '+5V']), []),
    # Near misses.
    ('J1', 'Connector_JST:JST_XH_1x03', 'Relay', 165, 112, 0, 'F', ROW,
     named(NUMBERS, ['LINE', 'LOAD', 'GND']), []),
    ('U2', 'Package_DIP:DIP-8_W7.62mm', 'Switch regulator', 165, 118, 0, 'F', grid(8),
     named(NUMBERS, ['+5V', 'GND', '', '', '', '', '', '']), []),
    ('U3', 'Package_SO:SOIC-8', 'Rotary encoder', 165, 126, 0, 'F', grid(8),
     named(NUMBERS, ['+5V', 'GND', '', '', '', '', '', '']), []),
    ('RL3', 'Module:Pair', 'G6', 165, 133, 0, 'F', PAIR, named(NUMBERS, ['P1', 'P2']), []),
    ('SW5', 'Module:Pair', 'START', 165, 136, 0, 'F', PAIR, named(NUMBERS, ['P1', 'P2']), []),
    ('SW6', 'Button_Switch_SMD:SW_Push', 'RESET', 165, 139, 0, 'F', PAIR,
     named(NUMBERS, ['P3', 'GND']), []),
    ('U1', 'Package_SO:SOIC-16', 'MCU', 175, 112, 0, 'F', grid(16),
     named(NUMBERS, ['ENC_A', 'ENC_B', 'KNOB', 'ENC2_A', 'ENC2_B', 'AD0', 'AD1', 'AD2', 'AD3',
                     'MODE', 'BEEP', 'SPK', 'BZ2_N', 'P1', 'P2', 'P3']), []),
]

# Reference: (symbol, value, x, fields, [(pin number, pin name, net)]).
KICAD_SYMBOLS = {
    'ENC2': ('Rotary_Encoder', 'EC12', 25.4, [('Turns', '30 detents, 15 pulses/turn')],
             [('1', 'A', 'ENC2_A'), ('2', 'C', 'GND'), ('3', 'B', 'ENC2_B')]),
    'K1': ('Relay_SPDT', 'G5', 50.8, [],
           [('1', 'COIL+', '+5V'), ('2', 'COIL-', 'COIL_N'), ('3', 'COM', 'LINE'),
            ('4', 'NO', 'LOAD'), ('5', 'NC', 'IDLE')]),
}


def kicad():
    out = ['(kicad_pcb', '\t(version 20260206)', '\t(generator "pcbnew")',
           '\t(generator_version "10.0")', '\t(general (thickness 1.6))', '\t(paper "A4")',
           '\t(layers', '\t\t(0 "F.Cu" signal)', '\t\t(2 "B.Cu" signal)',
           '\t\t(1 "F.Mask" user)', '\t\t(3 "B.Mask" user)',
           '\t\t(5 "F.SilkS" user "F.Silkscreen")', '\t\t(7 "B.SilkS" user "B.Silkscreen")',
           '\t\t(25 "Edge.Cuts" user)', '\t)']
    for ref, footprint, value, x, y, turn, side, places, pads, fields in KICAD:
        out += [f'\t(footprint "{footprint}"', f'\t\t(layer "{side}.Cu")',
                f'\t\t(at {x} {y} {turn})']
        for name, text in [('Reference', ref), ('Value', value), *fields]:
            out.append(f'\t\t(property "{name}" "{text}" (at 0 0 0) (layer "{side}.SilkS")'
                       ' (hide yes))')
        for (number, net, function), (px, py) in zip(pads, places):
            line = (f'\t\t(pad "{number}" smd rect (at {px} {round(py, 3)} {turn}) (size 0.8 0.8)'
                    f' (layers "{side}.Cu" "{side}.Mask")')
            line += f' (net "{net}")' if net else ''
            line += f' (pinfunction "{function}") (pintype "passive")' if function else ''
            out.append(line + ')')
        out.append('\t)')
    out += ['\t(gr_rect (start 100 100) (end 185 150) (stroke (width 0.05) (type solid))'
            ' (fill no) (layer "Edge.Cuts"))', ')']
    return '\n'.join(out) + '\n'


def kicad_schematic():
    root = '00000002-0000-4000-8000-000000000001'
    font = '(effects (font (size 1.27 1.27)))'
    count = [1]

    def uuid():
        count[0] += 1
        return f'00000002-0000-4000-8000-{count[0]:012d}'

    def fields(reference, value, x, y, extra=()):
        return ' '.join(
            f'(property "{name}" "{text}" (at {x} {y} 0) {font})'
            for name, text in [('Reference', reference), ('Value', value), ('Footprint', ''),
                               ('Datasheet', ''), ('Description', ''), *extra])

    out = ['(kicad_sch (version 20260306) (generator "dutchman_test")'
           f' (generator_version "10.0") (uuid "{root}") (paper "A4")', '(lib_symbols']
    for reference, (symbol, _, _, _, pins) in KICAD_SYMBOLS.items():
        drawn = ' '.join(
            f'(pin passive line (at 0 {round(-2.54 * i, 2)} 0) (length 1.27) (name "{name}" {font})'
            f' (number "{number}" {font}))' for i, (number, name, _) in enumerate(pins))
        letters = reference.rstrip('0123456789')
        out.append(f'(symbol "test:{symbol}" (exclude_from_sim no) (in_bom yes) (on_board yes)'
                   f' {fields(letters, symbol, 0, 0)} (symbol "{symbol}_1_1" {drawn}))')
    out.append(')')
    for reference, (symbol, value, x, extra, pins) in KICAD_SYMBOLS.items():
        out.append(f'(symbol (lib_id "test:{symbol}") (at {x} 25.4 0) (unit 1) (body_style 1)'
                   ' (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)'
                   f' (uuid "{uuid()}") {fields(reference, value, x, 25.4, extra)}'
                   f' (instances (project "knobs" (path "/{root}" (reference "{reference}")'
                   ' (unit 1)))))')
        for i, (_, _, net) in enumerate(pins):
            y = round(25.4 + 2.54 * i, 2)
            out.append(f'(global_label "{net}" (shape input) (at {x} {y} 0) {font}'
                       f' (uuid "{uuid()}"))')
    out.append('(sheet_instances (path "/" (page "1"))))')
    return '\n'.join(out) + '\n'


# Eagle: each package's pads. Y counts up.
PACKAGES = {
    'ROTARY-ENCODER': list(zip(['A', 'B', 'C', 'S1', 'S2'], ENCODER)),
    'EIGHT': [(n, (x, -y)) for n, (x, y) in zip(NUMBERS, DIP)],
    'BLOCK': list(zip(NUMBERS, grid(8))),
    'TOGGLE': list(zip(['NC', 'COM', 'NO'], ROW)),
    'BUZZER': list(zip(['+', '-'], PAIR)),
    'RELAY-CONNECTOR': list(zip(NUMBERS, grid(6))),
    'DIP8': list(zip(NUMBERS, grid(8))),
}
EAGLE_PARTS = [
    ('ENC1', 'ROTARY-ENCODER', 'EC11 20 detents', 10, 10, 'MR90'),
    ('S1', 'EIGHT', 'ADDRESS', 25, 10, 'R90'),
    ('K1', 'BLOCK', 'TWO', 40, 8, 'R0'),
    ('S2', 'TOGGLE', 'POWER', 10, 25, 'R0'),
    ('SG1', 'BUZZER', 'Passive', 25, 25, 'R0'),
    ('J1', 'RELAY-CONNECTOR', 'IO', 40, 22, 'R0'),
    ('IC1', 'DIP8', 'SWITCH-REG', 50, 22, 'R0'),
]
EAGLE_NETS = {
    'GND': [('ENC1', 'C'), ('ENC1', 'S2'), ('S1', '5'), ('S1', '6'), ('S1', '7'), ('S1', '8'),
            ('SG1', '-'), ('J1', '6')],
    'TURN_A': [('ENC1', 'A'), ('J1', '1')],
    'TURN_B': [('ENC1', 'B'), ('J1', '2')],
    'PRESS': [('ENC1', 'S1'), ('J1', '3')],
    'TONE': [('SG1', '+'), ('J1', '4')],
    'DRIVE': [('K1', '1'), ('J1', '5')],
    'VCC': [('K1', '2'), ('S2', 'NO'), ('IC1', '1')],
    'OUT': [('S2', 'COM'), ('K1', '3')],
}
# Device set: (symbol, package, [(pin, pad)]).
DEVICES = {
    'DIP-SWITCH': ('SWITCHES', 'EIGHT', [(f'P{n}', n) for n in NUMBERS[:8]]),
    'TWO-POLES': ('RELAY', 'BLOCK',
                  [('COIL1', '1'), ('COIL2', '2'), ('COM1', '3'), ('NO1', '4'), ('NC1', '5'),
                   ('COM2', '6'), ('NO2', '7'), ('NC2', '8')]),
}
SCH_DEVICES = {'S1': ('DIP-SWITCH', 'ADDRESS'), 'K1': ('TWO-POLES', 'TWO')}
HEAD = ['<?xml version="1.0" encoding="utf-8"?>', '<!DOCTYPE eagle SYSTEM "eagle.dtd">',
        '<eagle version="9.7.0">', '<drawing>']


def eagle_board():
    out = [*HEAD, '<layers>']
    for number, name in [(1, 'Top'), (16, 'Bottom'), (20, 'Dimension'), (21, 'tPlace')]:
        out.append(f'<layer number="{number}" name="{name}" color="4" fill="1" visible="yes"'
                   ' active="yes"/>')
    out += ['</layers>', '<board>', '<plain>']
    corners = [(0, 0), (60, 0), (60, 35), (0, 35)]
    for (x1, y1), (x2, y2) in zip(corners, corners[1:] + corners[:1]):
        out.append(f'<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="0" layer="20"/>')
    out += ['</plain>', '<libraries>', '<library name="parts">', '<packages>']
    for name, pads in PACKAGES.items():
        out.append(f'<package name="{name}">')
        out += [f'<smd name="{pad}" x="{x}" y="{round(y, 3)}" dx="0.8" dy="0.8" layer="1"/>'
                for pad, (x, y) in pads]
        out.append('</package>')
    out += ['</packages>', '</library>', '</libraries>', '<elements>']
    for name, package, value, x, y, rot in EAGLE_PARTS:
        out.append(f'<element name="{name}" library="parts" package="{package}" value="{value}"'
                   f' x="{x}" y="{y}" rot="{rot}"/>')
    out += ['</elements>', '<signals>']
    for net, pads in EAGLE_NETS.items():
        out.append(f'<signal name="{net}">')
        out += [f'<contactref element="{element}" pad="{pad}"/>' for element, pad in pads]
        out.append('</signal>')
    out += ['</signals>', '</board>', '</drawing>', '</eagle>']
    return '\n'.join(out) + '\n'


def eagle_schematic():
    out = [*HEAD, '<schematic>', '<libraries>', '<library name="parts">', '<symbols>']
    for symbol, _, connects in DEVICES.values():
        out.append(f'<symbol name="{symbol}">')
        out += [f'<pin name="{pin}" x="0" y="{round(2.54 * i, 2)}" length="short" direction="pas"/>'
                for i, (pin, _) in enumerate(connects)]
        out.append('</symbol>')
    out += ['</symbols>', '<devicesets>']
    for name, (symbol, package, connects) in DEVICES.items():
        out += [f'<deviceset name="{name}">', '<gates>',
                f'<gate name="G$1" symbol="{symbol}" x="0" y="0"/>', '</gates>', '<devices>',
                f'<device name="" package="{package}">', '<connects>']
        out += [f'<connect gate="G$1" pin="{pin}" pad="{pad}"/>' for pin, pad in connects]
        out += ['</connects>', '</device>', '</devices>', '</deviceset>']
    out += ['</devicesets>', '</library>', '</libraries>', '<parts>']
    for name, (device, value) in SCH_DEVICES.items():
        out.append(f'<part name="{name}" library="parts" deviceset="{device}" device=""'
                   f' value="{value}"/>')
    out += ['</parts>', '<sheets>', '<sheet>', '</sheet>', '</sheets>', '</schematic>',
            '</drawing>', '</eagle>']
    return '\n'.join(out) + '\n'


if __name__ == '__main__':
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in [('knobs.kicad_pcb', kicad()), ('knobs.kicad_sch', kicad_schematic()),
                       ('knobs-eagle.brd', eagle_board()), ('knobs-eagle.sch', eagle_schematic())]:
        (OUT / name).write_text(text, encoding='utf-8')
