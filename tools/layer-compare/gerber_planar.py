"""We read the measured X2 subset as polygons, without a display drawing budget.

Sources: docs/gerber-sources.md and our CC0 fixture exports. This is a
measurement reader, not a general Gerber importer. Unknown geometry is an error.
"""
import math
import re

# A full circle is drawn with this many segments, like the flashed circles.
CIRCLE_SEGMENTS = 256
# The most the two radii of an arc (to its start and to its end) may differ, in mm.
ARC_RADIUS_TOLERANCE = 0.002


def file_attributes(text):
    """We read file attributes, written as X2 commands or as `G04 #@!` comments."""
    return {name: value.strip() for name, value in
            re.findall(r'(?:%|G04 #@! )TF\.(\w+),([^*]*)\*', text)}


def arc_points(start, dest, offset, clockwise):
    """We sample a multi-quadrant arc; equal end points mean a full circle."""
    center = (start[0] + offset[0], start[1] + offset[1])
    r0 = math.hypot(start[0] - center[0], start[1] - center[1])
    r1 = math.hypot(dest[0] - center[0], dest[1] - center[1])
    if r0 <= 0 or abs(r0 - r1) > ARC_RADIUS_TOLERANCE:
        raise ValueError('inconsistent arc radius')
    a0 = math.atan2(start[1] - center[1], start[0] - center[0])
    a1 = math.atan2(dest[1] - center[1], dest[0] - center[0])
    sweep = (a0 - a1 if clockwise else a1 - a0) % (2 * math.pi)
    if start == dest:
        sweep = 2 * math.pi
    sweep = -sweep if clockwise else sweep
    count = max(1, math.ceil(abs(sweep) / (2 * math.pi) * CIRCLE_SEGMENTS))
    points = [start]
    for i in range(1, count):
        angle, radius = a0 + sweep * i / count, r0 + (r1 - r0) * i / count
        points.append((center[0] + radius * math.cos(angle),
                       center[1] + radius * math.sin(angle)))
    points.append(dest)
    return points


