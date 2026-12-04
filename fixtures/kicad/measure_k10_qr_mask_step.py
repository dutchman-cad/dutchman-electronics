"""Measure CC0 STEP cell centers against independent raw polygon samples."""
import sys, json, math
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools/layer-compare'))
import geometry as g
from shapely.geometry import Point
root = Path(sys.argv[1])
stem = sys.argv[2] if len(sys.argv) > 2 else 'probes'
ref, _ = g.ref_layers(str(root / (stem + '.step')), stem)
raw = [json.loads(s) for s in (root / 'raw.jsonl').read_text().splitlines()]
for c in json.loads((root / 'cases.json').read_text()):
    size = c['size']
    angle = math.radians(c['angle'])
    y = c['y']
    n = 29 if c['name'] == 'long' else 21

    def sample(kind, side, x, mirror=False):
        geom = ref[kind, side, 0]['geom']
        cells = []
        for r in range(n):
            row = []
            for col in range(n):
                dx = (col + 0.5) * size / n - size / 2
                dy = size / 2 - (r + 0.5) * size / n
                if mirror:
                    dx = -dx
                pt = Point(x + dx * math.cos(angle) - dy * math.sin(angle), -y + dx * math.sin(angle) + dy * math.cos(angle))
                hit = geom.covers(pt)
                row.append(int(not hit if kind == 'mask' else hit))
            cells.append(row)
        return cells
    copper = next((a['rows'] for a in raw if a['x'] == 15 and a['y'] == y))
    result = dict(c)
    for side, x in [('top', 45), ('bottom', 75)]:
        cells = sample('mask', side, x, side == 'bottom')
        result[side] = {'count': sum(map(sum, cells)), 'extra': [(col, r) for r in range(n) for col in range(n) if cells[r][col] and (not copper[r][col])], 'missing': [(col, r) for r in range(n) for col in range(n) if copper[r][col] and (not cells[r][col])]}
    result['raw_count'] = sum(map(sum, copper))
    print(json.dumps(result), flush=True)
