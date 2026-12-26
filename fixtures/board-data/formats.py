#!/usr/bin/env python3
"""Writes one small board in six formats for the board data file (docs/board-data.md).

Run from the repository root: python3 fixtures/board-data/formats.py
README.txt beside the boards lists every number. Released under CC0 1.0 with them.
"""
import json
import shutil
from pathlib import Path

OUT = (Path(__file__).resolve().parents[2]
       / 'crates/dutchman-electronics/tests/boards/board-data/parts')
WIDTH, HEIGHT = 50, 30
NETS = ['VIN', 'SIG', 'GND', 'HEAT']
# Pads are round (a diameter) with a hole, or rectangles (two sizes) without one.
RING, HOLE = 1.8, 1.0
VIA, VIA_HOLE = 0.8, 0.4

# Reference, footprint, value, place, side, and the pads: number, place in the part, size, net.
PARTS = [
    ('J1', 'Header_3', '', (5, 15), 'top', [
        ('1', (0, 2.54), None, 'VIN'), ('2', (0, 0), None, 'SIG'),
        ('3', (0, -2.54), None, 'GND')]),
    ('TP1', 'TestPoint', '', (15, 25), 'top', [('1', (0, 0), (1.5, 1.5), 'SIG')]),
    ('TP2', 'TestPoint_Hole', '', (45, 5), 'bottom', [('1', (0, 0), None, 'GND')]),
    ('BTN1', 'PushButton_NO', '', (25, 25), 'top', [
        ('1', (-3, 0), (1.2, 1.2), 'SIG'), ('2', (3, 0), (1.2, 1.2), 'GND')]),
    ('JP1', 'SolderJumper_Open', '', (37.5, 25), 'top', [
        ('1', (-1.5, 0), (1, 1.5), 'VIN'), ('2', (0, 0), (1, 1.5), 'SIG'),
        ('3', (1.5, 0), (1, 1.5), 'GND')]),
    ('U1', 'Chip', '', (25, 12), 'top', [('1', (0, 0), (4, 3), 'HEAT')]),
    # Near misses: a connector's reference alone, and a connector's footprint alone.
    ('J9', 'Bracket', '', (5, 5), 'top', [('1', (0, 0), None, 'GND')]),
    ('R9', 'Header_2', '', (41, 15), 'top', [
        ('1', (-1, 0), (1, 1), 'VIN'), ('2', (1, 0), (1, 1), 'SIG')]),
]
VIAS = [(24, 12), (26, 12)]
# Copper on the bottom: a net and the corners of a rectangle.
POURS = [('HEAT', (19, 8), (31, 16)), ('GND', (31.5, 8), (34, 16))]


def n(value):
    return f'{round(value, 6) + 0:.10g}'


def write(name, text):
    path = OUT / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, newline='\n')


def pads():
    """Every pad: reference, side, number, place on the board, size, net."""
    for ref, _, _, (x, y), side, own in PARTS:
        for number, (dx, dy), size, net in own:
            yield ref, side, number, (x + dx, y + dy), size, net


def corners(low, high):
    (x0, y0), (x1, y1) = low, high
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


# IPC-2581

