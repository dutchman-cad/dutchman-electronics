#!/usr/bin/env python3
"""We compare our Altium packages layer by layer with Altium's own Gerber X2.

Altium's STEP export carries no layers, so its Gerber X2 is the layer reference.
See docs/altium-gerber-layers.md for the method and the measured results.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

import gerber_planar
import cutout_pullback
import slot_end

ROOT = Path(__file__).resolve().parents[2]
BOARDS = ROOT / 'crates/altium-pcbdoc/tests/boards'
GERBER_SET = ROOT / 'crates/gerber/tests/boards/altium-all-features'
SINGLE = ROOT / 'crates/altium-pcbdoc/tests/gerber'
# Pads added to all-features after its .GP1/.GP2 planes were exported (step 15 in
# the boards' README): OCT, RND and SQH. We also measure with these windows removed.
LATER_PADS = ((28.3, 8.7), (34.1, 6.7), (39.6, 4.9))
LATER_PAD_RADIUS = 2.0
# Single-layer references: (board, file, layer for files without a FileFunction,
# centers of pads added after the export). Plain Gerber files carry no X2 layer
# attribute, so their layer is the one the folder's README states.
SINGLES = (
    ('all-features', 'all-features.GP1', ('copper', 'inner', 1), LATER_PADS),
    ('all-features', 'all-features.GP2', ('copper', 'inner', 2), LATER_PADS),
    ('plane-polygon-connect', 'plane-polygon-connect.GP1', ('copper', 'inner', 1), ()),
    ('text-frames', 'text-frames_Legend_Top.gbr', None, ()),
    ('text-frames-2', 'text-frames-2_Legend_Top.gbr', None, ()),
    ('text-frames-3', 'text-frames-3_Legend_Top.gbr', None, ()),
)
# Ink area below this, in mm2, is numerical noise rather than ink left out.
OMITTED_NOISE = 1e-6


def classify(attributes):
    """We classify a layer by its X2 FileFunction, never by its file name.

    Returns (kind, side, number); the number is the copper layer's place in the
    stack and 0 otherwise.
    """
    function = attributes.get('FileFunction')
    if function is None:
        raise ValueError('Gerber file has no FileFunction')
    fields = function.split(',')
    sides = {'Top': 'top', 'Bot': 'bottom', 'Inr': 'inner'}
    if fields[0] == 'Copper' and len(fields) >= 3 and re.fullmatch(r'L\d+', fields[1]) \
            and fields[2] in sides:
        side = sides[fields[2]]
        return 'copper', side, int(fields[1][1:]) if side == 'inner' else 0
    if fields[0] in ('Soldermask', 'Legend', 'Paste') and len(fields) >= 2 \
            and fields[1] in ('Top', 'Bot'):
        kind = {'Soldermask': 'mask', 'Legend': 'silkscreen', 'Paste': 'paste'}[fields[0]]
        return kind, sides[fields[1]], 0
    if fields[0] == 'Profile':
        return 'profile', '', 0
    if fields[0] in ('Plated', 'NonPlated') and fields[-1] == 'Drill':
        return 'drill', 'plated' if fields[0] == 'Plated' else 'nonplated', 0
    raise ValueError(f'unsupported FileFunction: {function}')


def inner_index(keys):
    """We number inner copper 1, 2, ... from the top, whatever the stack numbers are."""
    return {key: index for index, key in enumerate(sorted(keys), 1)}


def read_set(folder):
    """We read every Gerber file of one export set, keyed by its FileFunction."""
    layers = {}
    for path in sorted(folder.glob('*.gbr')):
        text = path.read_text(encoding='utf-8')
        attributes = gerber_planar.file_attributes(text)
        key = classify(attributes)
        if key[0] == 'paste':
            continue  # The package has no paste overlay.
        if key in layers:
            raise ValueError(f'duplicate Gerber layer: {key}')
        record = {}
        image = gerber_planar.read_layer(text, record)
        layers[key] = dict(image=image, polarity=attributes.get('FilePolarity', 'Positive'),
                           flashes=record.get('flashes', []), paths=record.get('paths', []),
                           file=path.name)
    return layers


def board_outline(paths):
    """We fill the largest closed loop of the profile's drawn centerlines."""
    from shapely.geometry import LineString, Polygon
    from shapely.ops import polygonize, unary_union
    lines = unary_union([LineString(p) for p in paths if len(p) > 1])
    faces = [Polygon(face.exterior) for face in polygonize(lines)]
    if not faces:
        raise ValueError('the profile has no closed outline')
    outline = max(faces, key=lambda face: face.area)
    if any(not outline.buffer(1e-6).contains(face) for face in faces):
        raise ValueError('the profile has more than one outline')
    return outline


