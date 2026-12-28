//! Package outlines: the contour that `eda/data` gives each package, drawn for each of its parts.
//! Only a conversion asks for them.
//!
//! `PKG` starts a package, numbered in file order, and the `CT` ... `CE` before its first `PIN`
//! holds its contour; `CMP <n>` names the package. In `k10-model-placements` and
//! `k10-one-bottom-resistor` the pins (`PIN` in the package, `TOP` on the board) settle the
//! placement: turned like the part and moved to it, on both sides. A package used on the bottom is
//! a package of its own, already as seen from the top. See docs/odbpp/format-notes.md, "Package
//! outlines".
use super::*;
use board_model::{Contour, Graphic, Layer, LayerKind, LayerPurpose, Point, Segment};

/// The most packages, and contour points of all packages together.
const MAX_PACKAGES: usize = 100_000;
const MAX_POINTS: usize = 1_000_000;
/// The most contour points drawn for all parts together.
const MAX_DRAWN: usize = 250_000;
/// The record states no line width; this one, in mm, is ours.
const LINE_WIDTH: f64 = 0.1;

/// The contours of one package, each a closed ring of points.
#[derive(Debug, Default)]
struct Package {
    contours: Vec<Vec<Point>>,
    /// It holds a record that we do not understand, so its contours are not drawn.
    unread: bool,
}

/// The packages of `eda/data`, in file order.
fn parse(bytes: &[u8], job: Units) -> Result<Vec<Package>, ReadError> {
    let lines = text_lines(bytes, MAX_FEATURE_BYTES, "eda/data")?;
    let units = Units::of_file(lines.clone(), job, "eda/data")?;
    let mut packages: Vec<Package> = Vec::new();
    // Inside a package's own `CT` and before its pins.
    let (mut in_package, mut in_contour) = (false, false);
    let mut points = 0usize;
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let tag = words.first().copied().unwrap_or_default();
        match tag {
            "PKG" => {
                if packages.len() >= MAX_PACKAGES {
                    return Err(bad("eda/data has too many packages"));
                }
                packages.push(Package::default());
                in_package = true;
                in_contour = false;
                continue;
            }
            "PIN" | "NET" | "SNT" | "FID" => {
                in_package = false;
                continue;
            }
            _ => {}
        }
        let Some(package) = packages.last_mut().filter(|_| in_package) else {
            continue;
        };
        match tag {
            "CT" => in_contour = true,
            "CE" => in_contour = false,
            "OB" | "OS" if in_contour => {
                points = points.saturating_add(1);
                if points > MAX_POINTS {
                    return Err(bad("eda/data has too many package points"));
                }
                let at = words
                    .get(1)
                    .zip(words.get(2))
                    .and_then(|(x, y)| units.point(x, y));
                match at {
                    Some(p) if tag == "OB" => package.contours.push(vec![p]),
                    Some(p) => match package.contours.last_mut() {
                        Some(contour) => contour.push(p),
                        None => package.unread = true,
                    },
                    None => package.unread = true,
                }
            }
            "OE" if in_contour => {}
            _ if tag.starts_with(['#', '@', '&']) => {}
            // Another way to give the outline (none of our exports holds one), or an arc.
            _ => package.unread = true,
        }
    }
    Ok(packages)
}

/// A point of a package on the board: turned like the part, then moved to it.
fn placed(p: Point, at: Point, turn_deg: f64) -> Point {
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    Point {
        x: at.x + p.x * cos - p.y * sin,
        y: at.y + p.x * sin + p.y * cos,
    }
}