def ipc():
    sizes = sorted({size for *_, size, _ in pads() if size})
    shapes = {None: 'CIRCLE_1', 'via': 'CIRCLE_2'}
    shapes.update({size: f'RECT_{i}' for i, size in enumerate(sizes, 1)})
    entries = [f'<EntryStandard id="CIRCLE_1"><Circle diameter="{RING}"/></EntryStandard>',
               f'<EntryStandard id="CIRCLE_2"><Circle diameter="{VIA}"/></EntryStandard>']
    entries += [f'<EntryStandard id="{shapes[s]}"><RectCenter width="{n(s[0])}"'
                f' height="{n(s[1])}"/></EntryStandard>' for s in sizes]
    stacks, stack_of = [], {}
    for i, (key, shape) in enumerate(shapes.items(), 1):
        stack_of[key] = f'PADSTACK_{i}'
        hole, layers = '', ['F.Cu', 'F.Mask']
        if key in (None, 'via'):
            size, kind = (HOLE, 'PLATED') if key is None else (VIA_HOLE, 'VIA')
            hole = (f'<PadstackHoleDef name="H{i}" diameter="{size}" platingStatus="{kind}"'
                    ' plusTol="0.0" minusTol="0.0" x="0.0" y="0.0"/>')
            layers = ['F.Cu', 'F.Mask', 'B.Cu', 'B.Mask'] if key is None else ['F.Cu', 'B.Cu']
        rows = ''.join(f'<PadstackPadDef layerRef="{layer}" padUse="REGULAR"><Location x="0.0"'
                       f' y="0.0"/><StandardPrimitiveRef id="{shape}"/></PadstackPadDef>'
                       for layer in layers)
        stacks.append(f'        <PadStackDef name="PADSTACK_{i}">{hole}{rows}</PadStackDef>')

    bom, packages, components = [], [], []
    for ref, footprint, value, (x, y), side, own in PARTS:
        # The jumper's state comes from the parts list here.
        if ref == 'JP1':
            footprint, value = 'SolderJumper', 'Open'
        layer = 'F.Cu' if side == 'top' else 'B.Cu'
        bom.append(
            f'    <BomItem OEMDesignNumberRef="{ref}_part" quantity="1" pinCount="{len(own)}"'
            f' category="ELECTRICAL">\n'
            f'      <RefDes name="{ref}" packageRef="{footprint}" populate="true"'
            f' layerRef="{layer}"/>\n'
            f'      <Characteristics category="ELECTRICAL"><Textual definitionSource="TEST"'
            f' textualCharacteristicName="Value" textualCharacteristicValue="{value}"/>'
            f'</Characteristics>\n    </BomItem>')
        pins = ''.join(
            f'<Pin number="{number}" electricalType="ELECTRICAL"'
            f' type="{"SURFACE" if size else "THRU"}"><Location x="{n(dx)}" y="{n(dy)}"/>'
            f'<StandardPrimitiveRef id="{shapes[size]}"/></Pin>'
            for number, (dx, dy), size, _ in own)
        packages.append(f'        <Package name="{footprint}" type="OTHER" pinOne="1"'
                        f' pinOneOrientation="LEFT">{pins}</Package>')
        mirror = '<Xform mirror="true"/>' if side == 'bottom' else ''
        components.append(f'        <Component refDes="{ref}" packageRef="{footprint}"'
                          f' part="{ref}_part" layerRef="{layer}" mountType="OTHER">{mirror}'
                          f'<Location x="{n(x)}" y="{n(y)}"/></Component>')

    def pad(ref, number, at, size, net):
        return (f'          <Set net="{net}"><Pad padstackDefRef="{stack_of[size]}">'
                f'<Location x="{n(at[0])}" y="{n(at[1])}"/>'
                f'<StandardPrimitiveRef id="{shapes[size]}"/>'
                f'<PinRef componentRef="{ref}" pin="{number}"/></Pad></Set>')

    def on(side):
        return [pad(ref, number, at, size, net) for ref, own, number, at, size, net in pads()
                if size is None or own == side]

    via = [f'          <Set net="HEAT" padUsage="VIA"><Pad padstackDefRef="{stack_of["via"]}">'
           f'<Location x="{n(x)}" y="{n(y)}"/><StandardPrimitiveRef id="CIRCLE_2"/></Pad></Set>'
           for x, y in VIAS]
    pours = []
    for net, low, high in POURS:
        first, *rest = corners(low, high)
        steps = ''.join(f'<PolyStepSegment x="{n(x)}" y="{n(y)}"/>' for x, y in [*rest, first])
        pours.append(f'          <Set net="{net}"><Features><UserSpecial><Contour><Polygon>'
                     f'<PolyBegin x="{n(first[0])}" y="{n(first[1])}"/>{steps}'
                     '</Polygon></Contour></UserSpecial></Features></Set>')
    holes = [(at, HOLE, 'PLATED', None, net) for *_, at, size, net in pads() if size is None]
    holes += [(at, VIA_HOLE, 'VIA', 'via', 'HEAT') for at in VIAS]
    drills = [f'          <Set geometry="{stack_of[key]}" net="{net}"><Hole name="H{i}"'
              f' diameter="{size}" platingStatus="{kind}" plusTol="0.0" minusTol="0.0"'
              f' x="{n(at[0])}" y="{n(at[1])}"/></Set>'
              for i, (at, size, kind, key, net) in enumerate(holes, 1)]
    features = '\n'.join(
        f'        <LayerFeature layerRef="{layer}">\n' + '\n'.join(rows)
        + '\n        </LayerFeature>'
        for layer, rows in [('F.Cu', on('top') + via), ('B.Cu', on('bottom') + via + pours),
                            ('F.Mask', on('top')), ('B.Mask', on('bottom')),
                            ('F.Cu_B.Cu', drills)])
    layers = [('F.Mask', 'SOLDERMASK', 'TOP', 0.01), ('F.Cu', 'CONDUCTOR', 'TOP', 0.035),
              ('DIELECTRIC_1', 'DIELCORE', 'INTERNAL', 1.51),
              ('B.Cu', 'CONDUCTOR', 'BOTTOM', 0.035), ('B.Mask', 'SOLDERMASK', 'BOTTOM', 0.01)]
    layer_rows = '\n'.join(f'      <Layer name="{name}" layerFunction="{what}"'
                           f' polarity="POSITIVE" side="{side}"/>'
                           for name, what, side, _ in layers)
    stackup = '\n'.join(f'          <StackupLayer layerOrGroupRef="{name}" thickness="{thick}"'
                        f' tolPlus="0.0" tolMinus="0.0" sequence="{i}"/>'
                        for i, (name, _, _, thick) in enumerate(layers))
    first, *rest = corners((0, 0), (WIDTH, HEIGHT))
    outline = ''.join(f'<PolyStepSegment x="{x}" y="{y}"/>' for x, y in [*rest, first])
    refs = '\n'.join(f'    <LayerRef name="{name}"/>' for name, *_ in layers)
    nl = '\n'
    write('parts.xml', f'''<?xml version="1.0" encoding="UTF-8"?>
<!-- Released under CC0 1.0. See README.txt. -->
<IPC-2581 revision="C" xmlns="http://webstds.ipc.org/2581">
  <Content roleRef="Owner">
    <FunctionMode mode="ASSEMBLY"/>
    <StepRef name="parts"/>
{refs}
    <BomRef name="parts_1"/>
    <DictionaryStandard units="MILLIMETER">
{nl.join('      ' + e for e in entries)}
    </DictionaryStandard>
  </Content>
  <Bom name="parts_1">
    <BomHeader revision="1.0" assembly="parts_2"><StepRef name="parts"/></BomHeader>
{nl.join(bom)}
  </Bom>
  <Ecad name="Design">
    <CadHeader units="MILLIMETER">
    </CadHeader>
    <CadData>
{layer_rows}
      <Layer name="F.Cu_B.Cu" layerFunction="DRILL" polarity="POSITIVE" side="ALL">
        <Span fromLayer="F.Cu" toLayer="B.Cu"/>
      </Layer>
      <Stackup name="Primary_Stackup" overallThickness="1.60" tolPlus="0.0" tolMinus="0.0" whereMeasured="MASK" stackupStatus="PROPOSED">
        <StackupGroup name="Primary_Stackup_Group" thickness="1.60" tolPlus="0.0" tolMinus="0.0">
{stackup}
        </StackupGroup>
      </Stackup>
      <Step name="parts" type="BOARD">
{nl.join(stacks)}
        <Datum x="0.0" y="0.0"/>
        <Profile>
          <Polygon><PolyBegin x="{first[0]}" y="{first[1]}"/>{outline}</Polygon>
        </Profile>
{nl.join(packages)}
{nl.join(components)}
{features}
      </Step>
    </CadData>
  </Ecad>
</IPC-2581>
''')