def drilled_domains(outline, nonplated, plated_flashes, openings):
    """We cut the outline where our Altium overlays are cut.

    Pad holes and cutouts cut every layer. A via hole cuts inner copper, and an
    outer face only where the mask opens over it: a tented via side stays whole.
    ``openings`` maps top and bottom to the Gerber mask openings.
    """
    from shapely.geometry import Point
    from shapely.ops import unary_union
    vias, pads = [], []
    for center, function, shape in plated_flashes:
        (vias if function.startswith('ViaDrill') else pads).append((Point(center), shape))
    through = [shape for _, shape in pads] + [nonplated]
    domains = dict(inner=outline.difference(unary_union(through + [s for _, s in vias])))
    counts = dict(pad_holes=len(pads), via_holes=len(vias))
    for side in ('top', 'bottom'):
        opened = [shape for center, shape in vias if openings[side].covers(center)]
        counts[f'open_vias_{side}'] = len(opened)
        domains[side] = outline.difference(unary_union(through + opened))
    return domains, counts


def material(image, polarity, outline):
    """We turn a negative image (planes, solder mask) into the material it leaves."""
    if polarity not in ('Positive', 'Negative'):
        raise ValueError(f'unsupported file polarity: {polarity}')
    return image if polarity == 'Positive' else outline.difference(image)


def compare(reference, module, domain, measure):
    """We apply the KiCad comparison's limits and keep both clipped shapes."""
    from gerber_reference import planar_check
    from shapely.geometry import GeometryCollection
    reference = reference if reference is not None else GeometryCollection()
    module = module if module is not None else GeometryCollection()
    row = planar_check(reference, module, domain, measure)
    return row, reference.intersection(domain), module.intersection(domain)


def legend_check(ink, module, openings, domain, measure):
    """We compare ink after cutting it at the mask openings, as our overlays do.

    Ink the Gerber draws over openings is left out of our package on purpose. We
    report it: such a layer is STATED, never PASS, when the rest agrees.
    """
    row, a, b = compare(ink.difference(openings), module, domain, measure)
    omitted = ink.intersection(domain).intersection(openings).area
    uncut, _, _ = compare(ink, module, domain, measure)
    row.update(omitted_mm2=omitted, uncut=uncut)
    if omitted > OMITTED_NOISE:
        row['cause'] = (f'stated difference: the Gerber draws {omitted:.6f} mm2 of ink over mask '
                        'openings that our package leaves out'
                        + ('; ' + row['cause'] if row.get('cause') else ''))
        if row['result'] == 'PASS':
            row['result'] = 'STATED'
    return row, a, b


def package_layers(package):
    """We unite each kind and side of the package's overlays."""
    import geometry as g
    manifest, bodies = g.package_bodies(package)
    boards = [body for body in bodies if body['name'] == 'Board']
    if len(boards) != 1:
        raise ValueError('expected one package Board')
    bottom, top = g.board_caps(boards[0])
    mods = g.mod_layers(manifest)
    inner = sorted((key for key in mods if key[:2] == ('copper', 'inner')),
                   key=lambda key: -mods[key]['zmax'])
    result = {('copper', 'inner', i): mods[key]['geom'] for i, key in enumerate(inner, 1)}
    for key, value in mods.items():
        if key[1] != 'inner':
            result[key] = value['geom']
    for side in ('top', 'bottom'):
        # Ink is split over copper and laminate like the mask; we close the same seams.
        count = sum(o['kind'] == 'silkscreen' and o['side'] == side
                    for o in manifest.get('overlays', []))
        key = ('silkscreen', side, 0)
        if count > 1 and result.get(key) is not None:
            result[key] = g.close_mask_partition_gaps(result[key])
    return result, dict(top=top, bottom=bottom)


