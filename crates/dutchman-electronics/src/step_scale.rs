//! Conservative STEP length rewriting. Unknown entities refuse the whole rewrite.
//! Tokens retain source spans, so strings, comments and all unrelated values stay intact.
use std::ops::Range;

pub(super) struct Token<'a> {
    pub(super) text: &'a str,
    pub(super) span: Range<usize>,
}

pub(super) fn tokens(text: &str) -> Result<Vec<Token<'_>>, String> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while let Some(&c) = b.get(i) {
        if out.len() >= 4_000_000 {
            return Err("STEP token limit".into());
        }
        let start = i;
        i += 1;
        if c.is_ascii_whitespace() {
            continue;
        }
        if c == b'/' && b.get(i) == Some(&b'*') {
            i += 1;
            loop {
                match (b.get(i), b.get(i.saturating_add(1))) {
                    (Some(b'*'), Some(b'/')) => {
                        i += 2;
                        break;
                    }
                    (Some(_), _) => i += 1,
                    _ => return Err("unterminated STEP comment".into()),
                }
            }
            continue;
        }
        if c == b'\'' {
            loop {
                match b.get(i) {
                    Some(b'\'') if b.get(i.saturating_add(1)) == Some(&b'\'') => i += 2,
                    Some(b'\'') => {
                        i += 1;
                        break;
                    }
                    Some(_) => i += 1,
                    None => return Err("unterminated STEP string".into()),
                }
            }
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while b
                .get(i)
                .is_some_and(|v| v.is_ascii_alphanumeric() || *v == b'_')
            {
                i += 1;
            }
        } else if c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.') {
            while b
                .get(i)
                .is_some_and(|v| v.is_ascii_alphanumeric() || matches!(*v, b'.' | b'+' | b'-'))
            {
                i += 1;
            }
        }
        let span = start..i;
        out.push(Token {
            text: text.get(span.clone()).ok_or("invalid STEP character")?,
            span,
        });
    }
    Ok(out)
}