def macro_shape(primitives, values):
    """We draw the dark macro primitives the measured exports use."""
    from shapely import affinity
    from shapely.geometry import GeometryCollection, Point, Polygon, box
    from shapely.ops import unary_union

    def disk(x, y, r):
        return Point(x, y).buffer(r, quad_segs=CIRCLE_SEGMENTS // 4)

    parts = []
    for primitive in primitives:
        if values:
            primitive = primitive.replace('$1', str(values[0]))
        if primitive.startswith('0 '):
            continue
        if '$' in primitive:
            raise ValueError('unsupported macro variable')
        fields = [field.strip() for field in primitive.split(',')]
        code, numbers = fields[0], [float(v) for v in fields[1:]]
        rotation = 0.
        if code in ('1', '4', '21') and (not numbers or numbers[0] != 1):
            raise ValueError('only dark macro primitives are measured')
        if code == '4':
            count = int(numbers[1])
            xy = numbers[2:-1]
            if len(xy) != 2 * (count + 1):
                raise ValueError('macro outline count mismatch')
            shape, rotation = Polygon(list(zip(xy[::2], xy[1::2]))), numbers[-1]
            if not shape.is_valid:
                # Ring pads are one outline that runs round the outer circle and
                # back round the inner one, so it touches itself along the cut.
                # As for regions, a zero-distance buffer keeps the enclosed area.
                shape = shape.buffer(0)
                if shape.is_empty or not shape.is_valid:
                    raise ValueError('invalid macro outline')
        elif code == '1' and len(numbers) in (4, 5):
            _, diameter, x, y = numbers[:4]
            shape, rotation = disk(x, y, diameter / 2), numbers[4] if len(numbers) == 5 else 0.
        elif code == '21' and len(numbers) == 6:
            _, w, h, x, y, rotation = numbers
            shape = box(x - w / 2, y - h / 2, x + w / 2, y + h / 2)
        elif code == '7' and len(numbers) == 6:
            x, y, outer, inner, gap, rotation = numbers
            cross = box(x - outer, y - gap / 2, x + outer, y + gap / 2).union(
                box(x - gap / 2, y - outer, x + gap / 2, y + outer))
            shape = disk(x, y, outer / 2).difference(disk(x, y, inner / 2)).difference(cross)
        else:
            raise ValueError(f'unsupported macro primitive: {primitive}')
        parts.append(affinity.rotate(shape, rotation, origin=(0, 0)))
    return unary_union(parts) if parts else GeometryCollection()


def read_layer(text, record=None):
    """We return the dark image. Polarity of the file is left to the caller.

    ``record`` may be a dict; its ``flashes`` list receives (center, aperture
    function, shape) and its ``paths`` list the point runs drawn outside regions.
    """
    from shapely import affinity
    from shapely.geometry import GeometryCollection, Point, LineString, Polygon, box
    from shapely.ops import unary_union
    empty = GeometryCollection()
    apertures, macros = {}, {}
    selected, function, dark = None, '', True
    position, region, contours = (0., 0.), None, []
    interpolation = 'G01'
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
    coordinates = re.search(r'%FSLAX4([456])Y4\1\*%', text)
    if not coordinates or '%MOMM*%' not in text:
        raise ValueError('measurement reader requires absolute 4.4 to 4.6 mm coordinates')
    scale = 10 ** int(coordinates.group(1))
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
            match = re.fullmatch(r'ADD(\d+)([^,]+)(?:,(.+))?', command)
            if not match:
                raise ValueError(f'unsupported aperture: {command}')
            code, kind, args = match.groups()
            values = [float(v) for v in args.split('X')] if args else []
            if kind == 'C' and len(values) == 1:
                shape = circle(0, 0, values[0]/2)
            elif kind == 'R' and len(values) == 2:
                w, h = values
                shape = box(-w/2, -h/2, w/2, h/2)
            elif kind == 'O' and len(values) == 2:
                w, h = values
                a, b = ((-(w-h)/2, 0), ((w-h)/2, 0)) if w >= h else ((0, -(h-w)/2), (0, (h-w)/2))
                shape = LineString([a, b]).buffer(min(w, h)/2, quad_segs=64)
            elif kind in macros and len(values) <= 1:
                shape = macro_shape(macros[kind], values)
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
                # A move before the region ends leaves a contour with no area.
                if len(contour) < 3:
                    continue
                polygon = Polygon(contour)
                if not polygon.is_valid:
                    # Exporters join a fill's holes to its outline with zero-width
                    # cut-in lines, and QR fills run one contour through shared
                    # module corners, so a contour may touch itself. A zero-distance
                    # buffer keeps the enclosed area; on the QR boards it matches
                    # our package to 0.0002 mm2, where an even/odd linework repair
                    # loses 5.95 mm2 of modules.
                    repaired = polygon.buffer(0)
                    if repaired.is_empty or not repaired.is_valid:
                        raise ValueError('invalid region contour')
                    polygon = repaired
                shape = shape.symmetric_difference(polygon)
            emit(shape)
            region = None
        elif re.fullmatch(r'D[1-9]\d+', command):
            selected = int(command[1:])
            if selected not in apertures:
                raise ValueError('unknown selected aperture')
        elif re.fullmatch(r'(?:X-?\d+)?(?:Y-?\d+)?(?:I-?\d+)?(?:J-?\d+)?D0[123]', command):
            match = re.fullmatch(
                r'(?:X(-?\d+))?(?:Y(-?\d+))?(?:I(-?\d+))?(?:J(-?\d+))?D0([123])', command)
            x, y, i, j, operation = match.groups()
            dest = (int(x)/scale if x is not None else position[0],
                    int(y)/scale if y is not None else position[1])
            run = [position, dest]
            if operation == '1' and interpolation != 'G01':
                run = arc_points(position, dest, (int(i or 0)/scale, int(j or 0)/scale),
                                 interpolation == 'G02')
            elif i is not None or j is not None:
                raise ValueError('arc offset without circular interpolation')
            if region is not None:
                if operation == '2':
                    if region:
                        contours.append(region)
                    region = [dest]
                elif operation == '1':
                    region.extend(run[1:])
                else:
                    raise ValueError('flash inside region')
            elif operation != '2':
                shape, kind, values, aperture_function = apertures[selected]
                if operation == '3':
                    flashed = affinity.translate(shape, *dest)
                    emit(flashed)
                    if record is not None:
                        record.setdefault('flashes', []).append((dest, aperture_function, flashed))
                elif kind == 'C':
                    if (interpolation != 'G01' and position == dest
                            and math.hypot(int(i or 0), int(j or 0)) / scale <= values[0]/2):
                        # A pen at least as wide as the circle fills it. Stroking the
                        # chords would leave a pinhole whose rim no real plot has.
                        radius = math.hypot(int(i or 0), int(j or 0)) / scale
                        center = (position[0] + int(i or 0)/scale,
                                  position[1] + int(j or 0)/scale)
                        emit(circle(*center, radius + values[0]/2))
                    else:
                        emit(LineString(run).buffer(values[0]/2, quad_segs=CIRCLE_SEGMENTS // 4))
                    if record is not None:
                        record.setdefault('paths', []).append(run)
                else:
                    raise ValueError('noncircular drawing aperture')
            position = dest
        elif command in ('G01', 'G02', 'G03'):
            interpolation = command
        elif (command.startswith(('TF.', 'TO.', 'G04')) or
              command in ('FSLAX44Y44', 'FSLAX45Y45', 'FSLAX46Y46', 'MOMM', 'G71', 'G75', 'M02')):
            pass
        else:
            raise ValueError(f'unsupported Gerber command: {command}')
    if region is not None:
        raise ValueError('unterminated region')
    flush()
    return image


def reference_layers(folder, caps):
    """We clip copper, mask and ink to the drilled board cap."""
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
    # KiCad's STEP clips ink at the board edge and cuts it at every drill, even
    # under tented mask, but mask openings leave it whole; the drilled cap above
    # applies exactly those cuts.
    return result
