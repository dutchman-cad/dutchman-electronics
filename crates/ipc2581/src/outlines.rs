//! The outline that a package has for itself, drawn at each part that uses it. Only a read for another
//! program's design wants them. Measured from `tests/twins/k10-drawings`: see "Package outlines" in
//! docs/ipc2581/format-notes.md.
use super::*;

/// The most memory, in bytes, of all placed outlines together. Many parts can share one package.
const MAX_PLACED_BYTES: usize = 64 * 1024 * 1024;
/// What one line or arc of an outline spends of [`MAX_PLACED_BYTES`], rounded up.
const SEGMENT_BYTES: usize = 64;

/// The outline of a package, in the frame of its pins as they are seen from the top.
struct Outline {
    contour: Contour,
    width: f64,
}

/// The outline that is being read.
#[derive(Default)]
struct Open {
    /// It is the one inside `OtherSideView`.
    other_side: bool,
    points: Vec<Point>,
    curves: BTreeMap<usize, (Point, bool)>,
    width: f64,
    /// Something in it cannot be used.
    broken: bool,
}

impl Open {
    fn close(self) -> Option<Outline> {
        let ends = self.points.first().zip(self.points.last());
        let closed = self.points.len() >= 3 && ends.is_some_and(|(a, b)| near(*a, *b));
        (closed && !self.broken).then(|| Outline {
            contour: copper::joined(&self.points, &self.curves),
            width: self.width,
        })
    }
}

/// The outlines of the packages by name, the package's own one first and the one inside its
/// `OtherSideView` second, and how many outlines cannot be used.
type Outlines = (BTreeMap<String, [Option<Outline>; 2]>, usize);

/// The first pass bounds XML bytes, token sizes, depth, and event count before this pass runs.
fn packages(bytes: &[u8]) -> Result<Outlines, ReadError> {
    let mut r = Reader::from_reader(bytes);
    let mut units = Units::default();
    let mut path = Vec::<String>::new();
    let mut widths = BTreeMap::<String, f64>::new();
    let mut description = String::new();
    let mut package = None::<String>;
    let mut open = None::<Open>;
    let mut found = BTreeMap::<String, [Option<Outline>; 2]>::new();
    let mut unread = 0usize;
    loop {
        let event = r.read_event().map_err(bad)?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let mut a = attrs(&e, r.decoder())?;
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(bad)?
                    .to_string();
                units.open(&name, &mut a, empty)?;
                let parent = path.last().map(String::as_str);
                match name.as_str() {
                    "EntryLineDesc" => description = a.get("id").cloned().unwrap_or_default(),
                    "LineDesc" if parent == Some("EntryLineDesc") => {
                        if let Ok(width) = copper::width_of(&a) {
                            widths.insert(description.clone(), width);
                        }
                    }
                    "Package" if !empty => package = a.get("name").cloned(),
                    // The outline inside `AssemblyDrawing` is another one.
                    "Outline"
                        if package.is_some()
                            && matches!(parent, Some("Package" | "OtherSideView")) =>
                    {
                        if empty {
                            unread = unread.saturating_add(1);
                        } else {
                            open = Some(Open {
                                other_side: parent == Some("OtherSideView"),
                                ..Open::default()
                            });
                        }
                    }
                    _ => {
                        if let Some(outline) = open.as_mut() {
                            step(outline, &name, &a, &widths);
                        }
                    }
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(_) => {
                units.close();
                match path.pop().as_deref() {
                    Some("Outline") => {
                        if let Some((outline, name)) = open.take().zip(package.as_ref()) {
                            let index = usize::from(outline.other_side);
                            let slot = found.entry(name.clone()).or_default();
                            match (outline.close(), slot.get_mut(index)) {
                                (Some(outline), Some(place)) if place.is_none() => {
                                    *place = Some(outline);
                                }
                                _ => unread = unread.saturating_add(1),
                            }
                        }
                    }
                    Some("Package") => package = None,
                    _ => (),
                }
            }
            Event::Eof => break,
            _ => (),
        }
    }
    Ok((found, unread))
}