def label(key):
    kind, side, number = key
    return f'{kind} {side} {number}' if side == 'inner' else f'{kind} {side}'


def finish_row(rows, name, board, reference, row, a, b, output, measure):
    """We keep signed difference polygons and the Hausdorff witness of every FAIL."""
    from difference_polygons import differences
    row = dict(board=board, reference=reference, layer=name, **row)
    if row['result'] == 'FAIL':
        result = differences(a, b, measure)
        result.update(layer=name, board=board, reference=reference)
        folder = output / 'differences'
        folder.mkdir(parents=True, exist_ok=True)
        file = folder / (re.sub(r'[^A-Za-z0-9.-]+', '-', f'{board}-{reference}-{name}') + '.geojson')
        file.write_text(json.dumps(result, indent=2, allow_nan=False) + '\n')
        row.update(worst=result['worst'], difference_file=str(file.relative_to(output)),
                   largest=[f['properties'] for f in result['features'][:5]])
    rows.append(row)
    print(f"{board} {reference} {name}: {row['result']}", flush=True)


def build_package(module, board, output):
    package = output / 'packages' / board
    if not package.exists():
        package.parent.mkdir(parents=True, exist_ok=True)
        env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
                   DUTCHMAN_ELECTRONICS_KICAD='none', DUTCHMAN_NO_DOWNLOADS='1')
        command = [str(module), 'read', str(BOARDS / f'{board}.PcbDoc'), '--out', str(package),
                   '--json', '--copper', 'all', '--accept-overlay', 'laminate']
        reply = subprocess.run(command, capture_output=True, text=True, env=env, timeout=1800)
        (package.parent / f'{board}.reply.json').write_text(json.dumps(dict(
            command=command, exit=reply.returncode, stdout=reply.stdout,
            stderr=reply.stderr), indent=2) + '\n')
        reply.check_returncode()
    return package


def measure_set(module, output, rows, notes):
    """We compare every copper, mask and overlay layer of the all-features export set."""
    import geometry as g
    from shapely.geometry import GeometryCollection
    gerbers = read_set(GERBER_SET)
    package, caps = package_layers(build_package(module, 'all-features', output))
    outline = board_outline(gerbers[('profile', '', 0)]['paths'])
    empty = GeometryCollection()
    nonplated = gerbers.get(('drill', 'nonplated', 0), {}).get('image', empty)
    plated = gerbers[('drill', 'plated', 0)]['flashes']
    openings = {}
    for side in ('top', 'bottom'):
        mask = gerbers[('mask', side, 0)]
        openings[side] = outline.difference(
            material(mask['image'], mask['polarity'], outline))
    domains, counts = drilled_domains(outline, nonplated, plated, openings)
    notes.append('drills from the X2 drill files: ' + json.dumps(counts))
    reference = 'X2 set'
    # The drilled cap itself: outline, cutouts and every hole against our board solid.
    for side in ('top', 'bottom'):
        row, a, b = compare(domains['inner'], caps[side], outline, g.edge_distances)
        finish_row(rows, f'board {side}', 'all-features', reference, row, a, b, output,
                   g.edge_distances)
    inner = inner_index(key for key in gerbers if key[:2] == ('copper', 'inner'))
    expected = {('copper', 'inner', i) for i in inner.values()}
    expected |= {(kind, side, 0) for kind in ('copper', 'mask', 'silkscreen')
                 for side in ('top', 'bottom')}
    found = {('copper', 'inner', inner[key]) if key in inner else key: value
             for key, value in gerbers.items() if key[0] in ('copper', 'mask', 'silkscreen')}
    extra = {key for key, value in package.items()
             if key[0] in ('copper', 'mask', 'silkscreen') and value is not None} - set(found)
    if extra or expected - set(found):
        raise ValueError(f'layer sets differ: extra {sorted(extra)}, '
                         f'missing {sorted(expected - set(found))}')
    for key in sorted(found):
        layer = found[key]
        domain = domains[key[1]]
        shape = material(layer['image'], layer['polarity'], outline)
        if key[0] == 'silkscreen':
            row, a, b = legend_check(shape, package.get(key), openings[key[1]], domain,
                                     g.edge_distances)
        else:
            row, a, b = compare(shape, package.get(key), domain, g.edge_distances)
        finish_row(rows, label(key), 'all-features', reference, row, a, b, output,
                   g.edge_distances)