// Argument indices include the representation item's name. Complex entities can omit that
// inherited name; our length entities below are simple instances or typed measures.
fn lengths(kind: &str) -> Result<&'static [usize], String> {
    match kind {
        "CARTESIAN_POINT" => Ok(&[1]),
        "CIRCLE" | "CYLINDRICAL_SURFACE" | "CONICAL_SURFACE" | "SPHERICAL_SURFACE" | "VECTOR" => {
            Ok(&[2])
        }
        "ELLIPSE" | "TOROIDAL_SURFACE" => Ok(&[2, 3]),
        "OFFSET_CURVE" | "OFFSET_CURVE_3D" | "OFFSET_CURVE_2D" | "OFFSET_SURFACE" => Ok(&[2]),
        "LENGTH_MEASURE" | "POSITIVE_LENGTH_MEASURE" => Ok(&[0]),
        // Explicitly dimensionless, topological, styling, administrative or reference-only.
        "DIRECTION"
        | "AXIS1_PLACEMENT"
        | "AXIS2_PLACEMENT_2D"
        | "AXIS2_PLACEMENT_3D"
        | "PLANE"
        | "LINE"
        | "B_SPLINE_CURVE"
        | "B_SPLINE_CURVE_WITH_KNOTS"
        | "RATIONAL_B_SPLINE_CURVE"
        | "B_SPLINE_SURFACE"
        | "B_SPLINE_SURFACE_WITH_KNOTS"
        | "RATIONAL_B_SPLINE_SURFACE"
        | "BEZIER_CURVE"
        | "BEZIER_SURFACE"
        | "BOUNDED_CURVE"
        | "BOUNDED_SURFACE"
        | "CURVE"
        | "SURFACE"
        | "GEOMETRIC_REPRESENTATION_ITEM"
        | "REPRESENTATION_ITEM"
        | "TRIMMED_CURVE"
        | "PARAMETER_VALUE"
        | "SURFACE_CURVE"
        | "SEAM_CURVE"
        | "PCURVE"
        | "DEFINITIONAL_REPRESENTATION"
        | "SURFACE_OF_LINEAR_EXTRUSION"
        | "SURFACE_OF_REVOLUTION"
        | "VERTEX_POINT"
        | "EDGE_CURVE"
        | "ORIENTED_EDGE"
        | "EDGE_LOOP"
        | "POLY_LOOP"
        | "FACE_BOUND"
        | "FACE_OUTER_BOUND"
        | "ADVANCED_FACE"
        | "CLOSED_SHELL"
        | "OPEN_SHELL"
        | "MANIFOLD_SOLID_BREP"
        | "BREP_WITH_VOIDS"
        | "ORIENTED_CLOSED_SHELL"
        | "SHELL_BASED_SURFACE_MODEL"
        | "ADVANCED_BREP_SHAPE_REPRESENTATION"
        | "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
        | "SHAPE_REPRESENTATION"
        | "SHAPE_DEFINITION_REPRESENTATION"
        | "SHAPE_REPRESENTATION_RELATIONSHIP"
        | "REPRESENTATION_RELATIONSHIP"
        | "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION"
        | "ITEM_DEFINED_TRANSFORMATION"
        | "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
        | "APPLICATION_CONTEXT"
        | "APPLICATION_PROTOCOL_DEFINITION"
        | "PRODUCT"
        | "PRODUCT_CONTEXT"
        | "PRODUCT_DEFINITION"
        | "PRODUCT_DEFINITION_CONTEXT"
        | "PRODUCT_DEFINITION_FORMATION"
        | "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE"
        | "PRODUCT_DEFINITION_SHAPE"
        | "PRODUCT_RELATED_PRODUCT_CATEGORY"
        | "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
        | "GEOMETRIC_REPRESENTATION_CONTEXT"
        | "GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT"
        | "GLOBAL_UNIT_ASSIGNED_CONTEXT"
        | "REPRESENTATION_CONTEXT"
        | "UNCERTAINTY_MEASURE_WITH_UNIT"
        | "LENGTH_UNIT"
        | "NAMED_UNIT"
        | "SI_UNIT"
        | "MEASURE_WITH_UNIT"
        | "LENGTH_MEASURE_WITH_UNIT"
        | "PLANE_ANGLE_UNIT"
        | "SOLID_ANGLE_UNIT"
        | "PLANE_ANGLE_MEASURE"
        | "DIMENSIONAL_EXPONENTS"
        | "FILE_DESCRIPTION"
        | "FILE_NAME"
        | "FILE_SCHEMA"
        | "COLOUR_RGB"
        | "COLOUR"
        | "STYLED_ITEM"
        | "PRESENTATION_STYLE_ASSIGNMENT"
        | "SURFACE_STYLE_USAGE"
        | "SURFACE_SIDE_STYLE"
        | "SURFACE_STYLE_FILL_AREA"
        | "FILL_AREA_STYLE"
        | "FILL_AREA_STYLE_COLOUR"
        | "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION"
        | "PRESENTATION_LAYER_ASSIGNMENT"
        | "SURFACE_STYLE_RENDERING"
        | "SURFACE_STYLE_TRANSPARENT"
        | "SURFACE_STYLE_RENDERING_WITH_PROPERTIES" => Ok(&[]),
        _ => Err(format!(
            "unsupported STEP entity {kind} (may carry lengths)"
        )),
    }
}

