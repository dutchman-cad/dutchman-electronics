//! Closed solids with planar faces (and round pits), for the bodies of parts whose package is
//! not a straight extrusion: a molded body with sloped sides, a chamfered corner, a pin that
//! tapers. A [`Polyhedron`] is written as one `MANIFOLD_SOLID_BREP` of planar faces joined along
//! shared straight edges, so it is exact, not a mesh. A [`Pit`] is a round blind hole in a flat
//! top face (a pin-1 dimple), with a true cylindrical wall.

use super::*;

/// The most faces one polyhedron may have.
pub const MAX_FACES: usize = 1_024;
/// Maximum round pits in one polyhedron, checked before constructing faces.
pub const MAX_PITS: usize = 1_024;
/// The most corners one face may have.
pub const MAX_FACE_CORNERS: usize = 256;
/// The most shapes [`shapes`] writes into one file.
pub const MAX_SHAPES: usize = MAX_SOLIDS;
/// Two corners closer than this (mm) are one corner.
const CORNER: f64 = 1e-7;

/// A round blind hole sunk into a polyhedron's flat top face, `depth` deep.
#[derive(Clone, Debug, PartialEq)]
pub struct Pit {
    /// The circle's center in the top face's plane: x, y.
    pub center: [f64; 2],
    pub radius: f64,
    pub depth: f64,
}

/// A closed solid of planar faces. Each face lists its corners counter-clockwise seen from
/// outside the solid; two faces that meet share both ends of their common edge, and a corner
/// that lies on another face's edge is a corner of that edge too (no T-junctions).
#[derive(Clone, Debug, PartialEq)]
pub struct Polyhedron {
    pub faces: Vec<Vec<[f64; 3]>>,
    /// Pits sunk into the horizontal face that faces up and holds each circle.
    pub pits: Vec<Pit>,
}

/// One closed solid of a [`shapes`] file.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// An outline extruded along an axis.
    Extrusion(Solid),
    /// A solid of planar faces.
    Polyhedron(Polyhedron),
}

/// Writes several closed solids as one STEP file, each a `MANIFOLD_SOLID_BREP` named `name`;
/// like [`solids`], with solids of planar faces too. An error when none is given, more than
/// [`MAX_SHAPES`], or one cannot make a closed solid.
pub fn shapes(list: &[Shape], name: &str, description: &str) -> Result<BoardStep, StepError> {
    check_text(name)?;
    check_text(description)?;
    if list.is_empty() {
        return Err(StepError::Size("no solids were given".into()));
    }
    if list.len() > MAX_SHAPES {
        return Err(StepError::TooLarge(format!(
            "more than {MAX_SHAPES} solids"
        )));
    }
    let mut stats = Stats::default();
    let mut w = Writer::default();
    let mut breps = Vec::new();
    let mut thickness = 0.0f64;
    for shape in list {
        match shape {
            Shape::Extrusion(s) => {
                breps.push(extrusion(&mut w, s, name, &mut stats)?);
                thickness = thickness.max(s.to - s.from);
            }
            Shape::Polyhedron(p) => {
                breps.push(polyhedron(&mut w, p, name, &mut stats)?);
                let zs = p.faces.iter().flatten().map(|c| c[2]);
                let lo = zs.clone().fold(f64::INFINITY, f64::min);
                let hi = zs.fold(f64::NEG_INFINITY, f64::max);
                thickness = thickness.max(hi - lo);
            }
        }
    }
    w.turn = 0;
    Ok(BoardStep {
        text: finish(w, &breps, name, description),
        notes: Vec::new(),
        stats,
        thickness,
        holes: Vec::new(),
        merged: Vec::new(),
        edge_holes: Vec::new(),
    })
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let n = dot(a, a).sqrt();
    (n > 1e-12).then(|| [a[0] / n, a[1] / n, a[2] / n])
}