/// Takes one element inside an outline.
fn step(outline: &mut Open, name: &str, a: &Attrs, widths: &BTreeMap<String, f64>) {
    match name {
        "Polygon" => (),
        "PolyBegin" | "PolyStepSegment" | "PolyStepCurve" => {
            let Ok(to) = point(a, "x", "y") else {
                outline.broken = true;
                return;
            };
            // A second polygon in one outline was never seen.
            if (name == "PolyBegin") != outline.points.is_empty() {
                outline.broken = true;
                return;
            }
            if name == "PolyStepCurve" {
                let from = outline.points.last().copied();
                match from.and_then(|from| copper::curve_of(a, from, to)) {
                    Some(curve) => {
                        outline.curves.insert(outline.points.len(), curve);
                    }
                    None => outline.broken = true,
                }
            }
            outline.points.push(to);
        }
        "LineDescRef" => {
            let width = a.get("id").and_then(|id| widths.get(id));
            match width {
                Some(width) => outline.width = *width,
                None => outline.broken = true,
            }
        }
        _ => outline.broken = true,
    }
}

/// The outline where the part is: a part on the back is mirrored top to bottom, then turned.
fn at_part(contour: &Contour, part: &Placement) -> Contour {
    let back = part.side == Side::Bottom;
    let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
    let place = |p: Point| {
        let y = if back { -p.y } else { p.y };
        Point {
            x: part.at.x + p.x * cos - y * sin,
            y: part.at.y + p.x * sin + y * cos,
        }
    };
    let turn = |angle: f64| {
        let angle = if back { -angle } else { angle };
        (angle + part.rotation_deg).rem_euclid(360.0)
    };
    let segments = contour.segments.iter().map(|segment| match segment {
        Segment::Line { from, to } => Segment::Line {
            from: place(*from),
            to: place(*to),
        },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => Segment::Arc {
            center: place(*center),
            radius: *radius,
            start_deg: turn(*start_deg),
            end_deg: turn(*end_deg),
            clockwise: *clockwise != back,
        },
    });
    Contour {
        segments: segments.collect(),
    }
}

/// A name for a new layer that no layer of the board has.
fn free_name(layers: &[Layer], name: &str) -> String {
    let taken: BTreeSet<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
    if !taken.contains(name) {
        return name.to_string();
    }
    // One of these is free, as there are more of them than layers.
    (2..=layers.len().saturating_add(2))
        .map(|n| format!("{name} {n}"))
        .find(|name| !taken.contains(name.as_str()))
        .unwrap_or_default()
}

/// Draws the outline of each part's package at the part, on a layer of its own for each side.
pub(super) fn read(bytes: &[u8], out: &mut ReadOutcome) -> Result<(), ReadError> {
    let (packages, unread) = packages(bytes)?;
    let past = draw(&packages, out, MAX_PLACED_BYTES);
    for (count, what) in [
        (unread, "package outlines that cannot be read"),
        (past, "package outlines of parts past the drawing limit"),
    ] {
        if count > 0 {
            out.notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} {what} omitted"),
            });
        }
    }
    Ok(())
}

