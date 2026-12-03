"""Dependency-free matching, pose measurements and Markdown body reports."""
import math

IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]


def product_name(instance, product, inherited=''):
    """We use meaningful instance/product names through numeric STEP wrappers."""
    for name in (instance, product):
        if (name and not name.isdigit() and not name.startswith('=>')
                and not name.lower().startswith('open cascade step translator')
                and name.lower() not in ('opencascade', 'extruded', 'sphere', 'cylinder')):
            return name
    return inherited


def center(bounds):
    return tuple((bounds[i] + bounds[i + 3]) / 2 for i in range(3))


def match_items(reference, package):
    """Names are authoritative. Only unnamed references use nearest body center.

    Global shortest pairs give a deterministic one-to-one fallback; equal distances
    are ambiguous and require names rather than an arbitrary successful verdict.
    """
    pairs, remaining = [], set(range(len(package)))
    unnamed = []
    for a in reference:
        if not a.get('name'):
            unnamed.append(a)
            continue
        candidates = [i for i in remaining if package[i]['name'] == a['name']]
        if len(candidates) > 1:
            raise ValueError('duplicate body name: ' + a['name'])
        i = candidates[0] if candidates else None
        pairs.append((a, package[i] if i is not None else None, 'name'))
        if i is not None:
            remaining.remove(i)
    while unnamed and remaining:
        choices = sorted((math.dist(center(a['bbox']), center(package[i]['bbox'])), j, i)
                         for j, a in enumerate(unnamed) for i in remaining)
        distance, j, i = choices[0]
        if any(abs(d - distance) < 1e-9 and (jj == j or ii == i)
               for d, jj, ii in choices[1:]):
            raise ValueError('ambiguous nearest body placement; use named STEP instances')
        pairs.append((unnamed.pop(j), package[i], 'nearest body center'))
        remaining.remove(i)
    pairs.extend((a, None, 'unmatched') for a in unnamed)
    pairs.extend((None, package[i], 'unmatched') for i in sorted(remaining))
    return pairs


def pose_delta(a, b):
    if len(a) != 12 or len(b) != 12 or not all(math.isfinite(v) for v in a + b):
        raise ValueError('placement must be a finite row-major 3x4 rigid transform')
    for matrix in (a, b):
        for i in range(3):
            for j in range(3):
                dot = sum(matrix[i*4+k]*matrix[j*4+k] for k in range(3))
                if abs(dot - (1 if i == j else 0)) > 1e-6:
                    raise ValueError('placement rotation is not orthonormal')
        det = (matrix[0]*(matrix[5]*matrix[10]-matrix[6]*matrix[9])
               - matrix[1]*(matrix[4]*matrix[10]-matrix[6]*matrix[8])
               + matrix[2]*(matrix[4]*matrix[9]-matrix[5]*matrix[8]))
        if abs(det - 1) > 1e-6:
            raise ValueError('placement rotation is not proper')
    position = math.dist([a[i] for i in (3, 7, 11)], [b[i] for i in (3, 7, 11)])
    trace = sum(a[i*4+j]*b[i*4+j] for i in range(3) for j in range(3))
    rotation = math.degrees(math.acos(max(-1, min(1, (trace - 1)/2))))
    return position, rotation


def component_row(a, b, method):
    row = dict(item=(a or b).get('name') or 'unnamed body', measurement='component', match=method)
    if a is None or b is None:
        return dict(row, result='FAIL', cause='body missing in package' if b is None else 'extra package body')
    box_delta = max(abs(x-y) for x, y in zip(a['bbox'], b['bbox']))
    position, rotation = pose_delta(a['pose'], b['pose'])
    ok = position <= .01 and rotation <= .1 and box_delta <= .01
    row.update(ref_bbox=a['bbox'], mod_bbox=b['bbox'], ref_pose=a['pose'], mod_pose=b['pose'], position_mm=position,
               rotation_deg=rotation, bbox_mm=box_delta,
               result='PASS' if ok else 'FAIL', cause=method)
    return row


def table(results):
    def cell(v):
        if isinstance(v, float):
            v = f'{v:.6f}'
        return str(v).replace('|', '\\|').replace('\n', ' ')
    lines = ['| board | body | measurement | distance mm | position mm | rotation deg | result | details |',
             '|---|---|---|---|---|---|---|---|']
    for result in results:
        for row in result.get('body_rows', []):
            details = row.get('cause', '')
            for key in ('ref_bbox', 'mod_bbox', 'ref_value', 'mod_value'):
                if key in row:
                    value = row[key]
                    if value is None:
                        continue
                    if isinstance(value, (tuple, list)):
                        value = '(' + ', '.join(f'{v:.6f}' for v in value) + ')'
                    elif isinstance(value, float):
                        value = f'{value:.6f}'
                    details += ('; ' if details else '') + f'{key}={value}'
            lines.append('| ' + ' | '.join(cell(v) for v in (
                result['board'], row['item'], row['measurement'], row.get('distance_mm', row.get('bbox_mm', '-')),
                row.get('position_mm', '-'), row.get('rotation_deg', '-'), row['result'], details)) + ' |')
        for note in result.get('notes', []) + ([result['error']] if result.get('error') else []):
            lines.append('| ' + cell(result['board']) + ' | - | - | - | - | - | ERROR | ' + cell(note) + ' |')
    return '\n'.join(lines) + '\n'