# ODB++

def odb():
    at = 'odbpp/'
    write(at + 'misc/info', 'JOB_NAME=job\nUNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\n'
          'ODB_SOURCE=Test\nCREATION_DATE=20261226.000000\nSAVE_DATE=20261226.000000\n'
          'SAVE_APP=Test\n')
    layers = [('COMPONENT', 'COMP_+_TOP', ''), ('SOLDER_MASK', 'F.MASK', ''),
              ('SIGNAL', 'F.CU', ''), ('DIELECTRIC', 'DIELECTRIC_1', ''),
              ('SIGNAL', 'B.CU', ''), ('SOLDER_MASK', 'B.MASK', ''),
              ('DRILL', 'DRILL_PLATED_F.CU-B.CU', '    START_NAME=F.CU\n    END_NAME=B.CU\n'),
              ('COMPONENT', 'COMP_+_BOT', '')]
    text = 'STEP {\n    COL=1\n    NAME=PCB\n}\n'
    for row, (kind, name, more) in enumerate(layers, 1):
        core = '    DIELECTRIC_TYPE=CORE\n' if kind == 'DIELECTRIC' else ''
        text += (f'\nLAYER {{\n    ROW={row}\n    CONTEXT=BOARD\n    TYPE={kind}\n'
                 f'    NAME={name}\n    OLD_NAME=\n    POLARITY=POSITIVE\n{core}{more}'
                 '    COLOR=0\n}\n')
    write(at + 'matrix/matrix', text)
    step = at + 'steps/pcb/'
    write(step + 'stephdr', 'LEFT_ACTIVE=0\nAFFECTING_BOM=\nRIGHT_ACTIVE=0\nTOP_ACTIVE=0\n'
          'Y_ORIGIN=0\nAFFECTING_BOM_CHANGED=0\nX_ORIGIN=0\nY_DATUM=0\nX_DATUM=0\n'
          'BOTTOM_ACTIVE=0\nUNITS=MM\n')

    def surface(points):
        # The outline of an island goes clockwise.
        points = [points[0], *reversed(points[1:]), points[0]]
        rows = [f'OB {n(points[0][0])} {n(points[0][1])} I']
        rows += [f'OS {n(x)} {n(y)}' for x, y in points[1:]]
        return '\n'.join(['S P 0', *rows, 'OE', 'SE'])

    write(step + 'profile',
          'UNITS=MM\nF 1\n' + surface(corners((0, 0), (WIDTH, HEIGHT))) + '\n')

    symbols = {None: f'r{RING * 1000:.1f}', 'via': f'r{VIA * 1000:.1f}'}
    for *_, size, _ in pads():
        if size:
            symbols[size] = f'rect{size[0] * 1000:.1f}x{size[1] * 1000:.1f}'
    order = list(symbols)
    lyr = ['b.cu', 'b.mask', 'drill_plated_f.cu-b.cu', 'f.cu', 'f.mask']
    records = {name: [] for name in lyr}
    nets = {net: [] for net in NETS}

    def record(layer, text):
        records[layer].append(text)
        return f'{lyr.index(layer)} {len(records[layer]) - 1}'

    # Each side counts its own components.
    places, counts = {}, {'top': 0, 'bottom': 0}
    components = {'top': [], 'bottom': []}
    for ref, footprint, value, (x, y), side, own in PARTS:
        places[ref] = counts[side]
        flag = 'N' if side == 'top' else 'M'
        rows = [f'CMP {counts[side]} {n(x)} {n(y)} 0 {flag} {ref} {footprint} ;0=0',
                f"PRP Value '{value}'"]
        for i, (number, (dx, dy), _, net) in enumerate(own):
            rows.append(f'TOP {i} {n(x + dx)} {n(y + dy)} 0.0 {flag} {NETS.index(net) + 1} 0'
                        f' {number}')
        components[side].append('\n'.join(rows))
        counts[side] += 1
    for side, name in [('top', 'comp_+_top'), ('bottom', 'comp_+_bot')]:
        write(f'{step}layers/{name}/components',
              'UNITS=MM\n@0 .comp_mount_type\n' + '\n'.join(components[side]) + '\n#\n')

    index = {}
    for ref, side, number, (x, y), size, net in pads():
        pin = index[ref] = index.get(ref, -1) + 1
        spot = f'P {n(x)} {n(y)}'
        copper = f'{spot} {order.index(size)} P 0 8 0.0 ;0=0'
        faces = ['f', 'b'] if size is None else [side[0].replace('t', 'f')]
        links = []
        for face in faces:
            links.append('FID C ' + record(f'{face}.cu', copper))
            links.append('FID C ' + record(f'{face}.mask', copper))
        if size is None:
            links.append('FID H ' + record(lyr[2], f'{spot} 0 P 0 8 0.0 ;0=0'))
        flag = 'T' if side == 'top' else 'B'
        nets[net].append('\n'.join([f'SNT TOP {flag} {places[ref]} {pin}', *links]))
    for x, y in VIAS:
        spot = f'P {n(x)} {n(y)}'
        links = ['FID C ' + record(f'{face}.cu', f'{spot} {order.index("via")} P 0 8 0.0 ;0=1')
                 for face in 'fb']
        links.append('FID H ' + record(lyr[2], f'{spot} 1 P 0 8 0.0 ;0=2'))
        nets['HEAT'].append('\n'.join(['SNT VIA', *links]))
    for net, low, high in POURS:
        nets[net].append('SNT PLN S E 0\nFID C ' + record('b.cu', surface(corners(low, high))))

    write(step + 'eda/data',
          'HDR Test\nUNITS=MM\nLYR ' + ' '.join(lyr) + '\nNET $NONE$ \n'
          + ''.join(f'NET {net} \n' + '\n'.join(rows) + '\n' for net, rows in nets.items()))
    head = '\n'.join(f'${i} {symbol}' for i, symbol in enumerate(symbols.values()))
    thick = {'b.cu': '0.0350', 'f.cu': '0.0350', 'b.mask': '0.010', 'f.mask': '0.010'}
    for name in ['f.cu', 'b.cu', 'f.mask', 'b.mask']:
        rows = records[name]
        write(f'{step}layers/{name}/features',
              f'UNITS=MM\nF {len(rows)}\n{head}\n@0 .pad_usage\n' + '\n'.join(rows) + '\n')
        write(f'{step}layers/{name}/attrlist', f'.layer_dielectric={thick[name]}\n')
    write(step + 'layers/dielectric_1/attrlist', '.layer_dielectric=1.510\n')
    rows = records[lyr[2]]
    write(f'{step}layers/{lyr[2]}/features',
          f'UNITS=MM\nF {len(rows)}\n$0 r{HOLE * 1000:.1f}\n$1 r{VIA_HOLE * 1000:.1f}\n'
          '@0 .drill\n' + '\n'.join(rows) + '\n')
    tools = ''.join(
        f'TOOLS {{\n    NUM={i}\n    TYPE={kind}\n    TYPE2=STANDARD\n    MIN_TOL=0\n'
        f'    MAX_TOL=0\n    BIT=\n    FINISH_SIZE={size}\n    DRILL_SIZE={size}\n}}\n'
        for i, (kind, size) in enumerate([('PLATED', HOLE), ('VIA', VIA_HOLE)], 1))
    write(f'{step}layers/{lyr[2]}/tools', 'UNITS=MM\nTHICKNESS=0\nUSER_PARAMS=\n' + tools)


