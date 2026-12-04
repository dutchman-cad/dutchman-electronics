"""We audit package STEP topology without repairing or sewing imported geometry."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import sys


def ocp():
    # We keep imports lazy so report and discovery tests need no geometry install.
    from OCP import BRep, BRepCheck, BRepGProp, BOPAlgo, GProp, STEPControl
    from OCP import TopAbs, TopExp, TopoDS, TColStd
    try:
        from OCP.TopTools import TopTools_IndexedMapOfShape as ShapeMap
    except ImportError:
        from OCP.collections import IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher as ShapeMap
    try:
        Sequence = TColStd.TColStd_SequenceOfAsciiString
    except AttributeError:
        from OCP.collections import Sequence_TCollection_AsciiString as Sequence
    return locals()


def explore(api, shape, kind, avoid=None):
    explorer = (api['TopExp'].TopExp_Explorer(shape, kind) if avoid is None else
                api['TopExp'].TopExp_Explorer(shape, kind, avoid))
    seen = api['ShapeMap']()
    while explorer.More():
        current = explorer.Current()
        if not seen.Contains(current):
            seen.Add(current)
            yield current
        explorer.Next()


def mass(api, shape, kind):
    props = api['GProp'].GProp_GProps()
    getattr(api['BRepGProp'].BRepGProp, kind + 'Properties_s')(shape, props)
    value = props.Mass()
    if not math.isfinite(value):
        raise ValueError('nonfinite geometry measure')
    return value


def inspect_shape(api, shape, sheet=False, edge_mm=1e-6, face_mm2=1e-12):
    """We count defects per connected solid, shell, or standalone face."""
    abs_ = api['TopAbs']
    cast = api['TopoDS'].TopoDS
    edge_cast = getattr(cast, 'Edge', None) or cast.Edge_s
    tool = api['BRep'].BRep_Tool
    faces = list(explore(api, shape, abs_.TopAbs_FACE))
    shells = list(explore(api, shape, abs_.TopAbs_SHELL))
    edges = api['ShapeMap']()
    uses = Counter()
    for face in faces:
        # We count uses, including a seam's two uses on the same face.
        walker = api['TopExp'].TopExp_Explorer(face, abs_.TopAbs_EDGE)
        while walker.More():
            edge = edge_cast(walker.Current())
            if not tool.Degenerated_s(edge):
                uses[edges.Add(edge)] += 1
            walker.Next()
    free_edges = sum(n == 1 for n in uses.values())
    nonmanifold_edges = sum(n > 2 for n in uses.values())
    tiny_edges = sum(mass(api, edges.FindKey(i), 'Linear') < edge_mm
                     for i in range(1, edges.Extent() + 1))
    tiny_faces = sum(mass(api, face, 'Surface') < face_mm2 for face in faces)
    closed = [bool(tool.IsClosed_s(shell)) for shell in shells]
    analyzer = api['BOPAlgo'].BOPAlgo_ArgumentAnalyzer()
    analyzer.SetShape1(shape)
    # OCP exposes the mutable C++ mode reference as a Python property.
    analyzer.SelfInterMode = True
    analyzer.Perform()
    if analyzer.HasErrors():
        raise ValueError('self-intersection analysis could not complete')
    self_intersections = bool(analyzer.HasFaulty())
    valid = bool(api['BRepCheck'].BRepCheck_Analyzer(shape).IsValid())
    volume = None if sheet else mass(api, shape, 'Volume')
    defects = []
    if not valid:
        defects.append('brep_invalid')
    if not sheet and (not shells or not all(closed)):
        defects.append('open_shell')
    if not sheet and free_edges:
        defects.append('free_edges')
    if nonmanifold_edges:
        defects.append('nonmanifold_edges')
    if self_intersections:
        defects.append('self_intersections')
    if tiny_edges:
        defects.append('tiny_edges')
    if tiny_faces:
        defects.append('tiny_faces')
    if volume is not None and volume <= 0:
        defects.append('nonpositive_volume')
    return dict(kind='sheet' if sheet else 'solid', brep_valid=valid,
                closed_shells=closed, free_edges=free_edges,
                nonmanifold_edges=nonmanifold_edges, self_intersections=self_intersections,
                tiny_edges=tiny_edges, tiny_faces=tiny_faces, volume_mm3=volume,
                defects=defects)


def inspect_file(path, sheet=False, edge_mm=1e-6, face_mm2=1e-12):
    api = ocp()
    reader = api['STEPControl'].STEPControl_Reader()
    if int(reader.ReadFile(str(path))) != 1:
        raise ValueError('STEP reader rejected file')
    units = [api['Sequence']() for _ in range(3)]
    reader.FileUnits(*units)
    lengths = [units[0].Value(i).ToCString() for i in range(1, units[0].Length() + 1)]
    millimeters = bool(lengths) and all(u.lower() in ('millimetre', 'millimeter', 'mm')
                                      for u in lengths)
    if reader.TransferRoots() == 0:
        raise ValueError('STEP has no transferable roots')
    root = reader.OneShape()
    if root.IsNull():
        raise ValueError('STEP transferred a null shape')
    abs_ = api['TopAbs']
    solids = list(explore(api, root, abs_.TopAbs_SOLID))
    shells = list(explore(api, root, abs_.TopAbs_SHELL, abs_.TopAbs_SOLID))
    faces = list(explore(api, root, abs_.TopAbs_FACE, abs_.TopAbs_SHELL))
    shapes = [inspect_shape(api, shape, False, edge_mm, face_mm2) for shape in solids]
    shapes += [inspect_shape(api, shape, sheet, edge_mm, face_mm2) for shape in shells + faces]
    if not shapes:
        raise ValueError('STEP has no solids, shells, or faces')
    defects = [] if millimeters else ['units_not_mm']
    # A closed shell alone is not a declared solid unless a sheet was requested.
    if list(explore(api, root, abs_.TopAbs_EDGE, abs_.TopAbs_FACE)):
        defects.append('edges_without_faces')
    if list(explore(api, root, abs_.TopAbs_VERTEX, abs_.TopAbs_EDGE)):
        defects.append('vertices_without_edges')
    if shells and not sheet:
        defects.append('shell_without_solid')
    return dict(file=str(path), length_units=lengths, units_mm=millimeters,
                defects=defects, shapes=shapes)


def package_sources(manifest):
    sources = {}
    for model in manifest.get('models', []):
        sources[model['file']] = sorted({p.get('model_source', 'generated')
                                        for p in manifest.get('parts', [])
                                        if p.get('model') == model['id']})
    return sources


def check_package(package, sheets=(), edge_mm=1e-6, face_mm2=1e-12):
    package = Path(package)
    manifest = json.loads((package / 'manifest.json').read_text(encoding='utf-8'))
    sources = package_sources(manifest)
    files = set(p.relative_to(package).as_posix() for p in package.rglob('*')
                if p.is_file() and p.suffix.lower() in ('.step', '.stp'))
    files.update(m['file'] for m in manifest.get('models', [])
                 if Path(m['file']).suffix.lower() in ('.step', '.stp'))
    rows = []
    for filename in sorted(files):
        try:
            path = (package / filename).resolve()
            if not path.is_relative_to(package.resolve()):
                raise ValueError('model path leaves package')
            row = inspect_file(path, filename in sheets, edge_mm, face_mm2)
        except Exception as error:
            row = dict(defects=['read_or_analysis_error'], shapes=[], error=str(error))
        row.update(file=filename, model_sources=sources.get(filename, ['unreferenced']))
        if set(row['model_sources']) & {'embedded', 'file', 'project', 'kicad', 'user'}:
            row['note'] = 'Input model: inspect its provenance before attributing defects to the writer.'
        rows.append(row)
    return dict(package=str(package), defects=(['manifest_units_not_mm']
                if manifest.get('units') != 'mm' else []) + ([] if rows else ['no_step_files']),
                files=rows)


def counts(packages):
    kinds = Counter()
    files = 0
    for package in packages:
        kinds.update(package.get('defects', []))
        for row in package.get('files', []):
            files += 1
            kinds.update(row['defects'])
            for shape in row['shapes']:
                kinds.update(shape['defects'])
    return dict(files_checked=files, defects_by_kind=dict(sorted(kinds.items())))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('packages', nargs='+', type=Path)
    parser.add_argument('--json', required=True, type=Path)
    parser.add_argument('--sheet', action='append', default=[], help='explicit intended sheet filename')
    parser.add_argument('--tiny-edge-mm', type=float, default=1e-6)
    parser.add_argument('--tiny-face-mm2', type=float, default=1e-12)
    args = parser.parse_args(argv)
    try:
        ocp()
        for threshold in (args.tiny_edge_mm, args.tiny_face_mm2):
            if not math.isfinite(threshold) or threshold <= 0:
                raise ValueError('tiny-geometry thresholds must be positive and finite')
        packages = [check_package(p, args.sheet, args.tiny_edge_mm, args.tiny_face_mm2)
                    for p in args.packages]
        summary = counts(packages)
        args.json.write_text(json.dumps(dict(summary=summary, packages=packages),
                                        indent=2, allow_nan=False) + '\n', encoding='utf-8')
        print(json.dumps(summary))
        return int(bool(summary['defects_by_kind']))
    except Exception as error:
        print(f'STEP validity error: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
