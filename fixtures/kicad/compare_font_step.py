#!/usr/bin/env python3
"""Compare a package to our saved CC0 KiCad 10.0.8 STEP glyph measurements.

Usage: compare_font_step.py manifest.json embedded-font-probe-step.json
Requires Shapely. Reference rings are sampled by the KiCad STEP harness at
0.0005 mm chord tolerance. We compare boundaries, including holes, both ways.
"""
import json
import sys

from shapely.geometry import Polygon, box
from shapely.ops import unary_union


def compare(manifest, measurements):
    ink = unary_union([
        Polygon(area['outer'], area.get('holes', []))
        for overlay in manifest['overlays']
        if overlay['kind'] == 'silkscreen' and overlay['side'] == 'top'
        for area in overlay['areas']
    ])
    rows = []
    for row in measurements:
        x, y = row['at']
        # Our probe spaces texts 20 mm horizontally and 14 mm vertically.
        actual = ink.intersection(box(x - 1, -y - 7, x + 15, -y + 7))
        rings = row['step_rings']
        reference = Polygon(rings[0], rings[1:])
        error = actual.boundary.hausdorff_distance(reference.boundary)
        rows.append(dict(text=row['text'], size=row['size'], bold=row['bold'],
                         italic=row['italic'], error_mm=error))
    return rows


if __name__ == '__main__':
    with open(sys.argv[1]) as source:
        manifest = json.load(source)
    with open(sys.argv[2]) as source:
        measurements = json.load(source)
    print(json.dumps(compare(manifest, measurements), indent=2))