pub(crate) fn rewrite(bytes: &[u8], scale: f64) -> Result<Vec<u8>, String> {
    if bytes.len() > board_model::MAX_INPUT_BYTES || !scale.is_finite() || scale <= 0.0 {
        return Err("invalid STEP size or scale".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "STEP is not UTF-8")?;
    let ts = tokens(text)?;
    let mut edits = Vec::new();
    for (i, t) in ts.iter().enumerate() {
        if !t.text.starts_with(|c: char| c.is_ascii_alphabetic())
            || ts.get(i + 1).map(|t| t.text) != Some("(")
        {
            continue;
        }
        let fields = lengths(t.text)?;
        let mut depth = 0usize;
        let mut arg = 0usize;
        let mut closed = false;
        let mut read_fields = std::collections::BTreeSet::new();
        for token in ts.iter().skip(i + 2) {
            match token.text {
                ")" if depth == 0 => {
                    closed = true;
                    break;
                }
                "(" => {
                    depth += 1;
                    if depth > 128 {
                        return Err("STEP nesting limit".into());
                    }
                }
                ")" => depth = depth.saturating_sub(1),
                "," if depth == 0 => arg += 1,
                "," => {}
                value if fields.contains(&arg) && !value.starts_with(['\'', '#']) => {
                    if let Ok(n) = value.parse::<f64>() {
                        let n = n * scale;
                        if !n.is_finite() {
                            return Err(format!("non-finite length in {}", t.text));
                        }
                        read_fields.insert(arg);
                        let mut value = n.to_string();
                        if !value.contains('.') {
                            let at = value.find(['e', 'E']).unwrap_or(value.len());
                            value.insert(at, '.');
                        }
                        edits.push((token.span.clone(), value));
                    } else if value != "$" && value != "*" {
                        return Err(format!("invalid length in {}", t.text));
                    }
                }
                _ => {}
            }
        }
        if !closed {
            return Err("unterminated STEP entity".into());
        }
        if fields.iter().any(|field| !read_fields.contains(field)) {
            return Err(format!(
                "unsupported or missing length arguments in {}",
                t.text
            ));
        }
    }
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    let mut end = 0;
    for (span, value) in edits {
        out.push_str(
            text.get(end..span.start)
                .ok_or("overlapping STEP lengths")?,
        );
        out.push_str(&value);
        end = span.end;
        if out.len() > board_model::MAX_INPUT_BYTES {
            return Err("scaled STEP size limit".into());
        }
    }
    out.push_str(text.get(end..).ok_or("invalid STEP span")?);
    if out.len() > board_model::MAX_INPUT_BYTES {
        return Err("scaled STEP size limit".into());
    }
    Ok(out.into_bytes())
}

// Anisotropic rewriting is deliberately stricter than length rewriting: parameter-space
// curves and assembly transforms require coordinated changes beyond model coordinates.
pub(crate) fn rewrite_axes(bytes: &[u8], scale: [f64; 3]) -> Result<Vec<u8>, String> {
    let [sx, sy, sz] = scale;
    if sx == sy && sy == sz {
        return rewrite(bytes, sx);
    }
    if bytes.len() > board_model::MAX_INPUT_BYTES
        || scale.iter().any(|s| !s.is_finite() || *s <= 0.0)
    {
        return Err("invalid STEP size or scale".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "STEP is not UTF-8")?;
    let ts = tokens(text)?;
    let mut entities = std::collections::BTreeMap::new();
    for (i, token) in ts.iter().enumerate() {
        if token.text != "#" {
            continue;
        }
        let id = ts.get(i + 1).ok_or("missing STEP id")?.text;
        if ts.get(i + 2).map(|t| t.text) != Some("=") {
            continue;
        }
        let kind = ts.get(i + 3).ok_or("missing STEP kind")?;
        if kind.text == "(" {
            continue;
        } // Complex spline/context instances are checked below.
        let mut depth = 0usize;
        let mut start = i + 5;
        let mut args = Vec::new();
        let mut end = None;
        for (j, t) in ts.iter().enumerate().skip(start) {
            match t.text {
                "(" => {
                    depth += 1;
                    if depth > 128 {
                        return Err("STEP nesting limit".into());
                    }
                }
                ")" if depth == 0 => {
                    args.push(start..j);
                    end = Some(t.span.end);
                    break;
                }
                ")" => depth = depth.saturating_sub(1),
                "," if depth == 0 => {
                    args.push(start..j);
                    start = j + 1;
                }
                _ => {}
            }
        }
        let end = end.ok_or("unterminated STEP entity")?;
        if entities
            .insert(id, (kind.text, args, kind.span.start..end))
            .is_some()
        {
            return Err("duplicate STEP id".into());
        }
    }
    let field = |args: &[Range<usize>], n: usize| -> Result<&[Token<'_>], String> {
        ts.get(args.get(n).ok_or("missing STEP argument")?.clone())
            .ok_or("invalid STEP argument".into())
    };
    let reference = |args: &[Range<usize>], n: usize| -> Result<&str, String> {
        let f = field(args, n)?;
        if f.len() != 2 || f.first().map(|t| t.text) != Some("#") {
            return Err("expected STEP reference".into());
        }
        Ok(f.get(1).ok_or("missing reference")?.text)
    };
    let number = |args: &[Range<usize>], n: usize| -> Result<f64, String> {
        let f = field(args, n)?;
        if f.len() != 1 {
            return Err("expected STEP number".into());
        }
        f.first()
            .ok_or("missing number")?
            .text
            .parse()
            .map_err(|_| "invalid STEP number".into())
    };
    let mut triples = std::collections::BTreeMap::new();
    for (id, (kind, args, _)) in &entities {
        if !matches!(*kind, "CARTESIAN_POINT" | "DIRECTION") {
            continue;
        }
        let f = field(args, 1)?;
        if f.len() != 7
            || f.first().map(|t| t.text) != Some("(")
            || f.last().map(|t| t.text) != Some(")")
        {
            return Err("only three-dimensional coordinates are supported".into());
        }
        let mut xyz = [0.0; 3];
        for (axis, slot) in xyz.iter_mut().enumerate() {
            *slot = f
                .get(1 + axis * 2)
                .ok_or("missing coordinate")?
                .text
                .parse::<f64>()
                .map_err(|_| "invalid coordinate")?;
            if !slot.is_finite() {
                return Err("non-finite coordinate".into());
            }
        }
        triples.insert(*id, xyz);
    }
    let direction = |id: &str| -> Result<[f64; 3], String> {
        if entities.get(id).map(|e| e.0) != Some("DIRECTION") {
            return Err("expected direction".into());
        }
        triples.get(id).copied().ok_or("missing direction".into())
    };
    // Components below 1e-9 are CAD rounding noise (for example 1.2e-16), not tilt.
    // Ok(None) means the direction is oblique to every coordinate axis.
    let coordinate_axis = |d: [f64; 3]| -> Result<Option<usize>, String> {
        let mut axes = d.iter().enumerate().filter(|(_, v)| v.abs() > 1e-9);
        let axis = axes.next().ok_or("zero direction")?.0;
        Ok(if axes.next().is_some() {
            None
        } else {
            Some(axis)
        })
    };
    // Axis-aligned placements keep their axes under a per-axis scale. Oblique placements
    // are left out; only planes may use them (rebuilt below), anything else is refused.
    let mut frames = std::collections::BTreeMap::new();
    for (id, (kind, args, _)) in &entities {
        if *kind != "AXIS2_PLACEMENT_3D" {
            continue;
        }
        let z = coordinate_axis(direction(reference(args, 2)?)?)?;
        let x = coordinate_axis(direction(reference(args, 3)?)?)?;
        let (Some(z), Some(x)) = (z, x) else {
            continue;
        };
        if z == x {
            return Err("non-orthogonal placement".into());
        }
        let y = (0..3).find(|a| *a != x && *a != z).ok_or("invalid frame")?;
        frames.insert(*id, (x, y, z));
    }
    let mut edits = Vec::new();
    let real = |n: f64| -> Result<String, String> {
        if !n.is_finite() {
            return Err("non-finite scaled value".into());
        }
        let mut s = n.to_string();
        if !s.contains('.') {
            let at = s.find(['e', 'E']).unwrap_or(s.len());
            s.insert(at, '.');
        }
        Ok(s)
    };
    let simple_starts: std::collections::BTreeSet<_> =
        entities.values().map(|(_, _, span)| span.start).collect();
    // Validate every typed entity, including components of complex instances.
    for (i, t) in ts.iter().enumerate() {
        if t.text.starts_with(|c: char| c.is_ascii_alphabetic())
            && ts.get(i + 1).map(|t| t.text) == Some("(")
        {
            lengths(t.text)?;
            if matches!(
                t.text,
                "CARTESIAN_POINT"
                    | "DIRECTION"
                    | "VECTOR"
                    | "AXIS2_PLACEMENT_3D"
                    | "CIRCLE"
                    | "ELLIPSE"
                    | "CYLINDRICAL_SURFACE"
            ) && !simple_starts.contains(&t.span.start)
            {
                return Err("complex geometric entity under non-uniform scale".into());
            }
            if matches!(
                t.text,
                "TOROIDAL_SURFACE"
                    | "SPHERICAL_SURFACE"
                    | "CONICAL_SURFACE"
                    | "OFFSET_SURFACE"
                    | "OFFSET_CURVE"
                    | "OFFSET_CURVE_2D"
                    | "OFFSET_CURVE_3D"
                    | "PCURVE"
                    | "SURFACE_OF_REVOLUTION"
                    | "AXIS1_PLACEMENT"
                    | "AXIS2_PLACEMENT_2D"
                    | "ITEM_DEFINED_TRANSFORMATION"
                    | "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION"
                    | "TRIMMED_CURVE"
                    | "SURFACE_OF_LINEAR_EXTRUSION"
            ) {
                return Err(format!("unsupported non-uniform STEP entity {}", t.text));
            }
        }
    }
    // New references use unused ids, bounded by the token limit above.
    let mut next = entities
        .keys()
        .filter_map(|id| id.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let mut additions = String::new();
    for (id, (kind, args, span)) in &entities {
        match *kind {
            "CARTESIAN_POINT" | "DIRECTION" => {
                let xyz = triples.get(id).ok_or("missing coordinates")?;
                let mut transformed = [0.0; 3];
                for ((v, p), s) in transformed.iter_mut().zip(xyz).zip(scale) {
                    *v = p * s;
                }
                if *kind == "DIRECTION" {
                    let norm = transformed.iter().fold(0.0_f64, |n, v| n.hypot(*v));
                    if !norm.is_finite() || norm == 0.0 {
                        return Err("invalid scaled direction".into());
                    }
                    for v in &mut transformed {
                        *v /= norm;
                    }
                }
                let f = field(args, 1)?;
                for (axis, v) in transformed.iter().enumerate() {
                    edits.push((
                        f.get(1 + axis * 2)
                            .ok_or("missing coordinate")?
                            .span
                            .clone(),
                        real(*v)?,
                    ));
                }
            }
            "VECTOR" => {
                let d = direction(reference(args, 1)?)?;
                let norm = d.iter().fold(0.0_f64, |n, v| n.hypot(*v));
                let scaled = d
                    .iter()
                    .zip(scale)
                    .fold(0.0_f64, |n, (v, s)| n.hypot(v * s));
                if norm == 0.0 {
                    return Err("zero vector direction".into());
                }
                edits.push((
                    field(args, 2)?
                        .first()
                        .ok_or("missing magnitude")?
                        .span
                        .clone(),
                    real(number(args, 2)? * scaled / norm)?,
                ));
            }
            "PLANE" if !frames.contains_key(reference(args, 1)?) => {
                // A plane stays a plane under a linear map. Its normal maps by the inverse
                // transpose, an in-plane direction by the scale itself.
                let frame = reference(args, 1)?;
                let placement = &entities.get(frame).ok_or("missing frame")?.1;
                let normal = direction(reference(placement, 2)?)?;
                let along = direction(reference(placement, 3)?)?;
                let mut n = [0.0; 3];
                let mut a = [0.0; 3];
                for (((nv, av), (zv, xv)), s) in n
                    .iter_mut()
                    .zip(a.iter_mut())
                    .zip(normal.iter().zip(along.iter()))
                    .zip(scale)
                {
                    *nv = zv / s;
                    *av = xv * s;
                }
                let unit = |v: [f64; 3]| -> Result<[f64; 3], String> {
                    let norm = v.iter().fold(0.0_f64, |m, c| m.hypot(*c));
                    if !norm.is_finite() || norm == 0.0 {
                        return Err("invalid scaled plane axis".into());
                    }
                    Ok([v[0] / norm, v[1] / norm, v[2] / norm])
                };
                let [nx, ny, nz] = unit(n)?;
                let [ax, ay, az] = unit(a)?;
                next = next.checked_add(1).ok_or("STEP id overflow")?;
                let zid = next;
                next = next.checked_add(1).ok_or("STEP id overflow")?;
                let xid = next;
                next = next.checked_add(1).ok_or("STEP id overflow")?;
                let pid = next;
                additions.push_str(&format!(
                    "\n#{zid}=DIRECTION('',({},{},{}));\n#{xid}=DIRECTION('',({},{},{}));\n#{pid}=AXIS2_PLACEMENT_3D('',#{},#{zid},#{xid});\n",
                    real(nx)?, real(ny)?, real(nz)?, real(ax)?, real(ay)?, real(az)?,
                    reference(placement, 1)?
                ));
                edits.push((span.clone(), format!("PLANE('',#{pid})")));
            }
            "CIRCLE" | "ELLIPSE" | "CYLINDRICAL_SURFACE" => {
                let frame = reference(args, 1)?;
                let (x, y, z) = *frames.get(frame).ok_or("missing aligned frame")?;
                let a = number(args, 2)? * scale.get(x).ok_or("missing scale")?;
                let b = if *kind == "ELLIPSE" {
                    number(args, 3)?
                } else {
                    number(args, 2)?
                } * scale.get(y).ok_or("missing scale")?;
                if a <= 0.0 || b <= 0.0 {
                    return Err("invalid radius".into());
                }
                // STEP ellipses permit either ordering of the two positive semi-axes.
                let ellipse = if a >= b {
                    format!("ELLIPSE('',#{frame},{},{})", real(a)?, real(b)?)
                } else {
                    let placement = &entities.get(frame).ok_or("missing frame")?.1;
                    let zdir = direction(reference(placement, 2)?)?;
                    let xdir = direction(reference(placement, 3)?)?;
                    let [zx, zy, zz] = zdir;
                    let [xx, xy, xz] = xdir;
                    let ydir = [zy * xz - zz * xy, zz * xx - zx * xz, zx * xy - zy * xx];
                    next = next.checked_add(1).ok_or("STEP id overflow")?;
                    let dir = next;
                    next = next.checked_add(1).ok_or("STEP id overflow")?;
                    let aligned = next;
                    let [dx, dy, dz] = ydir;
                    additions.push_str(&format!("\n#{dir}=DIRECTION('',({},{},{}));\n#{aligned}=AXIS2_PLACEMENT_3D('',#{},#{},#{dir});\n", real(dx)?, real(dy)?, real(dz)?, reference(placement, 1)?, reference(placement, 2)?));
                    format!("ELLIPSE('',#{aligned},{},{})", real(b)?, real(a)?)
                };
                let replacement = if *kind == "CYLINDRICAL_SURFACE" {
                    next = next.checked_add(1).ok_or("STEP id overflow")?;
                    let curve = next;
                    next = next.checked_add(1).ok_or("STEP id overflow")?;
                    let vector = next;
                    next = next.checked_add(1).ok_or("STEP id overflow")?;
                    let dir = next;
                    let d = direction(reference(
                        &entities.get(frame).ok_or("missing frame")?.1,
                        2,
                    )?)?;
                    let norm = d.iter().fold(0.0_f64, |n, v| n.hypot(*v));
                    additions.push_str(&format!("\n#{curve}={ellipse};\n#{vector}=VECTOR('',#{dir},{});\n#{dir}=DIRECTION('',({},{},{}));\n", real(*scale.get(z).ok_or("missing scale")?)?, real(*d.first().ok_or("missing axis")?/norm)?, real(*d.get(1).ok_or("missing axis")?/norm)?, real(*d.get(2).ok_or("missing axis")?/norm)?));
                    format!("SURFACE_OF_LINEAR_EXTRUSION('',#{curve},#{vector})")
                } else {
                    ellipse
                };
                edits.push((span.clone(), replacement));
            }
            _ => {}
        }
    }
    let insertion = text
        .rfind("ENDSEC;")
        .ok_or("missing STEP DATA terminator")?;
    edits.push((insertion..insertion, additions));
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    let mut end = 0;
    for (span, value) in edits {
        out.push_str(text.get(end..span.start).ok_or("overlapping STEP edits")?);
        out.push_str(&value);
        end = span.end;
        if out.len() > board_model::MAX_INPUT_BYTES {
            return Err("scaled STEP size limit".into());
        }
    }
    out.push_str(text.get(end..).ok_or("invalid STEP span")?);
    if out.len() > board_model::MAX_INPUT_BYTES {
        return Err("scaled STEP size limit".into());
    }
    Ok(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anisotropic_box_hole_and_refusal() {
        // Original CC0 fixture: corners (0,0,0), (2,3,4), Z-axis hole radius 0.25.
        let source = "ISO-10303-21;DATA;#1=CARTESIAN_POINT('',(0.,0.,0.));#2=CARTESIAN_POINT('',(2.,3.,4.));#3=DIRECTION('',(0.,0.,1.));#4=DIRECTION('',(1.,0.,0.));#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);#6=PLANE('',#5);#7=CYLINDRICAL_SURFACE('',#5,0.25);ENDSEC;END-ISO-10303-21;";
        for (scale, expected) in [([1., 2., 1.], [2., 6., 4.]), ([2., 1., 3.], [4., 3., 12.])] {
            let result =
                String::from_utf8(rewrite_axes(source.as_bytes(), scale).unwrap()).unwrap();
            let ts = tokens(&result).unwrap();
            let at = ts
                .iter()
                .position(|t| {
                    t.text == "CARTESIAN_POINT" && t.span.start > result.find("#2=").unwrap()
                })
                .unwrap();
            let xyz: Vec<f64> = ts
                .iter()
                .skip(at + 5)
                .take(5)
                .filter_map(|t| t.text.parse().ok())
                .collect();
            assert_eq!(xyz, expected);
            assert!(result.contains("SURFACE_OF_LINEAR_EXTRUSION"));
            assert!(result.contains("ELLIPSE"));
            let torus = source.replace(
                "CYLINDRICAL_SURFACE('',#5,0.25)",
                "TOROIDAL_SURFACE('',#5,1.,0.25)",
            );
            assert!(rewrite_axes(torus.as_bytes(), scale).is_err());
        }
        let oblique = source.replace("(1.,0.,0.)", "(1.,1.,0.)");
        assert!(rewrite_axes(oblique.as_bytes(), [1., 2., 1.]).is_err());
        let unknown = source.replace("PLANE", "UNKNOWN_ENTITY");
        assert!(rewrite_axes(unknown.as_bytes(), [1., 2., 1.]).is_err());
    }

    #[test]
    fn tilted_planes_are_rebuilt_and_rounding_noise_is_not_tilt() {
        // Original CC0 fixture: a plane tilted in YZ, and an axis-aligned plane whose
        // axes carry 1e-16 rounding noise.
        let source = "ISO-10303-21;DATA;#1=CARTESIAN_POINT('',(0.,0.,0.));#2=DIRECTION('',(0.,0.6,0.8));#3=DIRECTION('',(1.,0.,0.));#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);#5=PLANE('',#4);#6=DIRECTION('',(1.2E-16,0.,1.));#7=DIRECTION('',(1.,-8.E-17,0.));#8=AXIS2_PLACEMENT_3D('',#1,#6,#7);#9=PLANE('',#8);ENDSEC;END-ISO-10303-21;";
        let result =
            String::from_utf8(rewrite_axes(source.as_bytes(), [1., 2., 1.]).unwrap()).unwrap();
        // The tilted plane points at a new frame (ids 10, 11, 12) whose normal is
        // (0, 0.6 / 2, 0.8) normalized.
        assert!(result.contains("PLANE('',#12)"), "{result}");
        let tail = result.get(result.find("#10=").unwrap()..).unwrap();
        let open = tail.find("'',(").unwrap() + 4;
        let close = tail.find("))").unwrap();
        let n: Vec<f64> = tail[open..close]
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        let norm = (0.09_f64 + 0.64).sqrt();
        for (got, want) in n.iter().zip([0.0, 0.3 / norm, 0.8 / norm]) {
            assert!((got - want).abs() < 1e-12, "{n:?}");
        }
        // The noisy plane is aligned, so it keeps its own frame.
        assert!(result.contains("PLANE('',#8)"));
    }

    #[test]
    fn cylinder_and_other_lengths_keep_angles_directions_and_weights() {
        let source = b"#1=CARTESIAN_POINT('a,(''b)',\n(2.,/* x */4.,6.));#2=CIRCLE('',#1,2.);#3=CYLINDRICAL_SURFACE('',#1,4.);#4=VECTOR('',#5,8.);#5=DIRECTION('',(0.,0.,1.));#6=CONICAL_SURFACE('',#1,2.,0.5);#7=ELLIPSE('',#1,2.,4.);#8=TOROIDAL_SURFACE('',#1,6.,2.);#9=OFFSET_SURFACE('',#1,2.,.T.);#10=RATIONAL_B_SPLINE_CURVE((1.,2.,1.));";
        let scaled = String::from_utf8(rewrite(source, 1.5).unwrap()).unwrap();
        for value in [
            "(3.,/* x */6.,9.)",
            "CIRCLE('',#1,3.)",
            "CYLINDRICAL_SURFACE('',#1,6.)",
            "VECTOR('',#5,12.)",
            "DIRECTION('',(0.,0.,1.))",
            "CONICAL_SURFACE('',#1,3.,0.5)",
            "ELLIPSE('',#1,3.,6.)",
            "TOROIDAL_SURFACE('',#1,9.,3.)",
            "OFFSET_SURFACE('',#1,3.,.T.)",
            "RATIONAL_B_SPLINE_CURVE((1.,2.,1.))",
        ] {
            assert!(scaled.contains(value), "{scaled}");
        }
    }
    #[test]
    fn signed_exponents_offsets_and_spheres_scale_without_changing_angles() {
        let source = b"#1=CARTESIAN_POINT('',(-2.E-1,+4.e1,0.));#2=SPHERICAL_SURFACE('',#1,2.);#3=OFFSET_CURVE_3D('',#1,-2.,.F.,#4);#4=OFFSET_CURVE_2D('',#1,4.,.F.);";
        let scaled = String::from_utf8(rewrite(source, 1.5).unwrap()).unwrap();
        for value in [
            "(-0.30000000000000004,60.,0.)",
            "SPHERICAL_SURFACE('',#1,3.)",
            "OFFSET_CURVE_3D('',#1,-3.,.F.,#4)",
            "OFFSET_CURVE_2D('',#1,6.,.F.)",
        ] {
            assert!(scaled.contains(value), "{scaled}");
        }
        assert!(rewrite(source, f64::INFINITY).is_err());
        assert!(rewrite(source, -1.0).is_err());
        let nested = format!(
            "#1=CARTESIAN_POINT('',{}1.{});",
            "(".repeat(129),
            ")".repeat(129)
        );
        assert!(rewrite(nested.as_bytes(), 1.5).is_err());
    }

    #[test]
    fn original_box_and_stock_style_step_use_supported_entities() {
        let original =
            include_bytes!("../../altium-pcbdoc/tests/boards/linked-model/box-1608.step");
        assert!(rewrite(original, 1.5).is_ok());
        let stock = board_step::sphere(1.0, "scale-test").unwrap();
        assert!(rewrite(stock.text.as_bytes(), 1.5).is_ok());
    }

    #[test]
    fn unsupported_or_broken_files_refuse_the_whole_copy() {
        for source in [
            "#1=UNKNOWN_LENGTH_ENTITY('',2.);",
            "#1=CARTESIAN_POINT('',(1.,2.,3.)",
            "/*",
            "#1=CIRCLE(2.);",
            "#1=CIRCLE('oops,#1,2.);",
        ] {
            assert!(rewrite(source.as_bytes(), 1.5).is_err(), "{source}");
        }
    }
}