# GenCAD

def gencad():
    def inch(value):
        return repr(value / 25.4)

    sizes = [None, *sorted({size for *_, size, _ in pads() if size})]
    pad_rows, stack_rows = [], []
    for i, size in enumerate(sizes, 1):
        hole = HOLE if size is None else 0
        if size is None:
            pad_rows.append(f'PAD P{i} ROUND {inch(hole)}\nCIRCLE 0 0 {inch(RING / 2)}')
        else:
            w, h = size
            pad_rows.append(f'PAD P{i} RECTANGULAR 0\nRECTANGLE {inch(-w / 2)} {inch(-h / 2)}'
                            f' {inch(w)} {inch(h)}')
        both = f'PAD P{i} BOTTOM 0 0\n' if size is None else ''
        stack_rows.append(f'PADSTACK PAD{i} {inch(hole)}\n{both}PAD P{i} TOP 0 0')
    shapes, components, devices = [], [], []
    nodes = {net: [] for net in NETS}
    for ref, footprint, value, (x, y), side, own in PARTS:
        name = f'test:{footprint}'
        shapes.append(f'SHAPE "{name}"\nINSERT SMD\n' + '\n'.join(
            f'PIN "{number}" PAD{sizes.index(size) + 1} {inch(dx)} {inch(dy)} TOP 0 0'
            for number, (dx, dy), size, _ in own))
        turn = '0 0' if side == 'top' else 'MIRRORX FLIP'
        components.append(
            f'COMPONENT "{ref}"\nDEVICE "DEV_{name}"\nPLACE {inch(x)} {inch(y)}\n'
            f'LAYER {side.upper()}\nROTATION 0\nSHAPE "{name}" {turn}\n'
            f'SHEET "RefDes: {ref}, Value: {value}"')
        devices.append(f'DEVICE "DEV_{name}"\nPART "{value}"\nPACKAGE "{name}"')
        for number, _, _, net in own:
            nodes[net].append(f'NODE "{ref}" "{number}"')
    ends = corners((0, 0), (WIDTH, HEIGHT))
    lines = [f'LINE {inch(a[0])} {inch(a[1])} {inch(b[0])} {inch(b[1])}'
             for a, b in zip(ends, [*ends[1:], ends[0]])]
    signals = [f'SIGNAL "{net}"\n' + '\n'.join(rows) for net, rows in nodes.items()]
    sections = [('BOARD', lines), ('PADS', pad_rows), ('PADSTACKS', stack_rows), ('ARTWORKS', []),
                ('SHAPES', shapes), ('COMPONENTS', components), ('DEVICES', devices),
                ('SIGNALS', signals), ('TRACKS', []), ('ROUTES', [])]
    text = '$HEADER\nGENCAD 1.4\nREVISION " "\nUNITS INCH\nORIGIN 0 0\nINTERTRACK 0\n$ENDHEADER\n'
    for name, rows in sections:
        text += '\n' + '\n'.join([f'${name}', *rows, f'$END{name}']) + '\n'
    write('parts.cad', text)


