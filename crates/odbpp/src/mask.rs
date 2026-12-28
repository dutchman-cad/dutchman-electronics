//! Solder mask: the pads of each `SOLDER_MASK` layer are the mask's openings, and a via is tented
//! on a side where no opening lies at its center. See docs/odbpp/format-notes.md for what each
//! record means and the export it was read in.
//!
//! The model is filled the way the IPC-2581 reader fills it: every opening is kept as an explicit
//! contour in [`Board::mask_openings`] (no expansion is guessed), a via's `tented` says per side
//! whether no opening lies at its center, and the pads' own tenting and expansion stay unsaid. The
//! size of each opening against the copper under it is measured and reported in a note; when
//! every opening on copper is larger by the same amount, that is the board's expansion rule.
use super::*;
use crate::copper::{contour, parse_as, Shape};
use board_model::{
    unsay_tenting, Contour, CopperItem, MaskOpening, MaskReach, PadShape, Point, Segment,
    MAX_MASK_REACH_TESTS,
};

/// Positions this close, in mm, are the same position.
const TOLERANCE: f64 = 0.001;
/// The most openings whose centers fall in one cell (a cell is [`TOLERANCE`] wide).
const MAX_PER_CELL: usize = 64;
/// The most copper items compared with one opening.
const MAX_CANDIDATES: usize = 64;
/// How every note of this module begins.
const NOTE: &str = "ODB++:";

const NOT_DRAWN: &str = "an arc with a stroke as wide as the circle it follows, which is not drawn";
/// The most openings drawn as lines, arcs, rings, and surfaces on the mask layers of one job.
const MAX_DRAWN: usize = 1_000_000;

/// The opening a drawing makes: a line with its round ends (the outline of an oval of its length
/// and width), an arc with its round ends, a ring, or a surface with its holes. `None` for a pad,
/// and for an arc whose stroke reaches its center.
fn drawing(shape: &Shape) -> Option<(Contour, Vec<Contour>)> {
    match shape {
        Shape::Track { from, to, width } => {
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let middle = Point {
                x: f64::midpoint(from.x, to.x),
                y: f64::midpoint(from.y, to.y),
            };
            let turn = dy.atan2(dx).to_degrees();
            let outline = pad_outline(PadShape::Oval, dx.hypot(dy) + width, *width, middle, turn);
            Some((outline, Vec::new()))
        }
        Shape::Arc {
            from,
            to,
            center,
            width,
        } => arc_outline(*from, *to, *center, *width).map(|outline| (outline, Vec::new())),
        Shape::Ring { at, outer, inner } => Some((circle(*at, *outer), vec![circle(*at, *inner)])),
        Shape::Outline { points, .. } => Some((contour(points), Vec::new())),
        Shape::Region { outer, holes } => {
            Some((contour(outer), holes.iter().map(|h| contour(h)).collect()))
        }
        Shape::Pad { .. } => None,
    }
}

fn circle(at: Point, diameter: f64) -> Contour {
    pad_outline(PadShape::Round, diameter, diameter, at, 0.0)
}

/// The outline of an arc's stroke. The record runs clockwise from `from`, so the same arc runs
/// counter-clockwise from `to`.
fn arc_outline(from: Point, to: Point, center: Point, width: f64) -> Option<Contour> {
    let radius = (from.x - center.x).hypot(from.y - center.y);
    let half = width / 2.0;
    if radius - half <= TOLERANCE {
        return None;
    }
    let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
    let start = angle(to);
    let sweep = (angle(from) - start).rem_euclid(360.0);
    let end = start + sweep;
    let arc = |center, radius, start_deg, end_deg, clockwise| Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    };
    Some(Contour {
        segments: vec![
            arc(center, radius + half, start, end, false),
            arc(from, half, end, end + 180.0, false),
            arc(center, radius - half, end, start, true),
            arc(to, half, start + 180.0, start + 360.0, false),
        ],
    })
}

/// One opening: where it is and the pad shape it was written as.
struct Opening {
    side: Side,
    at: Point,
    shape: PadShape,
    size_x: f64,
    size_y: f64,
    rotation_deg: f64,
}