/// Draws the outline of each part's package on a layer of its own for each side. `numbers` holds
/// the package's number of each part of `board`, in order.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
    numbers: &[usize],
) -> Result<Vec<Note>, ReadError> {
    let dropped = |message: String| Note {
        severity: Severity::Dropped,
        message,
    };
    let path = format!("steps/{step}/eda/data");
    let packages = match tree.file(&path, MAX_FEATURE_BYTES)? {
        Some(bytes) => match parse(&bytes, job.info.units) {
            Ok(packages) => packages,
            Err(e) => {
                return Ok(vec![dropped(format!(
                    "ODB++: the outlines of the packages are omitted: {e}"
                ))]);
            }
        },
        None => Vec::new(),
    };
    let mut names = Budget::new(
        MAX_PART_NAME_BYTES,
        "the package outlines repeat too many bytes of part names",
    );
    let mut left = MAX_DRAWN;
    let (mut drawn, mut without, mut over) = (0usize, 0usize, 0usize);
    let mut graphics = Vec::new();
    let mut layers: BTreeMap<bool, usize> = BTreeMap::new();
    for (part, number) in board.components.iter().zip(numbers) {
        let contours = packages
            .get(*number)
            .filter(|p| !p.unread && p.contours.iter().any(|c| c.len() > 2))
            .map(|p| &p.contours);
        let Some(contours) = contours else {
            without = without.saturating_add(1);
            continue;
        };
        let cost = contours
            .iter()
            .fold(0usize, |sum, c| sum.saturating_add(c.len()));
        let Some(rest) = left.checked_sub(cost) else {
            over = over.saturating_add(1);
            continue;
        };
        left = rest;
        drawn = drawn.saturating_add(1);
        let bottom = part.side == Side::Bottom;
        let index = match layers.get(&bottom) {
            Some(index) => *index,
            None => {
                let index = board.layers.len();
                board.layers.push(Layer {
                    name: format!("package outlines {}", if bottom { "bottom" } else { "top" }),
                    kind: LayerKind::Other,
                    side: Some(part.side),
                    position: None,
                    purpose: Some(LayerPurpose::ComponentOutline),
                    pair: None,
                    counts: None,
                });
                layers.insert(bottom, index);
                index
            }
        };
        for contour in contours {
            let points: Vec<Point> = contour
                .iter()
                .map(|p| placed(*p, part.at, part.rotation_deg))
                .collect();
            let mut segments: Vec<Segment> = points
                .windows(2)
                .filter_map(|w| w.first().zip(w.get(1)))
                .filter(|(a, b)| a != b)
                .map(|(a, b)| Segment::Line { from: *a, to: *b })
                .collect();
            if let Some((first, last)) = points.first().zip(points.last()) {
                if first != last {
                    segments.push(Segment::Line {
                        from: *last,
                        to: *first,
                    });
                }
            }
            if segments.is_empty() {
                continue;
            }
            graphics.push(Graphic::Path {
                layer: index,
                contour: Contour { segments },
                width: LINE_WIDTH,
                owner: Some(names.copy(&part.designator)?),
            });
        }
    }
    board.graphics.extend(graphics);
    if let (Some(top), Some(bottom)) = (layers.get(&false), layers.get(&true)) {
        for (layer, other) in [(top, bottom), (bottom, top)] {
            if let Some(layer) = board.layers.get_mut(*layer) {
                layer.pair = Some(*other);
            }
        }
    }
    let mut notes = Vec::new();
    if drawn > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "ODB++: the package outlines of {drawn} part(s) are drawn with lines \
                 {LINE_WIDTH} mm wide; the job states no width"
            ),
        });
    }
    if without > 0 {
        notes.push(dropped(format!(
            "ODB++: {without} part(s) have no package outline that we read; it is omitted"
        )));
    }
    if over > 0 {
        notes.push(dropped(format!(
            "ODB++: the package outlines of {over} part(s) are omitted: the outlines hold more \
             than {MAX_DRAWN} points"
        )));
    }
    Ok(notes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const DATA: &str = "UNITS=MM\nPKG A 1 0 0 1 1;\nCT\nOB 0 0 I\nOS 0 0\nOS 2 0\nOS 2 1\nOS 0 0\n\
                        OE\nCE\nPIN 1 S 0 0 0 E S\nCT\nOB 5 5 I\nOS 6 6\nOE\nCE\nPKG B 1 0 0 1 1;\n\
                        CT\nXX 1 2\nCE\n";

    #[test]
    fn a_package_keeps_its_own_contour_and_no_pins() {
        let packages = parse(DATA.as_bytes(), Units::Mm).unwrap();
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].contours.len(), 1);
        assert_eq!(packages[0].contours[0].len(), 5);
        assert!(!packages[0].unread);
        assert!(packages[1].unread, "an unknown record");
    }

    #[test]
    fn inches_are_the_files_own() {
        let inch = DATA.replace("UNITS=MM", "UNITS=INCH");
        let packages = parse(inch.as_bytes(), Units::Mm).unwrap();
        let far = packages[0].contours[0][2];
        assert!((far.x - 50.8).abs() < 1e-9 && far.y.abs() < 1e-9);
    }

    #[test]
    fn a_turned_point_lands_where_the_board_says() {
        // U2 of k10-model-placements: pin 1 at (-2, 0.5) in the package, the part at (125, -115)
        // with the record's angle 90, and the pin at (125.5, -113) on the board.
        let at = Point {
            x: 125.0,
            y: -115.0,
        };
        let pin = placed(Point { x: -2.0, y: 0.5 }, at, -90.0);
        assert!((pin.x - 125.5).abs() < 1e-9 && (pin.y + 113.0).abs() < 1e-9);
    }
}