/// Draws within a limit of `most` bytes, and says how many outlines are past it.
fn draw(
    packages: &BTreeMap<String, [Option<Outline>; 2]>,
    out: &mut ReadOutcome,
    most: usize,
) -> usize {
    let mut room = Budget::new(most, "placed package outline limit");
    let mut past = 0usize;
    let mut added = Vec::new();
    for (side, name) in [
        (Side::Top, "Top component outlines"),
        (Side::Bottom, "Bottom component outlines"),
    ] {
        let layer = out.board.layers.len();
        let mut drawn = Vec::new();
        for part in out.board.components.iter().filter(|c| c.side == side) {
            let Some([own, other]) = packages.get(&part.footprint) else {
                continue;
            };
            let seen = match side {
                Side::Top => own.as_ref(),
                Side::Bottom => other.as_ref().or(own.as_ref()),
            };
            let Some(outline) = seen else {
                continue;
            };
            let bytes = outline.contour.segments.len().saturating_mul(SEGMENT_BYTES);
            let bytes = bytes.saturating_add(part.designator.len());
            if room.spend(bytes).is_err() {
                past = past.saturating_add(1);
                continue;
            }
            drawn.push(Graphic::Path {
                layer,
                contour: at_part(&outline.contour, part),
                width: outline.width,
                owner: Some(part.designator.clone()),
            });
        }
        if drawn.is_empty() {
            continue;
        }
        out.board.graphics.append(&mut drawn);
        out.board.layers.push(Layer {
            name: free_name(&out.board.layers, name),
            kind: LayerKind::Other,
            side: Some(side),
            position: None,
            purpose: Some(LayerPurpose::ComponentOutline),
            pair: None,
            counts: None,
        });
        added.push(layer);
    }
    if let [top, bottom] = *added.as_slice() {
        for (layer, pair) in [(top, bottom), (bottom, top)] {
            if let Some(layer) = out.board.layers.get_mut(layer) {
                layer.pair = Some(pair);
            }
        }
    }
    past
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(designator: &str, side: Side, rotation_deg: f64) -> Placement {
        Placement {
            designator: designator.into(),
            footprint: "P".into(),
            at: Point { x: 10.0, y: 20.0 },
            rotation_deg,
            side,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: String::new(),
            fitted: true,
            height: None,
            properties: BTreeMap::new(),
        }
    }

    /// A quarter circle from (2, 0) to (1, 1) about (1, 0).
    fn quarter() -> Contour {
        Contour {
            segments: vec![Segment::Arc {
                center: Point { x: 1.0, y: 0.0 },
                radius: 1.0,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: false,
            }],
        }
    }

    #[test]
    fn an_arc_of_a_back_part_is_mirrored_and_turned() {
        // Mirrored it runs from (2, 0) to (1, -1), and turned by 90 from (0, 2) to (1, 1).
        for (side, start, end, turned) in [
            (Side::Top, 90.0, 180.0, false),
            (Side::Bottom, 90.0, 0.0, true),
        ] {
            let placed = at_part(&quarter(), &part("U1", side, 90.0));
            let [Segment::Arc {
                center,
                start_deg,
                end_deg,
                clockwise,
                ..
            }] = placed.segments.as_slice()
            else {
                panic!("{placed:?}");
            };
            assert!(near(*center, Point { x: 10.0, y: 21.0 }));
            assert!((start_deg - start).abs() < 1e-9 && (end_deg - end).abs() < 1e-9);
            assert_eq!(*clockwise, turned);
        }
    }

    #[test]
    fn outlines_past_the_limit_are_counted() {
        let outline = Outline {
            contour: quarter(),
            width: 0.1,
        };
        let packages = BTreeMap::from([("P".to_string(), [Some(outline), None])]);
        let mut out = ReadOutcome::default();
        for (designator, side) in [("U1", Side::Top), ("U2", Side::Bottom), ("U3", Side::Top)] {
            out.board.components.push(part(designator, side, 0.0));
        }
        let most = 2 * (SEGMENT_BYTES + "U1".len());
        assert_eq!(draw(&packages, &mut out, most), 1);
        assert_eq!((out.board.graphics.len(), out.board.layers.len()), (2, 1));
    }

    #[test]
    fn a_new_layer_takes_no_name_of_the_file() {
        let layer = |name: &str| layer_of(name.into(), "DOCUMENT", None);
        let layers = [layer("A"), layer("A 2")];
        assert_eq!(free_name(&layers, "A"), "A 3");
        assert_eq!(free_name(&layers, "B"), "B");
    }
}
