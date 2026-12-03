"""Original CC0 small QR board; observe KiCad only as a program.

Use --write-only without KiCad to write the input; otherwise load it with
KiCad 10.0.8 and independently sample and decode its barcode polygons.
"""
import argparse
import json
from pathlib import Path

CASES = [
    dict(text='0123456789', ecc='L', x=9, y=8, angle=0,
         layer='F.Mask', knockout=False),
    dict(text='ABCD 0123$%*+-./:ABCD ', ecc='M', x=27, y=8, angle=90,
         layer='F.SilkS', knockout=False),
    dict(text='abcdefghijabcdefghija', ecc='Q', x=9, y=22, angle=0,
         layer='F.SilkS', knockout=True),
    dict(text='Original CC0 QR mask probe 0123456789', ecc='H', x=27, y=22,
         angle=0, layer='B.SilkS', knockout=False),
]


def write_board(path):
    head = ('(kicad_pcb (version 20260206) (generator "pcbnew") '
            '(generator_version "10.0") (general (thickness 1.6)) '
            '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) '
            '(5 "F.SilkS" user "f.silkscreen") '
            '(7 "B.SilkS" user "b.silkscreen") '
            '(1 "F.Mask" user) (25 "Edge.Cuts" user))\n')
    symbols = ''.join(
        f'(barcode (type qr) (at {c["x"]} {c["y"]} {c["angle"]}) '
        f'(size 6 6) (text {json.dumps(c["text"])}) (layer "{c["layer"]}") '
        f'(ecc_level {c["ecc"]}) (text_height 1.27) (hide yes) '
        f'(knockout {"yes" if c["knockout"] else "no"}))\n' for c in CASES)
    path.write_text(head + symbols + '(gr_rect (start 0 0) (end 36 30) '
                    '(stroke (width 0.05) (type solid)) (fill none) '
                    '(layer "Edge.Cuts")))\n')


def probe(path, output):
    import math
    import pcbnew as p
    assert p.Version() == '10.0.8', p.Version()
    board = p.LoadBoard(str(path))
    symbols = sorted((q for q in board.GetDrawings() if isinstance(q, p.PCB_BARCODE)),
                     key=lambda q: (q.GetPosition().y, q.GetPosition().x))
    assert len(symbols) == 4
    observations = []
    for case, q in zip(CASES, symbols):
        poly = p.SHAPE_POLY_SET()
        q.TransformShapeToPolygon(poly, q.GetLayer(), 0, p.FromMM(.001))
        xs = sorted({poly.CVertex(i).x for i in range(poly.TotalVertices())})
        pitch = min(b - a for a, b in zip(xs, xs[1:]) if b - a > 10)
        n = round(q.GetWidth() / pitch)
        assert n in range(21, 178, 4), (case, pitch, n)
        at = q.GetPosition()
        angle = math.radians(case['angle'])
        rows = []
        for y in range(n):
            row = ''
            for x in range(n):
                dx, dy = (x + .5) * 6 / n - 3, 3 - (y + .5) * 6 / n
                if case['layer'].startswith('B.'):
                    dx = -dx
                point = p.VECTOR2I(
                    at.x + p.FromMM(dx * math.cos(angle) - dy * math.sin(angle)),
                    at.y - p.FromMM(dx * math.sin(angle) + dy * math.cos(angle)))
                row += str(int(poly.Contains(point)) ^ int(case['knockout']))
            rows.append(row)
        copies = [([(8, i) for i in range(6)] + [(8, 7), (8, 8), (7, 8)] +
                   [(14-i, 8) for i in range(9, 15)]),
                  ([(n-1-i, 8) for i in range(8)] +
                   [(8, n-15+i) for i in range(8, 15)])]
        bits = [sum(int(rows[y][x]) << i for i, (x, y) in enumerate(coords))
                for coords in copies]
        assert bits[0] == bits[1], (case, bits)
        matches = []
        for ecc, value in dict(L=1, M=0, Q=3, H=2).items():
            for mask in range(8):
                data = (value << 3) | mask
                rem = data
                for _ in range(10):
                    rem = (rem << 1) ^ ((rem >> 9) * 0x537)
                if (((data << 10) | rem) ^ 0x5412) == bits[0]:
                    matches.append((ecc, mask))
        assert len(matches) == 1 and matches[0][0] == case['ecc'], (case, matches)
        observations.append(dict(**case, version=(n-17)//4, mask=matches[0][1],
                                 format_bits=bits[0], rows=rows))
    output.write_text(json.dumps(observations, indent=2) + '\n')
    print([(c['version'], c['ecc'], c['mask']) for c in observations])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('board', type=Path)
    parser.add_argument('--write-only', action='store_true')
    parser.add_argument('--measurements', type=Path)
    args = parser.parse_args()
    write_board(args.board)
    if not args.write_only:
        if args.measurements is None:
            parser.error('--measurements is required for the polygon probe')
        probe(args.board, args.measurements)