/// A face's outward normal (Newell's sum of its corners), `None` for a face without area.
fn normal(corners: &[[f64; 3]]) -> Option<[f64; 3]> {
    let mut n = [0.0; 3];
    for (i, a) in corners.iter().enumerate() {
        let b = corners.get((i + 1) % corners.len())?;
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    unit(n)
}

/// Adds one [`Polyhedron`] to `w` and returns the id of its `MANIFOLD_SOLID_BREP`.
fn polyhedron(
    w: &mut Writer,
    p: &Polyhedron,
    name: &str,
    stats: &mut Stats,
) -> Result<usize, StepError> {
    if p.faces.len() < 4 {
        return Err(StepError::Outline(
            "a solid of planar faces needs at least four faces".into(),
        ));
    }
    if p.faces.len() > MAX_FACES {
        return Err(StepError::TooLarge(format!(
            "a solid of more than {MAX_FACES} faces"
        )));
    }
    if p.pits.len() > MAX_PITS {
        return Err(StepError::TooLarge(format!(
            "a solid of more than {MAX_PITS} pits"
        )));
    }
    // The corners, each once.
    let mut corners: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    for face in &p.faces {
        if face.len() < 3 || face.len() > MAX_FACE_CORNERS {
            return Err(StepError::Outline(format!(
                "a face of {} corners",
                face.len()
            )));
        }
        let mut ids = Vec::new();
        for c in face {
            if !c.iter().all(|v| v.is_finite()) {
                return Err(StepError::Outline("a corner is not a number".into()));
            }
            let id = match corners
                .iter()
                .position(|k| dot(sub(*k, *c), sub(*k, *c)).sqrt() < CORNER)
            {
                Some(id) => id,
                None => {
                    corners.push(*c);
                    corners.len() - 1
                }
            };
            if ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        while ids.len() > 1 && ids.first() == ids.last() {
            ids.pop();
        }
        if ids.len() < 3 {
            return Err(StepError::Outline("a face collapses to a line".into()));
        }
        faces.push(ids);
    }
    // The vertices.
    let mut vertex = Vec::new();
    for c in &corners {
        let point = w.point(c[0], c[1], c[2]);
        vertex.push(w.add(format!("VERTEX_POINT('',#{point})")));
    }
    stats.vertices = stats.vertices.saturating_add(corners.len());
    // The edges: one curve for each pair of corners, from the lower id to the higher.
    let mut edges: std::collections::BTreeMap<(usize, usize), (usize, u8)> = Default::default();
    for face in &faces {
        for (i, &a) in face.iter().enumerate() {
            let Some(&b) = face.get((i + 1) % face.len()) else {
                continue;
            };
            let (lo, hi, forward) = if a < b { (a, b, 0u8) } else { (b, a, 1u8) };
            match edges.get(&(lo, hi)).map(|e| e.1) {
                None => {
                    let (Some(&p0), Some(&p1), Some(&v0), Some(&v1)) = (
                        corners.get(lo),
                        corners.get(hi),
                        vertex.get(lo),
                        vertex.get(hi),
                    ) else {
                        continue;
                    };
                    let line = w.line(p0, p1);
                    let curve = w.add(format!("EDGE_CURVE('',#{v0},#{v1},#{line},.T.)"));
                    // Bit 0: used low to high; bit 1: used high to low.
                    edges.insert((lo, hi), (curve, 1 << forward));
                }
                Some(used) => {
                    if used & (1 << forward) != 0 {
                        return Err(StepError::Outline(
                            "two faces run the same way along one edge".into(),
                        ));
                    }
                    if let Some(e) = edges.get_mut(&(lo, hi)) {
                        e.1 |= 1 << forward;
                    }
                }
            }
        }
    }
    if edges.values().any(|(_, used)| *used != 3) {
        return Err(StepError::Outline(
            "the faces do not close into a solid".into(),
        ));
    }
    stats.edges = stats.edges.saturating_add(edges.len());
    // The faces.
    let mut ids = Vec::new();
    let mut bounds_of: Vec<Vec<usize>> = Vec::new();
    let mut planes: Vec<usize> = Vec::new();
    for face in &faces {
        let mut loop_edges = Vec::new();
        for (i, &a) in face.iter().enumerate() {
            let Some(&b) = face.get((i + 1) % face.len()) else {
                continue;
            };
            let (lo, hi, forward) = if a < b { (a, b, true) } else { (b, a, false) };
            if let Some((curve, _)) = edges.get(&(lo, hi)) {
                loop_edges.push((Edge3 { id: *curve }, forward));
            }
        }
        let outline: Vec<[f64; 3]> = face
            .iter()
            .filter_map(|&i| corners.get(i).copied())
            .collect();
        let (Some(n), Some(first), Some(second)) =
            (normal(&outline), outline.first(), outline.get(1))
        else {
            return Err(StepError::Outline("a face encloses no area".into()));
        };
        let along = sub(*second, *first);
        let reference = unit(sub(
            along,
            [
                n[0] * dot(along, n),
                n[1] * dot(along, n),
                n[2] * dot(along, n),
            ],
        ))
        .ok_or_else(|| StepError::Outline("a face edge has no length".into()))?;
        let lp = edge_loop(w, &loop_edges);
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let origin = w.placement(*first, n, reference);
        planes.push(w.add(format!("PLANE('',#{origin})")));
        bounds_of.push(vec![bound]);
    }
    // The pits, sunk into the upward horizontal face that holds each circle.
    for pit in &p.pits {
        if !(pit.radius > TOLERANCE && pit.depth > TOLERANCE && pit.radius.is_finite()) {
            return Err(StepError::Outline("a pit has no size".into()));
        }
        let center = Point {
            x: pit.center[0],
            y: pit.center[1],
        };
        let host = p.faces.iter().enumerate().find(|(_, face)| {
            let flat = face
                .first()
                .map(|f| face.iter().all(|c| (c[2] - f[2]).abs() < CORNER))
                .unwrap_or(false);
            let up = normal(face).is_some_and(|n| n[2] > 0.999_999);
            let outline: Vec<Point> = face.iter().map(|c| Point { x: c[0], y: c[1] }).collect();
            flat && up
                && (0..16).all(|k| {
                    let a = f64::from(k) * PI / 8.0;
                    inside(
                        &outline,
                        Point {
                            x: center.x + pit.radius * a.cos(),
                            y: center.y + pit.radius * a.sin(),
                        },
                    )
                })
        });
        let Some((index, face)) = host else {
            return Err(StepError::Outline(
                "a pit does not lie inside an upward flat face".into(),
            ));
        };
        let Some(top) = face.first().map(|c| c[2]) else {
            continue;
        };
        let floor = top - pit.depth;
        let mut circle = circle_edges(center, pit.radius);
        reverse(&mut circle);
        let r = ring(w, circle, (floor, top), stats);
        let mut pit_side = Vec::new();
        side_faces(w, &r, floor, &mut pit_side);
        ids.extend(pit_side);
        let forward: Vec<(Edge3, bool)> = r.top.iter().map(|e| (*e, true)).collect();
        let backward: Vec<(Edge3, bool)> = r.bottom.iter().rev().map(|e| (*e, false)).collect();
        let end = edge_loop(w, &backward);
        let end_bound = w.add(format!("FACE_OUTER_BOUND('',#{end},.T.)"));
        let plane = w.placement([0.0, 0.0, floor], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let surface = w.add(format!("PLANE('',#{plane})"));
        ids.push(w.add(format!("ADVANCED_FACE('',(#{end_bound}),#{surface},.T.)")));
        let rim = edge_loop(w, &forward);
        let rim_bound = w.add(format!("FACE_BOUND('',#{rim},.T.)"));
        if let Some(b) = bounds_of.get_mut(index) {
            b.push(rim_bound);
        }
        stats.openings = stats.openings.saturating_add(1);
    }
    for (bounds, plane) in bounds_of.iter().zip(&planes) {
        ids.push(w.add(format!(
            "ADVANCED_FACE('',({}),#{plane},.T.)",
            bounds
                .iter()
                .map(|b| format!("#{b}"))
                .collect::<Vec<_>>()
                .join(",")
        )));
    }
    stats.faces = stats.faces.saturating_add(ids.len());
    let shell = w.add(format!("CLOSED_SHELL('',({}))", id_list(&ids)));
    Ok(w.add(format!("MANIFOLD_SOLID_BREP({},#{shell})", text(name))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of the given size on the origin.
    fn cuboid(x: f64, y: f64, z: f64) -> Polyhedron {
        let p = |a: f64, b: f64, c: f64| [a, b, c];
        Polyhedron {
            faces: vec![
                vec![
                    p(0.0, 0.0, 0.0),
                    p(0.0, y, 0.0),
                    p(x, y, 0.0),
                    p(x, 0.0, 0.0),
                ],
                vec![p(0.0, 0.0, z), p(x, 0.0, z), p(x, y, z), p(0.0, y, z)],
                vec![
                    p(0.0, 0.0, 0.0),
                    p(x, 0.0, 0.0),
                    p(x, 0.0, z),
                    p(0.0, 0.0, z),
                ],
                vec![p(x, 0.0, 0.0), p(x, y, 0.0), p(x, y, z), p(x, 0.0, z)],
                vec![p(x, y, 0.0), p(0.0, y, 0.0), p(0.0, y, z), p(x, y, z)],
                vec![
                    p(0.0, y, 0.0),
                    p(0.0, 0.0, 0.0),
                    p(0.0, 0.0, z),
                    p(0.0, y, z),
                ],
            ],
            pits: Vec::new(),
        }
    }

    #[test]
    fn excessive_pits_are_rejected_before_geometry() {
        let mut b = cuboid(4.0, 4.0, 1.0);
        for _ in 0..=MAX_PITS {
            b.pits.push(Pit {
                center: [2.0, 2.0],
                radius: 0.5,
                depth: 0.2,
            });
        }
        assert!(matches!(
            shapes(&[Shape::Polyhedron(b)], "pitted", "test"),
            Err(StepError::TooLarge(message)) if message.contains("pits")
        ));
    }

    #[test]
    fn a_cuboid_is_a_closed_shell_of_six_planes() -> Result<(), StepError> {
        let step = shapes(&[Shape::Polyhedron(cuboid(2.0, 1.0, 0.5))], "box", "test")?;
        assert_eq!(step.stats.faces, 6);
        assert_eq!(step.stats.edges, 12);
        assert_eq!(step.stats.vertices, 8);
        assert_eq!(step.text.matches("MANIFOLD_SOLID_BREP").count(), 1);
        assert_eq!(step.text.matches("PLANE(").count(), 6);
        assert!((step.thickness - 0.5).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn a_pit_adds_a_wall_a_floor_and_a_rim() -> Result<(), StepError> {
        let mut b = cuboid(4.0, 4.0, 1.0);
        b.pits.push(Pit {
            center: [2.0, 2.0],
            radius: 0.5,
            depth: 0.2,
        });
        let step = shapes(&[Shape::Polyhedron(b)], "pitted", "test")?;
        // Six planar faces, two half-cylinder walls, one floor.
        assert_eq!(step.stats.faces, 9);
        assert_eq!(step.stats.openings, 1);
        assert_eq!(step.text.matches("CYLINDRICAL_SURFACE").count(), 2);
        Ok(())
    }

    #[test]
    fn an_open_shell_a_pit_off_the_face_and_a_flat_solid_are_refused() {
        let mut open = cuboid(1.0, 1.0, 1.0);
        open.faces.pop();
        assert!(shapes(&[Shape::Polyhedron(open)], "open", "test").is_err());
        let mut off = cuboid(1.0, 1.0, 1.0);
        off.pits.push(Pit {
            center: [0.9, 0.5],
            radius: 0.5,
            depth: 0.1,
        });
        assert!(shapes(&[Shape::Polyhedron(off)], "off", "test").is_err());
        let mut flat = cuboid(1.0, 1.0, 1.0);
        flat.faces = flat.faces.into_iter().take(3).collect();
        assert!(shapes(&[Shape::Polyhedron(flat)], "flat", "test").is_err());
        assert!(shapes(&[], "none", "test").is_err());
    }
}
