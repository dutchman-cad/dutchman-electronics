//! Bounded binary and ASCII STL triangles. STL carries no portable material color.
use crate::obj::Obj;
use std::collections::BTreeMap;
pub fn parse(bytes: &[u8]) -> Result<Obj, String> {
    if bytes.len() > crate::download::MAX_BYTES {
        return Err("STL byte limit".into());
    }
    let mut faces = Vec::new();
    let count = bytes
        .get(80..84)
        .and_then(|s| <[u8; 4]>::try_from(s).ok())
        .map(u32::from_le_bytes)
        .and_then(|n| usize::try_from(n).ok());
    if let Some(n) =
        count.filter(|n| n.checked_mul(50).and_then(|n| n.checked_add(84)) == Some(bytes.len()))
    {
        if n > 33_333 {
            return Err("STL exceeds 100000 vertices".into());
        }
        for record in bytes.get(84..).ok_or("STL header")?.as_chunks::<50>().0 {
            let mut corners = Vec::new();
            for v in record
                .get(12..48)
                .ok_or("STL triangle")?
                .as_chunks::<12>()
                .0
            {
                let mut p = [0.; 3];
                for (x, b) in p.iter_mut().zip(v.as_chunks::<4>().0) {
                    *x = f64::from(f32::from_le_bytes(*b));
                }
                corners.push(p);
            }
            faces.push((corners, String::new()));
        }
    } else {
        let text = std::str::from_utf8(bytes).map_err(|_| "truncated binary STL")?;
        let mut words = text.split_whitespace();
        if words.next() != Some("solid") {
            return Err("STL missing solid".into());
        }
        let mut corners = Vec::new();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            if w.next() != Some("vertex") {
                continue;
            }
            let mut p = [0.; 3];
            for x in &mut p {
                *x = w
                    .next()
                    .and_then(|x| x.parse().ok())
                    .ok_or("STL invalid vertex")?;
            }
            if w.next().is_some() {
                return Err("STL extra vertex values".into());
            }
            corners.push(p);
            if corners.len() == 3 {
                if faces.len() >= 33_333 {
                    return Err("STL vertex limit".into());
                }
                faces.push((std::mem::take(&mut corners), String::new()));
            }
        }
        if !corners.is_empty()
            || !text
                .trim_end()
                .lines()
                .last()
                .is_some_and(|s| s.trim_start().starts_with("endsolid"))
        {
            return Err("truncated ASCII STL".into());
        }
    }
    if faces.is_empty() {
        return Err("STL has no triangles".into());
    }
    for (corners, _) in &mut faces {
        for p in corners {
            if p.iter().any(|x| !x.is_finite() || x.abs() > 1e6) {
                return Err("STL invalid position".into());
            }
            p[1] = -p[1];
        }
    }
    Ok(Obj {
        faces,
        libraries: Vec::new(),
        skipped: 1,
        colors: BTreeMap::from([(String::new(), [0.7; 3])]),
        ..Default::default()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binary_ascii_frame_gray_and_truncation() {
        let ascii=b"solid test\nfacet normal 0 0 1\nouter loop\nvertex 0 1 0\nvertex 1 1 0\nvertex 0 2 0\nendloop\nendfacet\nendsolid test";
        let a = parse(ascii).unwrap();
        assert_eq!(a.faces[0].0[0], [0., -1., 0.]);
        assert_eq!(a.skipped, 1);
        assert_eq!(a.colors[""], [0.7; 3]);
        let mut bin = vec![0; 80];
        bin.extend(1u32.to_le_bytes());
        bin.extend([0; 12]);
        for p in [[0f32, 1., 0.], [1., 1., 0.], [0., 2., 0.]] {
            for x in p {
                bin.extend(x.to_le_bytes());
            }
        }
        bin.extend([0; 2]);
        assert_eq!(parse(&bin).unwrap().faces, a.faces);
        bin.pop();
        assert!(parse(&bin).is_err());
        assert!(parse(b"solid test\nvertex NaN 0 0\nendsolid").is_err());
    }
}
