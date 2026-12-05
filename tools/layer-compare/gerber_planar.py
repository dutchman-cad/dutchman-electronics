"""We read the measured X2 subset as polygons, without a display drawing budget.

Sources: docs/gerber-sources.md and our CC0 fixture exports. This is a
measurement reader, not a general Gerber importer. Unknown geometry is an error.
"""
import math
import re


def read_layer(text):
    from shapely import affinity
    from shapely.geometry import GeometryCollection, Point, LineString, Polygon, box
    from shapely.ops import unary_union
    empty = GeometryCollection()
    apertures, macros = {}, {}
    selected, function, dark = None, '', True
    position, region, contours = (0., 0.), None, []
    image, pending = empty, []
    # 256 segments per circle: maximum chord error 0.000076 mm at r=1 mm.
    def circle(x, y, r):
        return Point(x, y).buffer(r, quad_segs=64)
    def flush():
        nonlocal image, pending
        if pending:
            shape = unary_union(pending)
            image = image.union(shape) if dark else image.difference(shape)
            pending = []
    def emit(shape):
        if not shape.is_empty:
            if not shape.is_valid:
                raise ValueError('invalid Gerber polygon; no repair accepted')
            pending.append(shape)
    if '%FSLAX46Y46*%' not in text or '%MOMM*%' not in text:
        raise ValueError('measurement reader requires absolute 4.6 mm coordinates')
    tokens = list(re.finditer(r'%[^%]*%|[^%*]+\*', text))
    end = 0
    for match in tokens:
        if text[end:match.start()].strip():
            raise ValueError('unparsed Gerber input')
        end = match.end()
    if text[end:].strip():
        raise ValueError('unparsed Gerber input')
    for match in tokens:
        token = match.group()
        token = token.strip()
        if token.startswith('%AM'):
            name, *primitives = token[3:-1].split('*')
            macros[name] = [p.strip() for p in primitives if p.strip()]
            continue
        command = token.strip('%').rstrip('*').strip()
        if command.startswith('TA.AperFunction,'):
            function = command.split(',', 1)[1]
        elif command in ('TD', 'TD.AperFunction'):
            function = ''
        elif command.startswith('ADD'):
            match = re.fullmatch(r'ADD(\d+)([^,]+),(.+)', command)
            if not match:
                raise ValueError(f'unsupported aperture: {command}')
            code, kind, args = match.groups()
            values = [float(v) for v in args.split('X')]
            if kind == 'C' and len(values) == 1:
                shape = circle(0, 0, values[0]/2)
            elif kind == 'R' and len(values) == 2:
                w, h = values
                shape = box(-w/2, -h/2, w/2, h/2)
            elif kind == 'O' and len(values) == 2:
                w, h = values
                a, b = ((-(w-h)/2, 0), ((w-h)/2, 0)) if w >= h else ((0, -(h-w)/2), (0, (h-w)/2))
                shape = LineString([a, b]).buffer(min(w, h)/2, quad_segs=64)
            elif kind in macros and len(values) == 1:
                shape = empty
                for primitive in macros[kind]:
                    fields = primitive.replace('$1', str(values[0])).split(',')
                    if fields[0:2] != ['4', '1']:
                        raise ValueError('only dark outline macros are measured')
                    count = int(fields[2])
                    xy = list(map(float, fields[3:-1]))
                    if len(xy) != 2 * (count+1):
                        raise ValueError('macro outline count mismatch')
                    polygon = Polygon(list(zip(xy[::2], xy[1::2])))
                    shape = shape.union(affinity.rotate(polygon, float(fields[-1]), origin=(0, 0)))
            else:
                raise ValueError(f'unsupported aperture: {command}')
            apertures[int(code)] = (shape, kind, values, function)
        elif command in ('LPD', 'LPC'):
            flush()
            dark = command == 'LPD'
        elif command == 'G36':
            if region is not None:
                raise ValueError('nested region')
            region, contours = [], []
        elif command == 'G37':
            if region is None:
                raise ValueError('region end without start')
            if region:
                contours.append(region)
            # Region contours use even/odd fill, not independent dark unions.
            shape = empty
            for contour in contours:
                polygon = Polygon(contour)
                if not polygon.is_valid:
                    # Exporters join a fill's holes to its outline with zero-width
                    # cut-in lines, so a contour may touch itself; we keep the
                    # filled polygons and drop the zero-area cut lines.
                    from shapely.validation import make_valid
                    fixed = make_valid(polygon)
                    parts = [g for g in getattr(fixed, 'geoms', [fixed])
                             if g.geom_type in ('Polygon', 'MultiPolygon')]
                    if not parts:
                        raise ValueError('invalid region contour')
                    polygon = unary_union(parts)
                shape = shape.symmetric_difference(polygon)
            emit(shape)
            region = None
        elif re.fullmatch(r'D\d+', command):
            selected = int(command[1:])
            if selected not in apertures:
                raise ValueError('unknown selected aperture')
        elif re.fullmatch(r'(?:X-?\d+)?(?:Y-?\d+)?D0[123]', command):
            match = re.fullmatch(r'(?:X(-?\d+))?(?:Y(-?\d+))?D0([123])', command)
            x, y, operation = match.groups()
            dest = (int(x)/1e6 if x is not None else position[0],
                    int(y)/1e6 if y is not None else position[1])
            if region is not None:
                if operation == '2':
                    if region:
                        contours.append(region)
                    region = [dest]
                elif operation == '1':
                    region.append(dest)
                else:
                    raise ValueError('flash inside region')
            elif operation != '2':
                shape, kind, values, _ = apertures[selected]
                if operation == '3':
                    emit(affinity.translate(shape, *dest))
                elif kind == 'C':
                    emit(LineString([position, dest]).buffer(values[0]/2, quad_segs=64))
                else:
                    raise ValueError('noncircular drawing aperture')
            position = dest
        elif (command.startswith(('TF.', 'TO.', 'G04')) or
              command in ('FSLAX46Y46', 'MOMM', 'G01', 'M02')):
            pass
        else:
            raise ValueError(f'unsupported Gerber command: {command}')
    if region is not None:
        raise ValueError('unterminated region')
    flush()
    return image


def reference_layers(folder, caps):
    """We clip copper/mask to the board and ink to the remaining mask coat."""
    result = {}
    for path in sorted(folder.iterdir()):
        if path.suffix == '.gbrjob':
            continue
        text = path.read_text()
        match = re.search(r'%TF.FileFunction,(Copper,L\d+|Soldermask|Legend),(Top|Bot)\*%', text)
        if not match:
            if '%TF.FileFunction,Profile,' in text:
                continue
            raise ValueError(f'unclassified Gerber layer: {path.name}')
        role, side = match.groups()
        side = 'top' if side == 'Top' else 'bottom'
        kind = 'copper' if role.startswith('Copper') else {'Soldermask': 'mask', 'Legend': 'silkscreen'}[role]
        key = (kind, side, 0)
        if key in result:
            raise ValueError('duplicate Gerber layer')
        raw = read_layer(text)
        domain = caps[side]
        result[key] = domain.difference(raw) if kind == 'mask' else raw.intersection(domain)
    # An omitted mask export has no openings, just like an empty mask file.
    # Keep the full drilled cap so ink on that side remains visible.
    for side, domain in caps.items():
        result.setdefault(('mask', side, 0), domain)
    for key in list(result):
        if key[0] == 'silkscreen':
            mask = result[('mask', key[1], 0)]
            result[key] = result[key].intersection(mask)
    return result