# LibrePCB

def librepcb():
    at = 'librepcb/'

    def uid(kind, a=0, b=0):
        return f'00000000-0000-4000-8000-{kind:04d}{a:04d}{b:04d}'

    # Kinds of IDs: 1 part, 2 library part, 3 device, 4 package, 5 footprint, 6 package pad,
    # 7 footprint pad, 8 signal, 9 net, 10 hole.
    net_id = {net: uid(9, i) for i, net in enumerate(NETS, 1)}
    variant, netclass, circuit_variant = uid(20), uid(21), uid(22)
    write(at + '.librepcb-project', '2\n')
    write(at + 'parts.lpp', 'LIBREPCB-PROJECT\n')
    write(at + 'boards/boards.lp', '(librepcb_boards\n (board "boards/main/board.lp")\n)\n')
    write(at + 'project/metadata.lp',
          f'(librepcb_project_metadata {uid(23)}\n (name "Parts")\n'
          ' (author "Dutchman Electronics")\n (version "v1")\n'
          ' (created 2026-12-26T00:00:00Z)\n)\n')
    devices, components = '', ''
    for i, (ref, footprint, value, (x, y), side, own) in enumerate(PARTS, 1):
        numbers = range(1, len(own) + 1)
        devices += (
            f' (device {uid(1, i)}\n  (lib_device {uid(3, i)})\n  (lib_footprint {uid(5, i)})\n'
            f'  (lib_3d_model none)\n  (position {n(x)} {n(y)}) (rotation 0.0)'
            f' (flip {"false" if side == "top" else "true"}) (lock false) (glue false)\n )\n')
        signals = ''.join(f'  (signal {uid(8, i, k)} (net {net_id[own[k - 1][3]]}))\n'
                          for k in numbers)
        components += (
            f' (component {uid(1, i)}\n  (lib_component {uid(2, i)})\n  (lib_variant {variant})\n'
            f'  (name "{ref}") (value "{value}")\n  (lock_assembly false)\n'
            f'  (device {uid(3, i)}\n   (variant {circuit_variant})\n  )\n{signals} )\n')
        write(f'{at}library/dev/{uid(3, i)}/device.lp',
              f'(librepcb_device {uid(3, i)}\n (name "{footprint}")\n (component {uid(2, i)})\n'
              f' (package {uid(4, i)})\n'
              + ''.join(f' (pad {uid(6, i, k)} (optional false) (signal {uid(8, i, k)}))\n'
                        for k in numbers) + ')\n')
        names, drawn = '', ''
        for k, (number, (dx, dy), size, _) in enumerate(own, 1):
            names += f' (pad {uid(6, i, k)} (name "{number}"))\n'
            w, h = size or (RING, RING)
            hole = '' if size else (f'   (hole {uid(10, i, k)} (diameter {HOLE})\n'
                                    '    (vertex (position 0.0 0.0) (angle 0.0))\n   )\n')
            drawn += (
                f'  (pad {uid(7, i, k)} (side top) (shape roundrect)\n'
                f'   (position {n(dx)} {n(dy)}) (rotation 0.0) (size {n(w)} {n(h)})'
                f' (radius {"0.0" if size else "1.0"})\n'
                '   (stop_mask auto) (solder_paste auto) (clearance 0.0) (function standard)\n'
                f'   (package_pad {uid(6, i, k)})\n{hole}  )\n')
        write(f'{at}library/pkg/{uid(4, i)}/package.lp',
              f'(librepcb_package {uid(4, i)}\n (name "{footprint}")\n (description "")\n'
              ' (keywords "")\n (author "Dutchman Electronics")\n (version "0.1")\n'
              ' (created 2026-12-26T00:00:00Z)\n (deprecated false)\n (generated_by "")\n'
              ' (assembly_type auto)\n (grid_interval 2.54)\n (min_copper_clearance 0.0)\n'
              f'{names} (footprint {uid(5, i)}\n  (name "default")\n  (description "")\n'
              f'  (3d_position 0.0 0.0 0.0) (3d_rotation 0.0 0.0 0.0)\n{drawn} )\n)\n')
    netclasses = (f' (netclass {netclass} (name "default")\n  (default_trace_width inherit)\n'
                  '  (default_via_drill_diameter inherit)\n  (min_copper_copper_clearance 0.0)\n'
                  '  (min_copper_width 0.0)\n  (min_via_drill_diameter 0.0)\n )\n')
    nets = ''.join(f' (net {net_id[net]} (auto false) (name "{net}")\n  (netclass {netclass})\n )\n'
                   for net in NETS)
    write(at + 'circuit/circuit.lp',
          f'(librepcb_circuit\n (variant {circuit_variant} (name "Std")\n  (description "")\n )\n'
          f'{netclasses}{nets}{components})\n')
    vias = ''.join(f'  (via {uid(30, i)} (from top_cu) (to bot_cu)\n   (position {n(x)} {n(y)})'
                   f' (drill {VIA_HOLE}) (size {VIA}) (exposure off)\n  )\n'
                   for i, (x, y) in enumerate(VIAS, 1))
    # The program works out the copper of a plane again each time, so the file has none. The heat
    # goes to a wide trace here, and a plane of another net lies around it.
    trace = (f'  (trace {uid(31)} (layer bot_cu) (width 4.0)\n   (from (via {uid(30, 1)}))\n'
             f'   (to (via {uid(30, 2)}))\n  )\n')
    plane = ''.join(f'  (vertex (position {n(x)} {n(y)}) (angle 0.0))\n'
                    for x, y in corners((1, 1), (WIDTH - 1, HEIGHT - 1)))
    ends = corners((0, 0), (WIDTH, HEIGHT))
    outline = ''.join(f'  (vertex (position {n(x)} {n(y)}) (angle 0.0))\n'
                      for x, y in [*ends, ends[0]])
    write(at + 'boards/main/board.lp', f'''(librepcb_board {uid(24)}
 (name "main")
 (default_font "newstroke.bene")
 (grid (interval 1.0) (unit millimeters))
 (layers (inner 0))
 (thickness 1.6)
 (solder_resist green)
 (silkscreen white)
 (silkscreen_layers_top top_legend top_names)
 (silkscreen_layers_bot bot_legend bot_names)
 (design_rules
  (default_trace_width 0.5)
  (default_via_drill_diameter 0.3)
  (stopmask_max_via_drill_diameter 0.5)
  (stopmask_clearance (ratio 0.0) (min 0.1) (max 0.1))
  (solderpaste_clearance (ratio 0.1) (min 0.0) (max 1.0))
  (pad_annular_ring (outer full) (inner auto) (ratio 0.25) (min 0.25) (max 2.0))
  (via_annular_ring (ratio 0.25) (min 0.2) (max 2.0))
 )
 (design_rule_check
  (min_copper_width 0.2)
  (approvals_version "2")
 )
{devices} (netsegment {uid(32)}
  (net {net_id['HEAT']})
{vias}{trace} )
 (plane {uid(33)} (layer bot_cu)
  (net {net_id['GND']}) (priority 0) (min_width 0.2)
  (min_copper_clearance 0.25) (min_board_clearance 0.5) (min_npth_clearance 0.4)
  (connect_style thermal) (thermal_gap 0.3) (thermal_spoke 0.35)
  (keep_islands false) (lock false)
{plane} )
 (polygon {uid(34)} (layer brd_outlines)
  (width 0.0) (fill false) (grab_area false) (lock false)
{outline} )
)
''')