/// A copper item an opening may sit on: its center, shape and size.
struct Under {
    at: Point,
    shape: PadShape,
    size_x: f64,
    size_y: f64,
    rotation_deg: f64,
}

fn cell(value: f64) -> i64 {
    // A float to integer cast saturates; the cell only has to be the same for the same value.
    (value / TOLERANCE).floor() as i64
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= TOLERANCE
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// Points bucketed by cell, with the index of what lies in each.
#[derive(Default)]
struct Grid {
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn add(&mut self, p: Point, id: usize, most: usize) -> Result<(), ReadError> {
        let list = self.cells.entry((cell(p.x), cell(p.y))).or_default();
        if list.len() >= most {
            return Err(bad("too many mask openings or pads at one position"));
        }
        list.push(id);
        Ok(())
    }

    /// The ids within a cell of `p`, at most [`MAX_CANDIDATES`] per cell.
    fn near(&self, p: Point) -> Vec<usize> {
        let (cx, cy) = (cell(p.x), cell(p.y));
        let mut out = Vec::new();
        for dx in [-1i64, 0, 1] {
            for dy in [-1i64, 0, 1] {
                if let Some(ids) = self
                    .cells
                    .get(&(cx.saturating_add(dx), cy.saturating_add(dy)))
                {
                    out.extend(ids.iter().copied().take(MAX_CANDIDATES));
                }
            }
        }
        out
    }
}

/// The outline of a pad shape of the given size at `at`, turned counter-clockwise by `turn`
/// degrees: the same contour our IPC-2581 reader draws for a mask pad.
pub(super) fn pad_outline(shape: PadShape, x: f64, y: f64, at: Point, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::Rectangle => 0.0,
        PadShape::RoundedRectangle { radius_ratio } => x.min(y) * radius_ratio,
    };
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    };
    let (hx, hy) = (x / 2.0, y / 2.0);
    let mut segments = Vec::new();
    for (cx, cy, start) in [
        (hx - r, hy - r, 0.0),
        (-hx + r, hy - r, 90.0),
        (-hx + r, -hy + r, 180.0),
        (hx - r, -hy + r, 270.0),
    ] {
        let (s, c) = f64::to_radians(start).sin_cos();
        let from = place(cx + r * c, cy + r * s);
        let to = place(cx - r * s, cy + r * c);
        if r > 0.0 {
            segments.push(Segment::Arc {
                center: place(cx, cy),
                radius: r,
                start_deg: start + turn,
                end_deg: start + turn + 90.0,
                clockwise: false,
            });
        }
        // The next corner starts at the end of this straight side.
        let next = match start as u16 {
            0 => place(-hx + r, hy),
            90 => place(-hx, -hy + r),
            180 => place(hx - r, -hy),
            _ => place(hx, hy - r),
        };
        let end = if r > 0.0 { to } else { from };
        if (end.x - next.x).hypot(end.y - next.y) > 1e-12 {
            segments.push(Segment::Line {
                from: end,
                to: next,
            });
        }
    }
    Contour { segments }
}

/// The side of a mask layer: before the first copper layer in the matrix is the top, after the
/// last the bottom, between them none. `None` unless the job has two copper layers.
pub(super) fn side_of(row: u32, signals: &[&MatrixLayer]) -> Option<Side> {
    let (first, last) = (signals.first()?, signals.last()?);
    if signals.len() < 2 {
        None
    } else if row < first.row {
        Some(Side::Top)
    } else if row > last.row {
        Some(Side::Bottom)
    } else {
        None
    }
}

fn index(side: Side) -> usize {
    match side {
        Side::Top => 0,
        Side::Bottom => 1,
    }
}

/// How much larger (per side) an opening is than the copper under it, when it is the same shape
/// at the same center and grown by the same amount in both directions.
fn expansion(opening: &Opening, under: &Under) -> Option<f64> {
    if !near(opening.at, under.at) || opening.shape != under.shape {
        return None;
    }
    let (mut ox, mut oy) = (opening.size_x, opening.size_y);
    if opening.shape != PadShape::Round {
        let turn = (opening.rotation_deg - under.rotation_deg).rem_euclid(180.0);
        if (turn - 90.0).abs() < 1e-6 {
            std::mem::swap(&mut ox, &mut oy);
        } else if turn > 1e-6 && (180.0 - turn) > 1e-6 {
            return None;
        }
    }
    let (dx, dy) = (ox - under.size_x, oy - under.size_y);
    ((dx - dy).abs() <= TOLERANCE).then_some(dx / 2.0)
}

