"""Our CC0 dimension/table/group/barcode/image probe; run with KiCad 10 Python.

We use KiCad only as a program. The STEP measurement is deliberately separate
from this builder. All coordinates and sizes are recorded in the board README.
"""
import base64
import os
import struct
import sys
import zlib

import pcbnew as pcb

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
b = pcb.CreateEmptyBoard()
b.GetDesignSettings().SetBoardThickness(pcb.FromMM(1.6))


def p(x, y):
    return pcb.VECTOR2I(pcb.FromMM(100 + x), pcb.FromMM(100 + y))


def rect(start, end, layer):
    s = pcb.PCB_SHAPE(b)
    s.SetShape(pcb.SHAPE_T_RECT)
    s.SetStart(p(*start))
    s.SetEnd(p(*end))
    s.SetWidth(pcb.FromMM(0.2))
    s.SetLayer(layer)
    b.Add(s)
    return s


rect((0, 0), (180, 100), pcb.Edge_Cuts)
layers = [pcb.F_SilkS, pcb.B_SilkS, pcb.F_Cu, pcb.B_Cu, pcb.F_Mask, pcb.B_Mask]
names = ["F.SilkS", "B.SilkS", "F.Cu", "B.Cu", "F.Mask", "B.Mask"]
for col, layer in enumerate(layers):
    x = 5 + 30 * col
    for row, cls in enumerate([pcb.PCB_DIM_ALIGNED, pcb.PCB_DIM_ORTHOGONAL,
                               pcb.PCB_DIM_RADIAL, pcb.PCB_DIM_LEADER, pcb.PCB_DIM_CENTER]):
        y = 8 + 10 * row
        d = cls(b)
        d.SetLayer(layer)
        d.SetStart(p(x, y))
        d.SetEnd(p(x + 10, y + 3))
        d.SetLineThickness(pcb.FromMM(0.2))
        d.SetArrowLength(pcb.FromMM(1))
        d.SetTextSize(pcb.VECTOR2I(pcb.FromMM(1), pcb.FromMM(1)))
        d.SetTextThickness(pcb.FromMM(0.15))
        if hasattr(d, "SetHeight"):
            d.SetHeight(pcb.FromMM(4))
        if cls == pcb.PCB_DIM_LEADER:
            d.SetText("LEAD")
        d.Update()
        b.Add(d)
    g = pcb.PCB_GROUP(b)
    g.SetName("shapes")
    b.Add(g)
    g.AddItem(rect((x, 55), (x + 10, 58), layer))
    barcode = pcb.PCB_BARCODE(b)
    barcode.SetLayer(layer)
    barcode.SetKind(pcb.BARCODE_T_QR_CODE)
    barcode.SetText("CC0")
    barcode.SetPosition(p(x + 5, 82))
    barcode.SetWidth(pcb.FromMM(8))
    barcode.SetHeight(pcb.FromMM(8))
    b.Add(barcode)

path = os.path.join(OUT, "k10-dims-tables.kicad_pcb")
b.Save(path)
# Table cells are not constructible through the Python binding. We supply a
# small text table to KiCad's file loader and keep only KiCad's saved result.
tables = []
for col, layer in enumerate(names):
    x, y = 105 + 30 * col, 163
    cells = []
    for row in range(2):
        for c in range(2):
            a, v = x + 10 * c, y + 5 * row
            cells.append(f'''(table_cell "R{row + 1}C{c + 1}"
              (start {a} {v}) (end {a + 10} {v + 5})
              (margins 0.5 0.5 0.5 0.5) (span 1 1)
              (effects (font (size 1 1) (thickness 0.15))))''')
    tables.append(f'''(table (column_count 2) (layer "{layer}")
      (border (external yes) (header yes) (stroke (width 0.2) (type default)))
      (separators (rows yes) (cols yes) (stroke (width 0.2) (type default)))
      (column_widths 10 10) (row_heights 5 5) (cells {''.join(cells)}))''')
# Original 2x2 black/white PNG, generated here without an external asset.
def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 2, 2, 8, 2, 0, 0, 0))
png += chunk(b'IDAT', zlib.compress(b'\0\0\0\0\xff\xff\xff\0\xff\xff\xff\0\0\0')) + chunk(b'IEND', b'')
image = f'(image (at 110 192) (scale 1) (layer "F.SilkS") (data "{base64.b64encode(png).decode()}"))'
with open(path, encoding='utf8') as f:
    text = f.read().rstrip()
with open(path, 'w', encoding='utf8') as f:
    f.write(text[:-1] + ''.join(tables) + image + ')\n')
b = pcb.LoadBoard(path)
b.Save(path)
