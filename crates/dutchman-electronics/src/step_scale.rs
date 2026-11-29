//! Conservative STEP length rewriting. Unknown entities refuse the whole rewrite.
//! Tokens retain source spans, so strings, comments and all unrelated values stay intact.
use std::ops::Range;

struct Token<'a> {
    text: &'a str,
    span: Range<usize>,
}

fn tokens(text: &str) -> Result<Vec<Token<'_>>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;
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
