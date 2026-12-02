//! Wavefront geometry and diffuse materials; no textures or external programs.
use board_step::MeshFace;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Obj {
    pub faces: Vec<(Vec<[f64; 3]>, String)>,
    pub libraries: Vec<String>,
    pub skipped: usize,
    pub colors: BTreeMap<String, [f64; 3]>,
}

pub fn parse(bytes: &[u8]) -> Result<Obj, String> {
    if bytes.len() > super::download::MAX_BYTES {
        return Err("OBJ exceeds byte limit".into());
    }
    let source = std::str::from_utf8(bytes).map_err(|_| "OBJ is not UTF-8")?;
    let mut vertices = Vec::new();
    let mut corner_count = 0usize;
    let mut out = Obj {
        faces: Vec::new(),
        libraries: Vec::new(),
        skipped: 0,
        colors: BTreeMap::new(),
    };
    let mut material = String::new();
    let mut inline = String::new();
    for line in source.lines() {
        if line.len() > 65536 {
            return Err("OBJ/MTL line exceeds 65536 bytes".into());
        }
        let mut words = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        match words.next().unwrap_or_default() {
            "v" => {
                if vertices.len() >= 100_000 {
                    return Err("OBJ exceeds 100000 vertices".into());
                }
                let mut p = [0.0; 3];
                for v in &mut p {
                    *v = words
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|v| v.is_finite() && v.abs() <= 1e6)
                        .ok_or("invalid OBJ vertex")?;
                }
                if words.next().is_some() {
                    out.skipped = out.skipped.saturating_add(1);
                }
                vertices.push(p);
            }
            "f" => {
                if out.faces.len() >= 100_000 {
                    return Err("OBJ exceeds 100000 faces".into());
                }
                let mut corners = Vec::new();
                for word in words {
                    if corners.len() >= 256 {
                        return Err("OBJ face exceeds 256 corners".into());
                    }
                    let index = word
                        .split('/')
                        .next()
                        .and_then(|s| s.parse::<i64>().ok())
                        .ok_or("invalid OBJ index")?;
                    let base = i64::try_from(vertices.len()).map_err(|_| "OBJ vertex count")?;
                    let index = if index < 0 {
                        base.checked_add(index)
                    } else {
                        index.checked_sub(1)
                    }
                    .and_then(|i| usize::try_from(i).ok())
                    .ok_or("invalid OBJ index")?;
                    corner_count = corner_count.saturating_add(1);
                    if corner_count > 600_000 {
                        return Err("OBJ exceeds 600000 face corners".into());
                    }
                    corners.push(*vertices.get(index).ok_or("OBJ vertex outside list")?);
                }
                if corners.len() < 3 {
                    return Err("OBJ face has fewer than three vertices".into());
                }
                if material.len() > 256 {
                    return Err("OBJ material name exceeds 256 bytes".into());
                }
                let first = *corners.first().ok_or("empty OBJ face")?;
                // Match the viewer's polygon fan, preserving every triangle.
                for pair in corners.get(1..).ok_or("short OBJ face")?.windows(2) {
                    let [b, c] = pair else {
                        return Err("short OBJ triangle".into());
                    };
                    if out.faces.len() >= 100_000 {
                        return Err("OBJ exceeds 100000 triangles".into());
                    }
                    out.faces.push((vec![first, *b, *c], material.clone()));
                }
            }
            "newmtl" | "Kd" => {
                inline.push_str(line);
                inline.push('\n');
            }
            "Ka" | "Ks" | "Ns" | "illum" => {}
            "usemtl" => material = words.collect::<Vec<_>>().join(" "),
            "mtllib" => {
                for library in words {
                    if out.libraries.len() >= 16 {
                        return Err("OBJ exceeds 16 material libraries".into());
                    }
                    out.libraries.push(library.to_string());
                }
            }
            "" | "vn" | "vt" | "o" | "g" | "s" => {}
            _ => out.skipped = out.skipped.saturating_add(1),
        }
    }
    if out.faces.is_empty() {
        return Err("OBJ has no faces".into());
    }
    out.colors = materials(inline.as_bytes())?.0;
    Ok(out)
}

pub fn materials(bytes: &[u8]) -> Result<(BTreeMap<String, [f64; 3]>, usize), String> {
    let source = std::str::from_utf8(bytes).map_err(|_| "MTL is not UTF-8")?;
    let mut colors = BTreeMap::new();
    let mut name = String::new();
    let mut skipped = 0usize;
    for line in source.lines() {
        if line.len() > 65536 {
            return Err("OBJ/MTL line exceeds 65536 bytes".into());
        }
        let mut words = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        match words.next().unwrap_or_default() {
            "newmtl" => {
                if colors.len() >= 4096 {
                    return Err("MTL exceeds 4096 materials".into());
                }
                name = words.collect::<Vec<_>>().join(" ");
            }
            "Kd" => {
                let mut c = [0.0; 3];
                for v in &mut c {
                    *v = words
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                        .ok_or("invalid MTL diffuse color")?;
                }
                colors.insert(name.clone(), c);
            }
            "" | "Ka" | "Ks" | "Ns" | "illum" => {}
            _ => skipped = skipped.saturating_add(1),
        }
    }
    Ok((colors, skipped))
}

pub fn convert(
    obj: Obj,
    colors: &BTreeMap<String, [f64; 3]>,
) -> Result<(Vec<u8>, usize, usize), String> {
    let missing = obj
        .faces
        .iter()
        .filter(|(_, m)| !m.is_empty() && !colors.contains_key(m))
        .count();
    let faces: Vec<_> = obj
        .faces
        .into_iter()
        .map(|(corners, m)| MeshFace {
            corners,
            color: colors.get(&m).copied(),
        })
        .collect();
    let (text, open) = board_step::mesh(&faces, "OBJ model").map_err(|e| e.to_string())?;
    Ok((text.into_bytes(), open, missing))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indices_materials_and_invalid_input() {
        let obj = parse(
            b"mtllib colors.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf -3/1/1 -2/2/1 -1/3/1\n",
        )
        .unwrap();
        assert_eq!(obj.libraries, ["colors.mtl"]);
        let (colors, _) = materials(b"newmtl red\nKd 1 0 0\n").unwrap();
        let (step, open, missing) = convert(obj, &colors).unwrap();
        assert_eq!((open, missing), (1, 0));
        assert!(String::from_utf8(step).unwrap().contains("COLOUR_RGB"));
        assert!(parse(b"v 0 0 0\nf 0 1 2").is_err());
        assert!(parse(b"v NaN 0 0").is_err());
    }
}