# Fritzing

def fritzing():
    at = 'fritzing/'
    unit = 90 / 25.4
    edge = 2
    xml = '<?xml version="1.0" encoding="UTF-8"?>\n<!-- Released under CC0 1.0. See README.txt. -->\n'
    instances = ''
    joined = {net: [] for net in NETS}
    for i, (ref, footprint, _, (x, y), side, own) in enumerate(PARTS, 2):
        name = footprint.lower().replace('_', '-')
        wide = max(abs(dx) + (size or (RING,))[0] / 2 for _, (dx, _), size, _ in own) + edge
        high = max(abs(dy) + (size or (0, RING))[1] / 2 for _, (_, dy), size, _ in own) + edge
        rings, areas, connectors = '', '', ''
        for k, (number, (dx, dy), size, net) in enumerate(own):
            px, py = wide + dx, high - dy
            if size is None:
                rings += (f'      <circle id="connector{k}pin" cx="{n(px)}" cy="{n(py)}"'
                          f' r="{n((RING + HOLE) / 4)}" fill="none" stroke="#f7bd13"'
                          f' stroke-width="{n((RING - HOLE) / 2)}"/>\n')
            else:
                w, h = size
                areas += (f'    <rect id="connector{k}pin" x="{n(px - w / 2)}"'
                          f' y="{n(py - h / 2)}" width="{n(w)}" height="{n(h)}"'
                          ' fill="#f7bd13"/>\n')
            layers = ['copper0', 'copper1'] if size is None else ['copper1']
            shown = ''.join(f'<p layer="{layer}" svgId="connector{k}pin"/>' for layer in layers)
            connectors += (f'    <connector id="connector{k}" name="{number}" type="male"><views>'
                           f'<pcbView>{shown}</pcbView></views></connector>\n')
            joined[net].append((i, f'connector{k}'))
        write(f'{at}part.{name}.fzp', f'''{xml}<module moduleId="{name}" fritzingVersion="1.0.0">
  <title>{name}</title>
  <views><pcbView><layers image="pcb/{name}.svg">
    <layer layerId="copper0"/><layer layerId="copper1"/>
  </layers></pcbView></views>
  <connectors>
{connectors}  </connectors>
</module>
''')
        write(f'{at}svg.pcb.{name}.svg',
              f'{xml}<svg xmlns="http://www.w3.org/2000/svg" version="1.1"'
              f' width="{n(2 * wide)}mm" height="{n(2 * high)}mm"'
              f' viewBox="0 0 {n(2 * wide)} {n(2 * high)}">\n'
              f'  <g id="copper1">\n    <g id="copper0">\n{rings}    </g>\n{areas}  </g>\n</svg>\n')
        left, up = (x - wide) * unit, (HEIGHT - y - high) * unit
        bottom = ' bottom="true"' if side == 'bottom' else ''
        layer = 'copper1' if own[0][2] else 'copper0'
        instances += (
            f'    <instance moduleIdRef="{name}" modelIndex="{i}">\n      <title>{ref}</title>\n'
            f'      <views><pcbView layer="{layer}"{bottom}><geometry z="2" x="{n(left)}"'
            f' y="{n(up)}"/></pcbView></views>\n    </instance>\n')
    for i, net in enumerate(NETS, 100):
        ends = ''.join(f'<connect connectorId="{pin}" modelIndex="{part}" layer="schematic"/>'
                       for part, pin in joined[net])
        instances += (
            f'    <instance moduleIdRef="NetLabelModuleID" modelIndex="{i}">\n'
            f'      <property name="label" value="{net}"/>\n      <title>Net{i}</title>\n'
            '      <views>\n'
            '        <pcbView layer="schematic"><geometry z="0" x="0" y="0"/></pcbView>\n'
            '        <schematicView layer="schematic"><geometry z="0" x="0" y="0"/>\n'
            '          <connectors><connector connectorId="connector0" layer="schematic">'
            f'<connects>{ends}</connects></connector></connectors></schematicView>\n'
            '      </views>\n    </instance>\n')
    write(at + 'sketch.fz', f'''{xml}<module fritzingVersion="1.0.0">
  <views><view name="breadboardView"/><view name="schematicView"/><view name="pcbView"/></views>
  <instances>
    <instance moduleIdRef="TwoLayerRectanglePCBModuleID" modelIndex="1">
      <property name="layers" value="2"/>
      <property name="width" value="{WIDTH}"/>
      <property name="height" value="{HEIGHT}"/>
      <title>PCB1</title>
      <views><pcbView layer="board"><geometry z="1" x="0" y="0"/></pcbView></views>
    </instance>
{instances}  </instances>
</module>
''')