def measure_singles(module, output, rows):
    """We compare the single-layer references, clipped to the package's drilled cap."""
    import geometry as g
    from shapely.geometry import Point
    from shapely.ops import unary_union
    for board, name, declared, later in SINGLES:
        text = (SINGLE / name).read_text(encoding='utf-8')
        attributes = gerber_planar.file_attributes(text)
        if 'FileFunction' in attributes:
            key = classify(attributes)
            if key[:2] == ('copper', 'inner'):
                raise ValueError(f'{name}: inner stack position must be declared')
        elif declared is not None:
            key = declared
        else:
            raise ValueError(f'{name}: no FileFunction and no declared layer')
        package, caps = package_layers(build_package(module, board, output))
        domain = caps['bottom' if key[1] == 'bottom' else 'top']
        shape = material(gerber_planar.read_layer(text),
                         attributes.get('FilePolarity', 'Positive'), domain)
        row, a, b = compare(shape, package.get(key), domain, g.edge_distances)
        finish_row(rows, label(key), board, name, row, a, b, output, g.edge_distances)
        if later:
            windows = unary_union([Point(c).buffer(LATER_PAD_RADIUS) for c in later])
            row, a, b = compare(shape, package.get(key), domain.difference(windows),
                                g.edge_distances)
            finish_row(rows, label(key) + ' outside later pads', board, name, row, a, b, output,
                       g.edge_distances)


def number(value, digits=6):
    return '-' if value is None else f'{value:.{digits}f}'


def table(rows):
    text = ('| board | reference | layer | Gerber mm² | package mm² | net area diff % | '
            'Hausdorff mm | result | note |\n|---|---|---|---:|---:|---:|---:|---|---|\n')
    for row in rows:
        text += (f"| {row['board']} | {row['reference']} | {row['layer']} | "
                 f"{number(row.get('ref_area'))} | {number(row.get('mod_area'))} | "
                 f"{number(row.get('area_diff_pct'))} | {number(row.get('hausdorff_mm'))} | "
                 f"{row['result']} | {row.get('cause', '')} |\n")
    return text


def run(module, output):
    if output.exists() and any(output.iterdir()):
        raise ValueError('output folder is not empty; choose a fresh one')
    output.mkdir(parents=True, exist_ok=True)
    rows, notes, errors = [], [], []
    measurements = {path.name: cutout_pullback.measure(path.read_text())
                    for path in sorted(GERBER_SET.glob("*Copper_Plane*.gbr"))}
    for task in (lambda: measure_set(module, output, rows, notes),
                 lambda: measure_singles(module, output, rows)):
        try:
            task()
        except Exception as error:
            errors.append(f'{type(error).__name__}: {error}')
            print('ERROR ' + errors[-1], flush=True)
    report = dict(module_sha256=hashlib.sha256(module.read_bytes()).hexdigest(),
                  notes=notes, errors=errors, rows=rows, cutout_pullback=measurements,
                  slot_end={path.name: slot_end.measure(path.read_text())
                            for path in sorted(GERBER_SET.glob("*Copper_Plane*.gbr"))})
    (output / 'results.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    text = ('# Altium Gerber X2 layer comparison\n\nPASS requires net area difference '
            '≤ 0.5% and boundary Hausdorff ≤ 0.01 mm. STATED: those limits hold, '
            'but the Gerber draws ink our package leaves out on purpose.\n\n' + table(rows))
    text += ''.join(f'\n- {note}' for note in notes + errors) + '\n'
    (output / 'results.md').write_text(text)
    print(text)
    if errors:
        return 2
    return 1 if any(row['result'] == 'FAIL' for row in rows) else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('module', type=Path, help='the dutchman-electronics release binary')
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    return run(args.module.resolve(), args.output.resolve())


if __name__ == '__main__':
    raise SystemExit(main())
