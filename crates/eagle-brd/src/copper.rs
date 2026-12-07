//! Copper observed in the pinned SparkFun boards; see docs/eagle/format-notes.md.
use super::*;
type Attrs = BTreeMap<String, String>;
const LIMIT: usize = 200_000;
#[derive(Default)]
pub(super) struct Saved {
    library: String,
    package: String,
    net: String,
    packages: BTreeMap<(String, String), Vec<(String, Attrs)>>,
    elements: Vec<Attrs>,
    wires: Vec<(String, Attrs)>,
    pours: BTreeMap<String, usize>,
    count: usize,
}
fn get<'a>(a: &'a Attrs, k: &str) -> Result<&'a str, ReadError> {
    a.get(k)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("missing {k}")))
}
fn n(a: &Attrs, k: &str) -> Result<f64, ReadError> {
    num(get(a, k)?)
}
fn positive(a: &Attrs, k: &str) -> Result<f64, ReadError> {
    let v = n(a, k)?;
    if v <= 0.0 {
        return Err(invalid("nonpositive copper dimension"));
    }
    Ok(v)
}
fn rot(a: &Attrs) -> Result<(bool, f64), ReadError> {
    let s = a.get("rot").map(String::as_str).unwrap_or("R0");
    let (mirror, s) = match s.strip_prefix('M') {
        Some(s) => (true, s),
        None => (false, s),
    };
    Ok((
        mirror,
        num(s
            .strip_prefix('R')
            .ok_or_else(|| invalid("unsupported rotation"))?)?,
    ))
}
fn point(a: &Attrs) -> Result<Point, ReadError> {
    Ok(Point {
        x: n(a, "x")?,
        y: n(a, "y")?,
    })
}
fn transform(p: Point, origin: Point, angle: f64, mirror: bool) -> Point {
    let (s, c) = angle.to_radians().sin_cos();
    let x = if mirror { -p.x } else { p.x };
    Point {
        x: origin.x + c * x - s * p.y,
        y: origin.y + s * x + c * p.y,
    }
}
impl Saved {
    pub(super) fn capture(
        &mut self,
        path: &[String],
        tag: &str,
        a: &Attrs,
    ) -> Result<bool, ReadError> {
        let parent = path.last().map(String::as_str);
        let board = path.iter().any(|p| p == "board");
        if !board {
            return Ok(false);
        }
        if tag == "library" && parent == Some("libraries") {
            self.library = get(a, "name")?.into();
        }
        if tag == "package" && parent == Some("packages") {
            self.package = get(a, "name")?.into();
            if self
                .packages
                .insert((self.library.clone(), self.package.clone()), Vec::new())
                .is_some()
            {
                return Err(invalid("duplicate package"));
            }
        }
        if tag == "signal" && parent == Some("signals") {
            self.net = get(a, "name")?.into();
        }
        let used = match (tag, parent) {
            ("smd" | "pad", Some("package")) => {
                self.packages
                    .get_mut(&(self.library.clone(), self.package.clone()))
                    .ok_or_else(|| invalid("missing package"))?
                    .push((tag.into(), a.clone()));
                true
            }
            ("element", Some("elements")) => {
                self.elements.push(a.clone());
                true
            }
            ("wire", Some("signal")) => {
                self.wires.push((self.net.clone(), a.clone()));
                true
            }
            ("polygon", Some("signal")) => {
                *self.pours.entry(get(a, "layer")?.into()).or_default() += 1;
                true
            }
            _ => false,
        };
        if used {
            self.count += 1;
            if self.count > LIMIT {
                return Err(invalid("copper object limit exceeded"));
            }
        }
        Ok(used)
    }
    pub(super) fn draw(self, ids: &[u8], out: &mut ReadOutcome) -> Result<(), ReadError> {
        for (layer, count) in self.pours {
            note(&mut out.notes,Severity::Dropped,format!("{count} unresolved polygon pours on layer {layer}: saved boundaries are not computed fills"));
        }
        let mut omitted = BTreeMap::<String, usize>::new();
        for (net, a) in self.wires {
            let id = get(&a, "layer")?;
            let layer = ids.iter().position(|v| v.to_string() == id);
            let Some(layer) = layer else {
                *omitted.entry(id.into()).or_default() += 1;
                continue;
            };
            let e = Edge {
                a: Point {
                    x: n(&a, "x1")?,
                    y: n(&a, "y1")?,
                },
                b: Point {
                    x: n(&a, "x2")?,
                    y: n(&a, "y2")?,
                },
                curve: a.get("curve").map(|v| num(v)).transpose()?.unwrap_or(0.0),
            };
            let width = positive(&a, "width")?;
            let item = match segment(&e)? {
                Segment::Line { from, to } => CopperItem::Track {
                    layer,
                    from,
                    to,
                    width,
                    net: Some(net),
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => {
                    let (start_deg, end_deg) = if clockwise {
                        (end_deg, start_deg)
                    } else {
                        (start_deg, end_deg)
                    };
                    CopperItem::TrackArc {
                        layer,
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        net: Some(net),
                    }
                }
            };
            out.board.copper.push(item);
        }
        for (id, count) in omitted {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!("{count} signal wires on unstacked/noncopper layer {id}"),
            );
        }
        let mut expanded = 0usize;
        let mut drills = 0usize;
        let mut assumed = 0usize;
        for el in self.elements {
            let owner = get(&el, "name")?.to_string();
            let origin = point(&el)?;
            let (mirror, angle) = rot(&el)?;
            let key = (
                get(&el, "library")?.to_string(),
                get(&el, "package")?.to_string(),
            );
            out.board.components.push(Placement {
                designator: owner.clone(),
                footprint: key.1.clone(),
                at: origin,
                rotation_deg: angle,
                side: if mirror { Side::Bottom } else { Side::Top },
                models: Vec::new(),
                models_hidden: false,
                source_kind: String::new(),
                comment: el.get("value").cloned().unwrap_or_default(),
                fitted: true,
                height: None,
            });
            let Some(pads) = self.packages.get(&key) else {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!(
                        "{owner}: missing saved package {}/{}; pads omitted",
                        key.0, key.1
                    ),
                );
                continue;
            };
            for (tag, a) in pads {
                let at = transform(point(a)?, origin, angle, mirror);
                let (pm, pa) = rot(a)?;
                if pm {
                    return Err(invalid("mirrored package-local pad rotation unsupported"));
                }
                let rotation = angle + if mirror { -pa } else { pa };
                let through = tag == "pad";
                let (shape, sx, sy, oct) = if through {
                    drills += 1;
                    let drill = positive(a, "drill")?;
                    let d = match a.get("diameter") {
                        Some(v) => num(v)?,
                        None => {
                            assumed += 1;
                            drill * 1.5
                        }
                    };
                    if d <= 0.0 {
                        return Err(invalid("invalid pad diameter"));
                    }
                    match a.get("shape").map(String::as_str).unwrap_or("round") {
                        "round" => (PadShape::Round, d, d, false),
                        "square" => (PadShape::Rectangle, d, d, false),
                        "octagon" => (PadShape::Rectangle, d, d, true),
                        other => {
                            note(
                                &mut out.notes,
                                Severity::Dropped,
                                format!("{owner}: unsupported pad shape {other}"),
                            );
                            continue;
                        }
                    }
                } else {
                    let r = a
                        .get("roundness")
                        .map(|v| num(v))
                        .transpose()?
                        .unwrap_or(0.0);
                    if !(0.0..=100.0).contains(&r) {
                        return Err(invalid("invalid SMD roundness"));
                    }
                    (
                        PadShape::RoundedRectangle {
                            radius_ratio: r / 200.0,
                        },
                        positive(a, "dx")?,
                        positive(a, "dy")?,
                        false,
                    )
                };
                let layers: Vec<usize> = if through {
                    (0..ids.len()).collect()
                } else {
                    let mut id: u8 = get(a, "layer")?.parse().map_err(invalid)?;
                    if mirror {
                        id = match id {
                            1 => 16,
                            16 => 1,
                            _ => id,
                        };
                    }
                    match ids.iter().position(|v| *v == id) {
                        Some(i) => vec![i],
                        None => {
                            note(
                                &mut out.notes,
                                Severity::Dropped,
                                format!("{owner}: SMD on unstacked layer {id}"),
                            );
                            continue;
                        }
                    }
                };
                for layer in layers {
                    expanded += 1;
                    if expanded > LIMIT {
                        return Err(invalid("expanded pad limit exceeded"));
                    }
                    let item = if oct {
                        let k = (2.0_f64.sqrt() - 1.0) * sx / 2.0;
                        let h = sx / 2.0;
                        let pts = [
                            (-k, -h),
                            (k, -h),
                            (h, -k),
                            (h, k),
                            (k, h),
                            (-k, h),
                            (-h, k),
                            (-h, -k),
                        ];
                        let mut segments = Vec::new();
                        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)).take(8) {
                            segments.push(Segment::Line {
                                from: transform(Point { x: a.0, y: a.1 }, at, rotation, false),
                                to: transform(Point { x: b.0, y: b.1 }, at, rotation, false),
                            });
                        }
                        CopperItem::PolygonPad {
                            layer,
                            at,
                            shapes: vec![Contour { segments }],
                            bottom: None,
                            inner: Vec::new(),
                            hole: None,
                            plated: false,
                            owner: Some(owner.clone()),
                            tented: [None; 2],
                            mask_expansion: [None; 2],
                        }
                    } else {
                        CopperItem::Pad {
                            layer,
                            at,
                            shape,
                            size_x: sx,
                            size_y: sy,
                            rotation_deg: rotation,
                            bottom: None,
                            inner: Vec::new(),
                            hole: None,
                            plated: false,
                            owner: Some(owner.clone()),
                            tented: [None; 2],
                            mask_expansion: [None; 2],
                        }
                    };
                    out.board.copper.push(item);
                }
            }
        }
        if drills > 0 {
            note(&mut out.notes,Severity::Dropped,format!("{drills} through-pad drills and plating not cut yet; copper repeated on each stacked layer"));
        }
        if assumed > 0 {
            note(&mut out.notes,Severity::Info,format!("{assumed} pads without diameter approximated as 1.5 times drill; automatic annulus rules not evaluated"));
        }
        Ok(())
    }
}