# tscircuit

def tscircuit():
    rows = [{'type': 'pcb_board', 'pcb_board_id': 'board',
             'center': {'x': WIDTH / 2, 'y': HEIGHT / 2}, 'width': WIDTH, 'height': HEIGHT,
             'thickness': 1.6, 'num_layers': 2, 'material': 'fr4'}]
    for net in NETS:
        rows.append({'type': 'source_net', 'source_net_id': net.lower(), 'name': net})
    for ref, footprint, _, (x, y), side, own in PARTS:
        source, placed = f'source_{ref}', f'pcb_{ref}'
        kind = {'J1': 'simple_pin_header', 'R9': 'simple_resistor'}.get(ref, 'simple_chip')
        rows.append({'type': 'source_component', 'source_component_id': source, 'name': ref,
                     'ftype': kind})
        part = {'type': 'pcb_component', 'pcb_component_id': placed,
                'source_component_id': source, 'center': {'x': x, 'y': y}, 'layer': side,
                'rotation': 0}
        # The header is known by its kind.
        if ref != 'J1':
            part['metadata'] = {'kicad_footprint': {'footprintName': footprint}}
        rows.append(part)
        for number, (dx, dy), size, net in own:
            port, pad = f'port_{ref}_{number}', f'pad_{ref}_{number}'
            spot = {'x': x + dx, 'y': y + dy}
            rows.append({'type': 'source_port', 'source_port_id': port, 'name': f'pin{number}',
                         'pin_number': int(number), 'port_hints': [f'pin{number}', number],
                         'source_component_id': source})
            rows.append({'type': 'source_trace', 'source_trace_id': f'trace_{ref}_{number}',
                         'connected_source_port_ids': [port],
                         'connected_source_net_ids': [net.lower()]})
            rows.append({'type': 'pcb_port', 'pcb_port_id': f'pcb_{port}',
                         'pcb_component_id': placed, 'source_port_id': port, **spot,
                         'layers': [side] if size else ['top', 'bottom']})
            row = {'pcb_component_id': placed, 'pcb_port_id': f'pcb_{port}', **spot,
                   'port_hints': [number], 'is_covered_with_solder_mask': False}
            if size:
                rows.append({'type': 'pcb_smtpad', 'pcb_smtpad_id': pad, 'layer': side,
                             'shape': 'rect', 'width': size[0], 'height': size[1], **row})
            else:
                rows.append({'type': 'pcb_plated_hole', 'pcb_plated_hole_id': pad,
                             'shape': 'circle', 'outer_diameter': RING, 'hole_diameter': HOLE,
                             'layers': ['top', 'bottom'], **row})
    for i, (x, y) in enumerate(VIAS):
        rows.append({'type': 'pcb_via', 'pcb_via_id': f'via_{i}', 'x': x, 'y': y,
                     'outer_diameter': VIA, 'hole_diameter': VIA_HOLE,
                     'layers': ['top', 'bottom'], 'source_net_id': 'heat', 'is_tented': True})
    for i, (net, low, high) in enumerate(POURS):
        rows.append({'type': 'pcb_copper_pour', 'pcb_copper_pour_id': f'pour_{i}',
                     'shape': 'polygon', 'layer': 'bottom', 'source_net_id': net.lower(),
                     'covered_with_solder_mask': True,
                     'points': [{'x': x, 'y': y} for x, y in corners(low, high)]})
    write('parts.circuit.json', '[\n' + ',\n'.join(map(json.dumps, rows)) + '\n]\n')


# The tables of the person who converts the board

def tables():
    for count in (3, 4):
        rows = ',\n'.join(f'    "{"ABCD"[k]}": {{"at": [0, {n(-2.54 * k)}]}}' for k in range(count))
        write(f'pins{count}.json', f'''{{
  "interface": "PINS{count}",
  "units": "mm",
  "seen": "looking down onto the socket",
  "positions": {{
{rows}
  }}
}}
''')
    head = 'reference,kind,interface,anchor\n'
    for name, kind, count in [('socket', 'socket', 3), ('plug', 'plug', 3), ('socket4', 'socket', 4)]:
        write(f'{name}.csv', f'{head}J1,{kind},pins{count}.json,1=A\n')
    heads = 'board,reference,footprint,value,kind\n'
    write('heat.csv', heads + ',U1,,,copper\n')
    write('heat-altium.csv', heads + 'dense-board.*,U2,,,chip\nsmall-board.*,R2,,,copper\n')


if __name__ == '__main__':
    for folder in ['odbpp', 'librepcb', 'fritzing']:
        shutil.rmtree(OUT / folder, ignore_errors=True)
    for board in [ipc, odb, gencad, librepcb, fritzing, tscircuit, tables]:
        board()
