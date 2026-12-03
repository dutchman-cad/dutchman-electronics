"""Original CC0 polygons that isolate the STEP writer's minimum arc sweep."""
import math
import sys
from pathlib import Path

SWEEPS = [9, 10, 11, 12.49, 12.5, 12.51, 13, 20]


def build(path):
    lines = ['(kicad_pcb (version 20260206) (generator "pcbnew")',
             '(general (thickness 1.6))',
             '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))',
             '(gr_rect (start 100 90) (end 160 210) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))']
    for row, sweep in enumerate(SWEEPS):
        for layer, x in [('F.Cu', 115), ('F.SilkS', 145)]:
            y = 105 + row*14
            points = [(x+10*math.sin(math.radians(sweep*(i/5-.5))),
                       y-10*math.cos(math.radians(sweep*(i/5-.5)))) for i in range(6)]
            points.append((x,y))
            pts = ' '.join(f'(xy {px:.6f} {py:.6f})' for px,py in points)
            lines.append(f'(gr_poly (pts {pts}) (stroke (width 0) (type default)) (fill yes) (layer "{layer}"))')
    Path(path).write_text('\n'.join(lines)+'\n)\n')

if __name__ == '__main__':
    build(sys.argv[1])
