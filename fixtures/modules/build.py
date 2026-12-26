#!/usr/bin/env python3
"""Writes our boards for sockets and plugs in the board data file (docs/board-data.md).

Run from the repository root: python3 fixtures/modules/build.py
README.txt beside the boards lists every number. Released under CC0 1.0 with them.
"""
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / 'crates/dutchman-electronics/tests/boards/modules'
NAMES = ['EN', 'MS1', 'MS2', 'MS3', 'RST', 'SLP', 'STEP', 'DIR',
         'VM', 'GND', '2B', '2A', '1A', '1B', 'VDD', 'GND2']
PITCH, BETWEEN = 2.54, 12.7


def place(k):
    """Position k seen looking down onto the socket: X to the right, Y up."""
    return (k // 8 * BETWEEN, -(k % 8) * PITCH)


def n(value):
    return f'{round(value, 4) + 0:g}'


def interface():
    rows = [f'    "{name}": {{"at": [{n(x)}, {n(y)}]}}'
            for name, (x, y) in zip(NAMES, map(place, range(16)))]
    return ('{\n  "interface": "GRID16",\n  "units": "mm",\n'
            '  "seen": "looking down onto the socket",\n  "positions": {\n'
            + ',\n'.join(rows) + '\n  }\n}\n')


def pad(number, x, y, net='', pin=''):
    """A pad at x, y in the file's footprint frame, where Y counts down."""
    net = f' (net "{net}")' if net else ''
    pin = f' (pinfunction "{pin}")' if pin else ''
    return (f'  (pad "{number}" thru_hole circle (at {n(x)} {n(y)}) (size 1.6 1.6) (drill 0.9)'
            f' (layers "*.Cu" "*.Mask"){net}{pin})')


def footprint(name, layer, at, reference, rows):
    head = (f' (footprint "Test:{name}" (layer "{layer}") (at {at})\n'
            f'  (property "Reference" "{reference}") (property "Value" "")')
    return '\n'.join([head, *rows]) + ')'


def kicad(thickness, corner, footprints):
    return f'''(kicad_pcb
	(version 20260206)
	(generator "pcbnew")
	(generator_version "10.0")
	(general (thickness {thickness}))
	(paper "A4")
	(layers
		(0 "F.Cu" signal)
		(2 "B.Cu" signal)
		(1 "F.Mask" user)
		(3 "B.Mask" user)
		(5 "F.SilkS" user "F.Silkscreen")
		(7 "B.SilkS" user "B.Silkscreen")
		(25 "Edge.Cuts" user)
	)
''' + '\n'.join(footprints) + f'''
 (gr_rect (start 100 100) (end {corner}) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))
)
'''


def row(nets):
    return [pad(i + 1, 0, i * PITCH, net) for i, net in enumerate(nets)]


def nets(start, numbers):
    return [f'{start}{i}' for i in numbers]


def carrier():
    label = ('  (fp_text user "X-AXIS" (at -3 0) (layer "F.SilkS")'
             ' (effects (font (size 1 1) (thickness 0.15))))')
    grid = [pad(k + 1, -place(k)[0], -place(k)[1], f'XC{k + 1}', 'ENABLE' if k == 0 else '')
            for k in range(16)]
    grid.append(pad('', -6.35, 20))
    return kicad('1.6', '200 160', [
        footprint('Row_1x08', 'F.Cu', '120 130 90', 'J1', [label] + row(nets('XA', range(1, 9)))),
        # Pin 8 of J2 has no net.
        footprint('Row_1x08', 'F.Cu', '120 117.3 90', 'J2', row(nets('XA', range(9, 16)) + [''])),
        footprint('Row_1x08', 'F.Cu', '170 140 180', 'J3', row(nets('XB', range(1, 9)))),
        # Not turned: its pin 1 is at the other end of the row.
        footprint('Row_1x08', 'F.Cu', '157.3 122.22', 'J4', row(nets('XB', range(16, 8, -1)))),
        footprint('Grid_2x08', 'B.Cu', '195 110', 'J5', grid),
    ])


def module_down():
    grid = [pad(16 - k, place(k)[0], -place(k)[1], f'M{k + 1}', 'ENABLE' if k == 0 else '')
            for k in range(16)]
    return kicad('1', '125 125', [footprint('Grid_2x08', 'F.Cu', '105 102.5', 'J1', grid)])


def module_up():
    return kicad('1', '125 125', [
        footprint('Row_1x08', 'B.Cu', '117.7 102.5', 'J1', row(nets('M', range(1, 9)))),
        footprint('Row_1x08', 'B.Cu', '105 102.5', 'J2', row(nets('M', range(9, 17)))),
    ])


def eagle():
    def holes(numbers, places):
        return '\n'.join(f'<pad name="{name}" x="{n(x)}" y="{n(y)}" drill="0.9" diameter="1.6"/>'
                         for name, (x, y) in zip(numbers, places))
    signals = [('XA', k + 1, 'X1' if k < 8 else 'X2', k % 8 + 1) for k in range(16)]
    signals += [('XC', k + 1, 'X3', f'P${k + 1}') for k in range(16)]
    lines = '\n'.join(f'<signal name="{s}{i}"><contactref element="{e}" pad="{p}"/></signal>'
                      for s, i, e, p in signals)
    edges = [(0, 0, 70, 0), (70, 0, 70, 40), (70, 40, 0, 40), (0, 40, 0, 0)]
    wires = '\n'.join(f'<wire x1="{a}" y1="{b}" x2="{c}" y2="{d}" width="0" layer="20"/>'
                      for a, b, c, d in edges)
    isolate = '1.5mm' + ' 0.15mm 0.2mm' * 7
    return f'''<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing>
<layers>
<layer number="1" name="Top" color="4" fill="1" visible="yes" active="yes"/>
<layer number="16" name="Bottom" color="4" fill="1" visible="yes" active="yes"/>
<layer number="20" name="Dimension" color="4" fill="1" visible="yes" active="yes"/>
<layer number="21" name="tPlace" color="4" fill="1" visible="yes" active="yes"/>
</layers>
<board>
<plain>
{wires}
</plain>
<libraries>
<library name="parts">
<packages>
<package name="ROW8">
{holes(range(1, 9), [place(k) for k in range(8)])}
<text x="2" y="1" size="1" layer="21">DRIVER</text>
</package>
<package name="GRID">
{holes([f'P${k + 1}' for k in range(16)], map(place, range(16)))}
</package>
</packages>
</library>
</libraries>
<designrules name="ours">
<param name="layerSetup" value="(1*16)"/>
<param name="mtCopper" value="{' '.join(['0.035mm'] * 16)}"/>
<param name="mtIsolate" value="{isolate}"/>
</designrules>
<elements>
<element name="X1" library="parts" package="ROW8" value="" x="10" y="10" rot="R90"/>
<element name="X2" library="parts" package="ROW8" value="" x="10" y="22.7" rot="R90"/>
<element name="X3" library="parts" package="GRID" value="" x="60" y="30" rot="MR0"/>
</elements>
<signals>
{lines}
</signals>
</board>
</drawing>
</eagle>
'''


TABLE = '''board,reference,footprint,kind,interface,group,anchor,side,source
# The two rows of one socket share a group.
carrier.*,J1,,socket,grid.json,A,J1.1=EN,,ours
carrier.*,J2,,socket,grid.json,A,,,
carrier.*,J3,,socket,grid.json,B,1=EN,,
carrier.*,J4,,socket,grid.json,B,,,
carrier.*,,*Grid_2x08,socket,grid.json,,1=EN,,
module-down.*,J1,,plug,grid.json,,16=EN,,
module-up.*,J*,,plug,grid.json,M,J1.1=EN,,
carrier-eagle.*,X1,,socket,grid.json,A,1=EN,,
carrier-eagle.*,X2,,socket,grid.json,A,,,
carrier-eagle.*,,GRID,socket,grid.json,,P$1=EN,,
'''

if __name__ == '__main__':
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in {
        'grid.json': interface(),
        'modules.csv': TABLE,
        'carrier.kicad_pcb': carrier(),
        'module-down.kicad_pcb': module_down(),
        'module-up.kicad_pcb': module_up(),
        'carrier-eagle.brd': eagle(),
    }.items():
        (OUT / name).write_text(text, encoding='utf-8', newline='\n')
