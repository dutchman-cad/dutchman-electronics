"""Our original CC0 Bezier probes, specified directly in page millimeters."""
from pathlib import Path
import sys

# Control points relative to each row origin; change one property at a time.
PROBES = [
    ('sweep', [(0,0),(4,-6),(8,6),(12,0)], .2),
    ('thin', [(0,0),(4,-6),(8,6),(12,0)], .1),
    ('wide', [(0,0),(4,-6),(8,6),(12,0)], .8),
    ('small', [(0,0),(1,-1.5),(2,1.5),(3,0)], .2),
    ('large', [(0,0),(8,-12),(16,12),(24,0)], .2),
    ('arch', [(0,0),(0,-6),(12,-6),(12,0)], .2),
    ('shallow', [(0,0),(4,-.3),(8,.3),(12,0)], .2),
    ('line', [(0,0),(4,0),(8,0),(12,0)], .2),
]

def build(path):
    rows = ['(kicad_pcb (version 20260206) (generator "pcbnew")',
            '(general (thickness 1.6))',
            '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))',
            '(setup (pad_to_mask_clearance 0))',
            '(gr_rect (start 100 90) (end 180 240) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))']
    for i, (_, points, width) in enumerate(PROBES):
        for layer, x in [('F.Cu', 110), ('F.SilkS', 150)]:
            pts = ' '.join(f'(xy {x+px} {105+18*i+py})' for px,py in points)
            rows.append(f'(gr_curve (pts {pts}) (stroke (width {width}) (type default)) (layer "{layer}"))')
    Path(path).write_text('\n'.join(rows) + '\n)\n')

if __name__ == '__main__':
    build(sys.argv[1])
