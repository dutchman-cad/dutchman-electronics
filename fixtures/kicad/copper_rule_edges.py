"""Measure exported copper wires with OCP; compare endpoints to raw copper vertices.

Run with a Python environment containing cadquery-ocp. Writes JSON to --out;
OpenCascade diagnostic messages may also appear on stdout. All edges, including
both faces of each sheet, are retained with their face and wire indices.
"""
import argparse
import json
import math
from pathlib import Path
import sys


def segment_distance(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    length2 = dx * dx + dy * dy
    t = max(0, min(1, ((p[0]-a[0])*dx + (p[1]-a[1])*dy)/length2)) if length2 else 0
    return math.hypot(p[0]-a[0]-t*dx, p[1]-a[1]-t*dy)


def endpoint_matches(point, rings):
    matches = []
    for r, ring in enumerate(rings):
        pts = ring['points']
        for i, p in enumerate(pts):
            if math.dist(point[:2], p) <= 0.000002:
                matches.append(dict(ring=r, vertex=i,
                                    neighbor_chord_distance_mm=segment_distance(p, pts[i-1], pts[(i+1) % len(pts)])))
    return matches


def measure(path, raw):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools/layer-compare'))
    from step_support import Step, label_name
    from OCP.BRepAdaptor import BRepAdaptor_Curve, BRepAdaptor_Surface
    from OCP.BRepTools import BRepTools_WireExplorer
    from OCP.GeomAbs import GeomAbs_Circle, GeomAbs_Plane
    from OCP.TopAbs import TopAbs_FACE, TopAbs_WIRE
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS
    step = Step(str(path))
    result = []
    labels = []
    for root in step.free():
        labels.extend(step.children(root) or [root])
    for label in labels:
        name = label_name(step.referred(label)) or label_name(label)
        # Export component names are retained in the report, even if the export
        # uses an unfamiliar spelling. Only horizontal faces can have XY wires.
        faces = TopExp_Explorer(step.shape(label), TopAbs_FACE)
        face_index = 0
        while faces.More():
            face = TopoDS.Face(faces.Current())
            surface = BRepAdaptor_Surface(face)
            if surface.GetType() == GeomAbs_Plane and abs(surface.Plane().Axis().Direction().Z()) > 0.999999:
                wires = TopExp_Explorer(face, TopAbs_WIRE)
                wire_index = 0
                while wires.More():
                    edges = BRepTools_WireExplorer(TopoDS.Wire(wires.Current()))
                    wire = dict(component=name, face=face_index, wire=wire_index, edges=[])
                    while edges.More():
                        curve = BRepAdaptor_Curve(edges.Current())
                        first, last = curve.FirstParameter(), curve.LastParameter()
                        a, b = curve.Value(first), curve.Value(last)
                        p, q = [a.X(), a.Y(), a.Z()], [b.X(), b.Y(), b.Z()]
                        edge = dict(kind=str(curve.GetType()), start=p, end=q,
                                    start_raw=endpoint_matches(p, raw['rings']),
                                    end_raw=endpoint_matches(q, raw['rings']))
                        if curve.GetType() == GeomAbs_Circle:
                            circle = curve.Circle()
                            center = circle.Location()
                            edge.update(center=[center.X(), center.Y(), center.Z()],
                                        radius_mm=circle.Radius(), sweep_rad=abs(last-first))
                        wire['edges'].append(edge)
                        edges.Next()
                    result.append(wire)
                    wire_index += 1
                    wires.Next()
            face_index += 1
            faces.Next()
    if not result:
        raise RuntimeError(f'No horizontal face wires in {path}')
    return result


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('directory', type=Path)
    ap.add_argument('--out', type=Path, required=True)
    args = ap.parse_args()
    result = {}
    for path in sorted(args.directory.glob('copper-rule-*.step')):
        raw = json.loads(path.with_suffix('.raw.json').read_text())
        result[path.stem] = dict(raw=raw, wires=measure(path, raw))
    if not result:
        raise SystemExit('No probe exports found')
    args.out.write_text(json.dumps(result, indent=2) + '\n')