/// Reads the solder mask layers into `board`: the openings, and each via's tenting.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let signals = job.signals();
    let mut present = [false; 2];
    let mut openings: Vec<Opening> = Vec::new();
    let mut drawn: Vec<MaskOpening> = Vec::new();
    let mut lost: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut unplaced = 0usize;
    for layer in job.matrix.layers.iter().filter(|l| l.kind == "SOLDER_MASK") {
        let side = side_of(layer.row, &signals);
        let bytes = match layer_path(step, &layer.name, "features") {
            Some(path) => tree.file(&path, MAX_FEATURE_BYTES)?,
            None => None,
        };
        let (Some(side), Some(bytes)) = (side, bytes) else {
            unplaced = unplaced.saturating_add(1);
            continue;
        };
        let read = parse_as(&bytes, job.info.units, true, true).map_err(|e| match e {
            ReadError::Invalid(s) => bad(format!("{}: {s}", layer.name)),
            other => other,
        })?;
        // The records hold copies of all they need from the file.
        drop(bytes);
        if let Some(seen) = present.get_mut(index(side)) {
            *seen = true;
        }
        for (_, shape) in read.found {
            match shape {
                Shape::Pad {
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                } => {
                    if openings.len() >= 1_000_000 {
                        return Err(bad("the solder mask has too many openings"));
                    }
                    openings.push(Opening {
                        side,
                        at,
                        shape,
                        size_x,
                        size_y,
                        rotation_deg,
                    });
                }
                other => {
                    let Some((outline, holes)) = drawing(&other) else {
                        let n = lost.entry(NOT_DRAWN).or_default();
                        *n = n.saturating_add(1);
                        continue;
                    };
                    if drawn.len() >= MAX_DRAWN {
                        return Err(bad("the solder mask has too many drawings"));
                    }
                    drawn.push(MaskOpening {
                        side,
                        contour: outline,
                        holes,
                    });
                }
            }
        }
        for (why, n) in read.lost {
            let e = lost.entry(why).or_default();
            *e = e.saturating_add(n);
        }
    }

    // The openings, as explicit contours; one grid per side finds the one at a via.
    let mut grids = [Grid::default(), Grid::default()];
    for (id, o) in openings.iter().enumerate() {
        if let Some(grid) = grids.get_mut(index(o.side)) {
            grid.add(o.at, id, MAX_PER_CELL)?;
        }
        board.mask_openings.push(MaskOpening {
            side: o.side,
            contour: pad_outline(o.shape, o.size_x, o.size_y, o.at, o.rotation_deg),
            holes: Vec::new(),
        });
    }

    let reaches: Vec<MaskReach> = drawn
        .iter()
        .filter_map(|m| MaskReach::of(m.side, &m.contour.segments, 0.0))
        .collect();
    board.mask_openings.append(&mut drawn);

    // A via is tented on a side where the mask has no opening at its center.
    let (mut unknown, mut opened) = (0usize, 0usize);
    for item in &mut board.copper {
        if let CopperItem::Via { at, tented, .. } = item {
            for (k, state) in tented.iter_mut().enumerate() {
                let (Some(true), Some(grid)) = (present.get(k).copied(), grids.get(k)) else {
                    // Without a mask, what the job says of the via itself is all there is.
                    unknown = unknown.saturating_add(usize::from(state.is_none()));
                    continue;
                };
                let open = grid
                    .near(*at)
                    .into_iter()
                    .filter_map(|i| openings.get(i))
                    .any(|o| near(o.at, *at));
                opened = opened.saturating_add(usize::from(open && *state == Some(true)));
                *state = Some(!open);
            }
        }
    }
    if unknown > 0 {
        notes.push(note(
            Severity::Dropped,
            format!("{NOTE} {unknown} via tenting sides unavailable without a solder-mask layer"),
        ));
    }

    if opened > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "{NOTE} {opened} via tenting mark(s) omitted: the solder mask has an opening at \
                 the via"
            ),
        ));
    }

    let unsaid = unsay_tenting(&mut board.copper, &reaches, MAX_MASK_REACH_TESTS);
    if unsaid > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "{NOTE} {unsaid} via tenting side(s) omitted: a drawn area or line on the solder \
                 mask may lie over the via"
            ),
        ));
    }

    // Measure each opening against the copper pad or via it sits on.
    let mut unders: Vec<Under> = Vec::new();
    let mut under_grid = Grid::default();
    for item in &board.copper {
        let under = match item {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                ..
            } => Under {
                at: *at,
                shape: *shape,
                size_x: *size_x,
                size_y: *size_y,
                rotation_deg: *rotation_deg,
            },
            CopperItem::Via { at, diameter, .. } => Under {
                at: *at,
                shape: PadShape::Round,
                size_x: *diameter,
                size_y: *diameter,
                rotation_deg: 0.0,
            },
            _ => continue,
        };
        // Through pads put one copper pad on each layer at one position; bound only the
        // candidates compared, not how many there are.
        if unders.len() >= 2_000_000 {
            break;
        }
        under_grid.add(under.at, unders.len(), usize::MAX)?;
        unders.push(under);
    }
    let (mut matched, mut free) = (0usize, 0usize);
    let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
    for o in &openings {
        let found = under_grid
            .near(o.at)
            .into_iter()
            .filter_map(|i| unders.get(i))
            .find_map(|u| expansion(o, u));
        match found {
            Some(e) => {
                matched = matched.saturating_add(1);
                least = least.min(e);
                most = most.max(e);
            }
            None => free = free.saturating_add(1),
        }
    }
    if !openings.is_empty() {
        let [top, bottom] =
            [Side::Top, Side::Bottom].map(|s| openings.iter().filter(|o| o.side == s).count());
        let mut text = format!(
            "{NOTE} {} solder mask opening(s) are read as drawn ({top} top, {bottom} bottom)",
            openings.len()
        );
        if matched > 0 {
            // One measured expansion for every opening on copper is the board's rule: without
            // it a pad's opening would be grown by the default on top of the one drawn.
            if (most - least).abs() <= TOLERANCE && least >= -TOLERANCE {
                board.solder_mask_expansion = Some(least.max(0.0));
            }
            let size = if (most - least).abs() <= TOLERANCE {
                format!("{most:.3} mm")
            } else {
                format!("{least:.3} to {most:.3} mm")
            };
            text.push_str(&format!(
                "; {matched} sit on a pad or via of the same shape and center, larger than its \
                 copper by {size} on every side"
            ));
        }
        if free > 0 {
            text.push_str(&format!(
                "; {free} have no pad or via of the same shape and center, so their expansion \
                 is not measured"
            ));
        }
        notes.push(note(Severity::Info, text));
    }
    if unplaced > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "{NOTE} {unplaced} solder mask layer(s) have no file or lie between copper \
                 layers (or the job has one copper layer) and are omitted"
            ),
        ));
    }
    for (why, n) in lost {
        notes.push(note(
            Severity::Dropped,
            format!("{NOTE} {n} solder mask record(s) are omitted: {why}"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &[u8] = b"JOB_NAME=job\nUNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\n";
    const MATRIX: &str = "STEP {\nCOL=1\nNAME=PCB\n}\n\
LAYER {\nROW=1\nCONTEXT=BOARD\nTYPE=SOLDER_MASK\nNAME=F.MASK\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=2\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=F.CU\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=3\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=B.CU\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=4\nCONTEXT=BOARD\nTYPE=SOLDER_MASK\nNAME=B.MASK\nPOLARITY=POSITIVE\n}\n";
    const HEAD: &str = "UNITS=MM\n#\nF 9\n$0 r1000.0\n$1 rect1200.0x1200.0\n$2 r800.0\n\
@0 .pad_usage\n@1 .smd\n";

    struct Mem(BTreeMap<String, Vec<u8>>);

    impl Tree for Mem {
        fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
            match self.0.get(path) {
                Some(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
                other => Ok(other.cloned()),
            }
        }
        fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
            Ok(self
                .0
                .get(path)
                .map(|b| b.get(..most.min(b.len())).unwrap_or_default().to_vec()))
        }
    }

    fn via(x: f64) -> CopperItem {
        CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x, y: 5.0 },
            diameter: 0.8,
            drill: 0.4,
            tented: [None; 2],
            mask_expansion: [None; 2],
            layers: None,
        }
    }

    fn pad(x: f64) -> CopperItem {
        CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer: 0,
            at: Point { x, y: 5.0 },
            shape: PadShape::Rectangle,
            size_x: 1.0,
            size_y: 1.0,
            bottom: None,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    /// Reads the mask layers `front` and `back` (their records after a common header) of a
    /// board with vias at x = 5 and x = 10 and a pad at x = 20.
    fn run(
        matrix: &str,
        front: Option<&str>,
        back: Option<&str>,
    ) -> (Board, Vec<Note>, Result<(), ReadError>) {
        let job = read_job(INFO, matrix.as_bytes()).expect("matrix");
        let mut files = BTreeMap::new();
        for (name, text) in [("f.mask", front), ("b.mask", back)] {
            if let Some(t) = text {
                files.insert(
                    format!("steps/pcb/layers/{name}/features"),
                    format!("{HEAD}{t}").into_bytes(),
                );
            }
        }
        let mut board = Board {
            copper: vec![via(5.0), via(10.0), pad(20.0)],
            ..Board::default()
        };
        let mut notes = Vec::new();
        let result = read(&job, &Mem(files), "pcb", &mut board, &mut notes);
        (board, notes, result)
    }

    fn tented(board: &Board) -> Vec<[Option<bool>; 2]> {
        board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Via { tented, .. } => Some(*tented),
                _ => None,
            })
            .collect()
    }

    const FRONT: &str = "P 5 5 0 P 0 8 0.0 ;0=1\nP 20 5 1 P 0 8 0.0 ;0=0,1\n";
    const BACK: &str = "P 10 5 2 P 0 8 0.0 ;0=1\n";

    #[test]
    fn openings_tent_the_vias_they_miss_and_measure_their_expansion() {
        let (board, notes, result) = run(MATRIX, Some(FRONT), Some(BACK));
        assert!(result.is_ok());
        assert_eq!(board.mask_openings.len(), 3);
        // The openings are 0.0 and 0.1 larger than their copper: no one rule.
        assert_eq!(board.solder_mask_expansion, None);
        // The via at 5 is open on top only, the one at 10 on the bottom only.
        assert_eq!(
            tented(&board),
            vec![[Some(false), Some(true)], [Some(true), Some(false)]]
        );
        // 1.0 against 0.8 and 1.2 against 1.0 are 0.1 on every side; the 0.8 opening is exact.
        let text: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        assert!(
            text.iter().any(|t| t.contains("3 solder mask opening(s)")
                && t.contains("(2 top, 1 bottom)")
                && t.contains("0.000 to 0.100 mm")),
            "{text:?}"
        );
        let top: Vec<_> = board
            .mask_openings
            .iter()
            .filter(|m| m.side == Side::Top)
            .collect();
        assert_eq!(top.len(), 2);
    }

    #[test]
    fn a_surface_over_a_via_takes_back_that_it_is_tented() {
        // A 2 x 2 surface on the top mask around the via at (5, 5); the other via is at (10, 5).
        let surface = "S P 0\nOB 4 4 I\nOS 6 4\nOS 6 6\nOS 4 6\nOS 4 4\nOE\nSE\n";
        let (board, notes, result) = run(MATRIX, Some(surface), Some(""));
        assert!(result.is_ok());
        assert_eq!(board.mask_openings.len(), 1);
        assert_eq!(
            tented(&board),
            vec![[None, Some(true)], [Some(true), Some(true)]]
        );
        assert!(
            notes
                .iter()
                .any(|n| n.message.contains("1 via tenting side(s) omitted")),
            "{notes:?}"
        );
    }

    #[test]
    fn a_side_without_a_mask_layer_leaves_its_tenting_unknown() {
        let matrix = MATRIX.replace("NAME=B.MASK", "NAME=B.SILK").replace(
            "TYPE=SOLDER_MASK\nNAME=B.SILK",
            "TYPE=SILK_SCREEN\nNAME=B.SILK",
        );
        let (board, notes, result) = run(&matrix, Some(FRONT), None);
        assert!(result.is_ok());
        assert_eq!(
            tented(&board),
            vec![[Some(false), None], [Some(true), None]]
        );
        assert!(notes
            .iter()
            .any(|n| n.message.contains("2 via tenting sides unavailable")));
    }

    #[test]
    fn what_is_not_understood_is_counted_never_guessed() {
        // A negative line, pad, and surface; a symbol of an unknown name; and the
        // orientation 3.
        let (board, notes, result) = run(
            MATRIX,
            Some("$3 thermal3100x2900\nL 0 0 1 1 0 N 0\nP 5 5 0 N 0 8 0.0\nP 6 5 3 P 0 8 0.0\nP 7 5 0 P 0 3 0.0\n"),
            Some("S N 0\nOB 0 0 I\nOS 0 0\nOS 1 0\nOS 1 1\nOS 0 0\nOE\nSE\n"),
        );
        assert!(result.is_ok());
        assert!(board.mask_openings.is_empty());
        let text: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        for wanted in [
            "3 solder mask record(s) are omitted: negative polarity",
            "1 solder mask record(s) are omitted: a symbol that is not understood",
            "1 solder mask record(s) are omitted: a pad orientation other than 8 and 9",
        ] {
            assert!(
                text.iter().any(|t| t.contains(wanted)),
                "{wanted}: {text:?}"
            );
        }
        // Nothing is open, so a side with a mask layer tents the vias.
        assert_eq!(
            tented(&board),
            vec![[Some(true), Some(true)], [Some(true), Some(true)]]
        );
    }

    #[test]
    fn a_mask_between_copper_layers_is_not_read() {
        let matrix = MATRIX
            .replace(
                "ROW=1\nCONTEXT=BOARD\nTYPE=SOLDER_MASK",
                "ROW=2\nCONTEXT=BOARD\nTYPE=SOLDER_MASK",
            )
            .replace(
                "ROW=2\nCONTEXT=BOARD\nTYPE=SIGNAL",
                "ROW=1\nCONTEXT=BOARD\nTYPE=SIGNAL",
            );
        let (board, notes, result) = run(&matrix, Some(FRONT), None);
        assert!(result.is_ok());
        assert!(board.mask_openings.is_empty());
        assert!(notes
            .iter()
            .any(|n| n.message.contains("2 solder mask layer(s) have no file")));
    }

    #[test]
    fn hostile_mask_files_are_refused_not_crashed_on() {
        let job = read_job(INFO, MATRIX.as_bytes()).expect("matrix");
        let one = |bytes: Vec<u8>| {
            let mut files = BTreeMap::new();
            files.insert("steps/pcb/layers/f.mask/features".to_string(), bytes);
            let mut board = Board::default();
            read(&job, &Mem(files), "pcb", &mut board, &mut Vec::new())
        };
        assert!(one(b"UNITS=MM\n$0 r1000.0\nP 1 1 0 P 0 8 0.0\n\xff\n".to_vec()).is_err());
        assert!(one(b"UNITS=MICRON\n".to_vec()).is_err());
        assert!(one(format!(
            "UNITS=MM\n$0 r1000.0\nP {} 1 0 P 0 8 0.0\n",
            "9".repeat(5000)
        )
        .into_bytes())
        .is_err());
        assert!(one(b"UNITS=MM\n$0 r1000.0\nS P 0\nOB 0 0 I\n".to_vec()).is_err());
        // Bad numbers are counted, not read.
        assert!(one(b"UNITS=MM\n$0 r1000.0\nP inf nan 0 P 0 8 0.0\n".to_vec()).is_ok());
        // Too many openings at one position.
        let many: String = (0..65).map(|_| "P 1 1 0 P 0 8 0.0\n").collect();
        assert!(one(format!("UNITS=MM\n$0 r1000.0\n{many}").into_bytes()).is_err());
        let few: String = (0..64).map(|_| "P 1 1 0 P 0 8 0.0\n").collect();
        assert!(one(format!("UNITS=MM\n$0 r1000.0\n{few}").into_bytes()).is_ok());
        assert!(matches!(
            one(vec![b'a'; MAX_FEATURE_BYTES + 1]),
            Err(ReadError::TooLarge { .. })
        ));
    }
}
