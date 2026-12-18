//! Bounded faceted models. Shared edges determine whether each connected piece is a solid.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// A mesh face, in millimeters, with an optional diffuse material color.
#[derive(Clone, Debug)]
pub struct MeshFace {
    pub corners: Vec<[f64; 3]>,
    pub color: Option<[f64; 3]>,
}

/// Write planar polygons as faceted solids, retaining open pieces as surface models.
/// Returns the STEP text and number of pieces that could not close.
pub fn mesh(faces: &[MeshFace], name: &str) -> Result<(String, usize), StepError> {
    check_text(name)?;
    if faces.is_empty() || faces.len() > 100_000 {
        return Err(StepError::TooLarge("mesh needs 1 to 100000 faces".into()));
    }
    if faces
        .iter()
        .fold(0usize, |n, f| n.saturating_add(f.corners.len()))
        > 600_000
    {
        return Err(StepError::TooLarge("mesh exceeds 600000 corners".into()));
    }
    let mut w = Writer::default();
    let mut points = BTreeMap::new();
    let mut edges: BTreeMap<(usize, usize), Vec<(usize, bool)>> = BTreeMap::new();
    let mut face_ids = Vec::new();
    let mut styles = BTreeMap::new();
    for (index, face) in faces.iter().enumerate() {
        if !(3..=256).contains(&face.corners.len()) {
            return Err(StepError::Outline(
                "mesh face needs 3 to 256 corners".into(),
            ));
        }
        let mut ids = Vec::new();
        for p in &face.corners {
            if p.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
                return Err(StepError::Outline("invalid mesh coordinate".into()));
            }
            let key = p.map(|v| (v * 1e7).round() as i64);
            if points.len() >= 100_000 && !points.contains_key(&key) {
                return Err(StepError::TooLarge("mesh exceeds 100000 vertices".into()));
            }
            let id = *points
                .entry(key)
                .or_insert_with(|| w.point(p[0], p[1], p[2]));
            if ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        if ids.first() == ids.last() {
            ids.pop();
        }
        if ids.len() < 3 {
            return Err(StepError::Outline("collapsed mesh face".into()));
        }
        for (i, a) in ids.iter().enumerate() {
            let b = ids
                .get(i.saturating_add(1))
                .or_else(|| ids.first())
                .ok_or_else(|| StepError::Outline("empty face".into()))?;
            edges
                .entry(((*a).min(*b), (*a).max(*b)))
                .or_default()
                .push((index, a < b));
        }
        let lp = w.add(format!("POLY_LOOP('',({}))", id_list(&ids)));
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let first = *face
            .corners
            .first()
            .ok_or_else(|| StepError::Outline("empty mesh face".into()))?;
        let second = *face
            .corners
            .get(1)
            .ok_or_else(|| StepError::Outline("short mesh face".into()))?;
        let third = *face
            .corners
            .get(2)
            .ok_or_else(|| StepError::Outline("short mesh face".into()))?;
        let u = [
            second[0] - first[0],
            second[1] - first[1],
            second[2] - first[2],
        ];
        let v = [
            third[0] - first[0],
            third[1] - first[1],
            third[2] - first[2],
        ];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if n.iter().map(|x| x * x).sum::<f64>() < 1e-24 {
            return Err(StepError::Outline("mesh face has no area".into()));
        }
        let norm = n.iter().map(|x| x * x).sum::<f64>().sqrt();
        let n = n.map(|x| x / norm);
        let length = u.iter().map(|x| x * x).sum::<f64>().sqrt();
        let u = u.map(|x| x / length);
        if face.corners.iter().any(|p| {
            ((p[0] - first[0]) * n[0] + (p[1] - first[1]) * n[1] + (p[2] - first[2]) * n[2]).abs()
                > 1e-7
        }) {
            return Err(StepError::Outline(
                "nonplanar mesh polygon needs triangles".into(),
            ));
        }
        let placement = w.placement(first, n, u);
        let plane = w.add(format!("PLANE('',#{placement})"));
        let id = w.add(format!("FACE_SURFACE('',(#{bound}),#{plane},.T.)"));
        face_ids.push(id);
        if let Some(c) = face.color {
            if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
                return Err(StepError::Outline("invalid mesh color".into()));
            }
            let key = c.map(f64::to_bits);
            let assignment = if let Some(id) = styles.get(&key) {
                *id
            } else {
                let rgb = w.add(format!(
                    "COLOUR_RGB('',{},{},{})",
                    real(c[0]),
                    real(c[1]),
                    real(c[2])
                ));
                let fill = w.add(format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
                let area = w.add(format!("FILL_AREA_STYLE('',(#{fill}))"));
                let surface = w.add(format!("SURFACE_STYLE_FILL_AREA(#{area})"));
                let side = w.add(format!("SURFACE_SIDE_STYLE('',(#{surface}))"));
                let usage = w.add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
                let assignment = w.add(format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
                styles.insert(key, assignment);
                assignment
            };
            w.add(format!("STYLED_ITEM('',(#{assignment}),#{id})"));
        }
    }
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
    let mut bad = BTreeSet::new();
    for uses in edges.values() {
        let closed = uses.len() == 2 && uses.first().map(|v| v.1) != uses.get(1).map(|v| v.1);
        if let Some((first, _)) = uses.first() {
            if let Some(n) = neighbors.get_mut(*first) {
                n.extend(uses.iter().map(|v| v.0));
            }
        }
        for (i, _) in uses {
            if !closed {
                bad.insert(*i);
            }
            if let Some(n) = neighbors.get_mut(*i) {
                if let Some(first) = uses.first() {
                    n.push(first.0);
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();
    let mut open = 0usize;
    for start in 0..faces.len() {
        if !seen.insert(start) {
            continue;
        }
        let mut pending = vec![start];
        let mut group = Vec::new();
        let mut closed = true;
        while let Some(i) = pending.pop() {
            closed &= !bad.contains(&i);
            if let Some(id) = face_ids.get(i) {
                group.push(*id);
            }
            if let Some(n) = neighbors.get(i) {
                for j in n {
                    if seen.insert(*j) {
                        pending.push(*j);
                    }
                }
            }
        }
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        let shell = w.add(format!("{kind}('',({}))", id_list(&group)));
        items.push(if closed {
            w.add(format!("FACETED_BREP({},#{shell})", text(name)))
        } else {
            open = open.saturating_add(1);
            w.add(format!(
                "SHELL_BASED_SURFACE_MODEL({},(#{shell}))",
                text(name)
            ))
        });
    }
    Ok((
        finish(w, &items, name, "Faceted model")
            .replace("ADVANCED_BREP_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION"),
        open,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tetrahedron_and_open_triangle() {
        let a = [0.0, 0.0, 0.0];
        let b = [1.0, 0.0, 0.0];
        let c = [0.0, 1.0, 0.0];
        let d = [0.0, 0.0, 1.0];
        let faces: Vec<_> = [vec![a, c, b], vec![a, b, d], vec![b, c, d], vec![c, a, d]]
            .into_iter()
            .map(|corners| MeshFace {
                corners,
                color: Some([1.0, 0.0, 0.0]),
            })
            .collect();
        let (s, n) = mesh(&faces, "test").unwrap();
        assert_eq!(n, 0);
        assert!(s.contains("FACETED_BREP"));
        assert!(s.contains("COLOUR_RGB"));
        let (s, n) = mesh(&faces[..1], "test").unwrap();
        assert_eq!(n, 1);
        assert!(s.contains("OPEN_SHELL"));
        let warped = MeshFace {
            corners: vec![a, b, [1.0, 1.0, 0.1], c],
            color: None,
        };
        assert!(mesh(&[warped], "warped").is_err());
        let mut invalid = faces;
        invalid[0].corners[0][0] = f64::NAN;
        assert!(mesh(&invalid, "test").is_err());
    }
}
