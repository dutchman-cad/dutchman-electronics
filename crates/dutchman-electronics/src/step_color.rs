//! Conservative STEP color changes using the same styles our STEP writer emits.
//! We leave geometry, strings, comments, and unrelated styles untouched.
use crate::step_scale::tokens;
use board_model::Color;

/// Recolors a file with one distinct RGB color, or gives an uncolored solid a style.
/// Any other color scheme refuses the change as a whole.
pub(crate) fn rewrite(bytes: &[u8], color: Color) -> Result<Vec<u8>, String> {
    if bytes.len() > board_model::MAX_INPUT_BYTES {
        return Err("the STEP file exceeds the color size limit".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "the STEP file is not UTF-8 text")?;
    let tokens = tokens(text)?;
    let mut highest = 0u64;
    let (mut solids, mut contexts) = (Vec::new(), Vec::new());
    let (mut previous, mut spans) = (None, Vec::new());
    let mut data_end = None;
    let mut in_data = false;
    for record in tokens.split(|t| t.text == ";") {
        if record
            .first()
            .is_some_and(|t| t.text.eq_ignore_ascii_case("DATA"))
        {
            in_data = true;
            continue;
        }
        if record
            .first()
            .is_some_and(|t| t.text.eq_ignore_ascii_case("ENDSEC"))
        {
            if in_data {
                data_end = record.first().map(|t| t.span.start);
                in_data = false;
            }
            continue;
        }
        if !in_data {
            continue;
        }
        let Some((id, body)) = record.get(1).zip(record.get(3..)).filter(|_| {
            record.first().is_some_and(|t| t.text == "#")
                && record.get(2).is_some_and(|t| t.text == "=")
        }) else {
            continue;
        };
        let id = id
            .text
            .parse::<u64>()
            .map_err(|_| "invalid STEP entity number")?;
        highest = highest.max(id);
        let kind = body.first().map_or("", |t| t.text);
        if kind.eq_ignore_ascii_case("MANIFOLD_SOLID_BREP")
            || kind.eq_ignore_ascii_case("BREP_WITH_VOIDS")
            || kind.eq_ignore_ascii_case("SHELL_BASED_SURFACE_MODEL")
        {
            if solids.len() >= 100_000 {
                return Err("too many STEP solids to color".into());
            }
            solids.push(id);
        }
        if body.iter().any(|t| {
            t.text
                .eq_ignore_ascii_case("GEOMETRIC_REPRESENTATION_CONTEXT")
        }) {
            contexts.push(id);
        }
        for token in body {
            if !token
                .text
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
            {
                continue;
            }
            let name = token.text.to_ascii_uppercase();
            if name.contains("COLOUR") && name != "COLOUR_RGB" && name != "FILL_AREA_STYLE_COLOUR" {
                return Err("the STEP file has a color scheme we cannot safely change".into());
            }
        }
        if !kind.eq_ignore_ascii_case("COLOUR_RGB") {
            if body
                .iter()
                .any(|t| t.text.eq_ignore_ascii_case("COLOUR_RGB"))
            {
                return Err("the STEP file has a color scheme we cannot safely change".into());
            }
            continue;
        }
        if body.len() != 10
            || ![1, 3, 5, 7, 9]
                .into_iter()
                .zip(["(", ",", ",", ",", ")"])
                .all(|(i, value)| body.get(i).is_some_and(|t| t.text == value))
        {
            return Err("the STEP file has an unreadable RGB color".into());
        }
        let mut rgb = [0.0; 3];
        for (channel, i) in rgb.iter_mut().zip([4, 6, 8]) {
            let token = body.get(i).ok_or("missing RGB channel")?;
            *channel = token
                .text
                .replace(['D', 'd'], "E")
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                .ok_or("invalid RGB channel")?;
            spans.push(token.span.clone());
        }
        if previous.is_some_and(|p| p != rgb) {
            return Err("the STEP file has several colors".into());
        }
        previous = Some(rgb);
    }
    let rgb = [color.r, color.g, color.b].map(|v| format!("{:.9}", f64::from(v) / 255.0));
    if previous.is_some() {
        let mut out = String::new();
        let mut from = 0;
        for (span, value) in spans.iter().zip(rgb.iter().cycle()) {
            out.push_str(
                text.get(from..span.start)
                    .ok_or("invalid STEP color span")?,
            );
            out.push_str(value);
            from = span.end;
        }
        out.push_str(text.get(from..).ok_or("invalid STEP tail")?);
        return Ok(out.into_bytes());
    }
    let [context] = contexts.as_slice() else {
        return Err("the uncolored STEP file has no single presentation context".into());
    };
    if solids.is_empty() {
        return Err("the uncolored STEP file has no solid to color".into());
    }
    let end = data_end.ok_or("the STEP file has no complete data section")?;
    let mut extra = String::new();
    let mut add = |entity: String| -> Result<u64, String> {
        highest = highest
            .checked_add(1)
            .ok_or("STEP entity number overflow")?;
        extra.push_str(&format!("#{highest}={entity};\n"));
        Ok(highest)
    };
    let [r, g, b] = rgb;
    let rgb = add(format!("COLOUR_RGB('',{r},{g},{b})"))?;
    let fill_color = add(format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"))?;
    let fill = add(format!("FILL_AREA_STYLE('',(#{fill_color}))"))?;
    let area = add(format!("SURFACE_STYLE_FILL_AREA(#{fill})"))?;
    let side = add(format!("SURFACE_SIDE_STYLE('',(#{area}))"))?;
    let usage = add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"))?;
    let assignment = add(format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"))?;
    let mut styled = Vec::new();
    for solid in solids {
        styled.push(format!(
            "#{}",
            add(format!("STYLED_ITEM('color',(#{assignment}),#{solid})"))?
        ));
    }
    add(format!(
        "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{context})",
        styled.join(",")
    ))?;
    Ok(format!(
        "{}{}{}",
        text.get(..end).ok_or("invalid STEP section")?,
        extra,
        text.get(end..).ok_or("invalid STEP section")?
    )
    .into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLACK: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        opacity: None,
    };

    #[test]
    fn repeated_identical_colors_are_one_color_and_strings_and_comments_stay_whole() {
        let text = b"ISO-10303-21;HEADER;ENDSEC;DATA;/* COLOUR_RGB('',0.,1.,0.) */#1=COLOUR_RGB('name with '' quote',1.,0.,0.);#2=COLOUR_RGB('',1D0,0.,0.);#3=PRODUCT('COLOUR_RGB','','',());ENDSEC;END-ISO-10303-21;";
        let result = String::from_utf8(rewrite(text, BLACK).unwrap()).unwrap();
        assert!(result.contains("/* COLOUR_RGB('',0.,1.,0.) */"));
        assert!(result.contains("PRODUCT('COLOUR_RGB','','',())"));
        assert_eq!(
            result
                .matches("0.000000000,0.000000000,0.000000000")
                .count(),
            2
        );
    }

    #[test]
    fn uncolored_solids_receive_style_and_keep_every_original_entity() {
        let solid = board_step::Solid {
            outline: board_model::Contour {
                segments: vec![board_model::Segment::Arc {
                    start_deg: 0.0,
                    end_deg: 0.0,
                    center: board_model::Point::default(),
                    radius: 1.0,
                    clockwise: false,
                }],
            },
            openings: Vec::new(),
            axis: board_step::Axis::Z,
            from: 0.0,
            to: 1.0,
        };
        let original = board_step::solids(&[solid], "test", "test").unwrap().text;
        let result = String::from_utf8(rewrite(original.as_bytes(), BLACK).unwrap()).unwrap();
        for line in original.lines().filter(|s| s.starts_with('#')) {
            assert!(result.contains(line));
        }
        assert!(result.contains("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION"));
        assert!(result.contains("STYLED_ITEM('color'"));
        // Once colored, another rewrite needs no further style entities.
        let second = String::from_utf8(rewrite(result.as_bytes(), BLACK).unwrap()).unwrap();
        assert_eq!(result, second);
    }

    #[test]
    fn unknown_or_invalid_colors_are_refused() {
        for entity in [
            "DRAUGHTING_PRE_DEFINED_COLOUR('red')",
            "COLOUR_RGB('',2.,0.,0.)",
            "(COLOUR_RGB('',0.,0.,0.) COLOUR_SPECIFICATION(''))",
        ] {
            let text =
                format!("ISO-10303-21;HEADER;ENDSEC;DATA;#1={entity};ENDSEC;END-ISO-10303-21;");
            assert!(rewrite(text.as_bytes(), BLACK).is_err());
        }
    }
}
