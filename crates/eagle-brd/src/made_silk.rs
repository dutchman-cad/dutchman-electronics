//! Our printing policy by layer name, not evidence of an Eagle export selection.
use super::*;
use std::ops::Range;
#[path = "made_silk_ink.rs"]
mod ink;

/// Which artwork to print. Design conversion keeps Drawing; `read` chooses Auto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SilkFrom {
    Auto,
    #[default]
    Drawing,
    Made,
    Both,
}

/// What one side prints: its normal layers, those and the extra ones, or the extra ones alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Print {
    #[default]
    Normal,
    Both,
    Extra,
}

/// Our coverage threshold, not a rule of Eagle: at least one part in two.
const COVERAGE_DENOMINATOR: usize = 2;
const COVERAGE_MARGIN_MM: f64 = 0.5;
const MAX_COVERAGE_COMPARISONS: usize = 1_000_000;

#[derive(Clone, Copy)]
struct Bounds {
    min: Point,
    max: Point,
}
impl Bounds {
    fn point(p: Point) -> Self {
        Self { min: p, max: p }
    }
    fn include(&mut self, other: Self) {
        self.min.x = self.min.x.min(other.min.x);
        self.min.y = self.min.y.min(other.min.y);
        self.max.x = self.max.x.max(other.max.x);
        self.max.y = self.max.y.max(other.max.y);
    }
    fn expand(self, by: f64) -> Self {
        Self {
            min: Point {
                x: self.min.x - by,
                y: self.min.y - by,
            },
            max: Point {
                x: self.max.x + by,
                y: self.max.y + by,
            },
        }
    }
    fn overlaps(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }
}
fn add(bounds: &mut Option<Bounds>, b: Bounds) {
    if let Some(bounds) = bounds {
        bounds.include(b);
    } else {
        *bounds = Some(b);
    }
}
fn segment_bounds(segment: &Segment) -> Bounds {
    match *segment {
        Segment::Line { from, to } => {
            let mut b = Bounds::point(from);
            b.include(Bounds::point(to));
            b
        }
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => {
            let at = |angle: f64| Point {
                x: center.x + radius * angle.to_radians().cos(),
                y: center.y + radius * angle.to_radians().sin(),
            };
            let mut b = Bounds::point(at(start_deg));
            b.include(Bounds::point(at(end_deg)));
            let sweep = segment.sweep_deg().unwrap_or(360.0).abs();
            for angle in [0.0, 90.0, 180.0, 270.0] {
                let along = if clockwise {
                    start_deg - angle
                } else {
                    angle - start_deg
                };
                if along.rem_euclid(360.0) <= sweep {
                    b.include(Bounds::point(at(angle)));
                }
            }
            b
        }
    }
}
fn graphic_bounds(graphic: &Graphic) -> Option<Bounds> {
    let mut bounds = None;
    let (segments, width) = match graphic {
        Graphic::Line {
            from, to, width, ..
        } => {
            return Some(
                segment_bounds(&Segment::Line {
                    from: *from,
                    to: *to,
                })
                .expand(*width / 2.0),
            );
        }
        Graphic::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => {
            return Some(
                segment_bounds(&Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                })
                .expand(*width / 2.0),
            );
        }
        Graphic::Path { contour, width, .. } => (&contour.segments, *width),
        Graphic::Area { contour, .. } => (&contour.segments, 0.0),
    };
    for segment in segments {
        add(&mut bounds, segment_bounds(segment));
    }
    bounds.map(|b| b.expand(width / 2.0))
}
/// A conservative box for our approximate stroke text, in its placed frame.
fn text_bounds(text: &Text) -> Bounds {
    let columns = text
        .content
        .lines()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or(0);
    let lines = text.content.lines().count().max(1);
    let width = text.cell_width() * columns as f64;
    let height = text.height * TEXT_BOX_HEIGHT * lines as f64;
    let x = match text.anchor.horizontal {
        HorizontalAnchor::Left => 0.0,
        HorizontalAnchor::Center => -width / 2.0,
        HorizontalAnchor::Right => -width,
    };
    let y = match text.anchor.vertical {
        VerticalAnchor::Bottom => 0.0,
        VerticalAnchor::Center => -height / 2.0,
        VerticalAnchor::Top => -height,
        VerticalAnchor::Baseline => -text.height * TEXT_BASELINE_GAP,
    };
    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
    let mut bounds = None;
    for (x, y) in [
        (x, y),
        (x + width, y),
        (x, y + height),
        (x + width, y + height),
    ] {
        let x = if text.mirrored { -x } else { x };
        add(
            &mut bounds,
            Bounds::point(Point {
                x: text.at.x + x * cos - y * sin,
                y: text.at.y + x * sin + y * cos,
            }),
        );
    }
    bounds.unwrap_or_else(|| Bounds::point(text.at))
}

pub(super) fn graphic_layer(g: &Graphic) -> usize {
    match g {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. } => *layer,
    }
}
pub(super) fn normal_side(id: u8) -> Option<usize> {
    match id {
        21 | 25 | 27 => Some(0),
        22 | 26 | 28 => Some(1),
        _ => None,
    }
}
fn named_side(name: &str) -> Option<usize> {
    if name.eq_ignore_ascii_case("_tsilk") {
        Some(0)
    } else if name.eq_ignore_ascii_case("_bsilk") {
        Some(1)
    } else {
        None
    }
}
struct Ink {
    bounds: Bounds,
    graphics: Range<usize>,
    texts: Range<usize>,
}
#[derive(Default)]
struct Face {
    layers: BTreeSet<u8>,
    explicit: bool,
    total: usize,
    readable: usize,
    counts: BTreeMap<u8, usize>,
    parts: BTreeMap<usize, Bounds>,
    ink: Vec<Ink>,
    mirrored: usize,
    print: Print,
    /// The extra layers write at least half of the parts' names themselves.
    names: bool,
}
/// Observations are made once per placed source drawing, before part-text filtering.
pub(super) struct Selection {
    faces: [Face; 2],
    ids: Vec<u8>,
}
impl Selection {
    pub(super) fn new(ids: &[u8], mapped: &BTreeSet<usize>, out: &ReadOutcome) -> Self {
        let mut faces = [Face::default(), Face::default()];
        for (index, id) in ids.iter().enumerate() {
            if let Some(side) = out
                .board
                .layers
                .get(index)
                .and_then(|l| named_side(&l.name))
            {
                if let Some(face) = faces.get_mut(side) {
                    face.layers.insert(*id);
                }
            }
        }
        for index in mapped {
            if let Some(id) = ids.get(*index) {
                for (side, face) in faces.iter_mut().enumerate() {
                    if face.layers.contains(id) || normal_side(*id) == Some(side) {
                        face.explicit = true;
                    }
                }
            }
        }
        Self {
            faces,
            ids: ids.to_vec(),
        }
    }
    pub(super) fn candidate(&self, id: Option<u8>) -> bool {
        id.is_some_and(|id| self.faces.iter().any(|f| f.layers.contains(&id)))
    }
    pub(super) fn selected(&self, id: Option<u8>) -> bool {
        id.is_some_and(|id| {
            self.faces
                .iter()
                .any(|f| f.print != Print::Normal && f.layers.contains(&id))
        })
    }
    pub(super) fn observe(
        &mut self,
        source: (Option<u8>, &str),
        owner: Option<usize>,
        mirror: bool,
        ranges: (Range<usize>, Range<usize>),
        out: &ReadOutcome,
    ) {
        let (id, tag) = source;
        let Some(id) = id else {
            return;
        };
        if self.faces.iter().all(|f| f.layers.is_empty()) {
            return;
        }
        let mut bounds = None;
        for g in out.board.graphics.get(ranges.0.clone()).unwrap_or_default() {
            if let Some(b) = graphic_bounds(g) {
                add(&mut bounds, b);
            }
        }
        for t in out.board.texts.get(ranges.1.clone()).unwrap_or_default() {
            add(&mut bounds, text_bounds(t));
        }
        for (side, face) in self.faces.iter_mut().enumerate() {
            if face.layers.is_empty() {
                continue;
            }
            if face.layers.contains(&id) {
                face.total = face.total.saturating_add(1);
                if mirror {
                    face.mirrored = face.mirrored.saturating_add(1);
                }
                if let Some(bounds) = bounds {
                    face.readable = face.readable.saturating_add(1);
                    face.ink.push(Ink {
                        bounds,
                        graphics: ranges.0.clone(),
                        texts: ranges.1.clone(),
                    });
                }
            } else if normal_side(id) == Some(side) {
                if let Some(bounds) = bounds {
                    let count = face.counts.entry(id).or_default();
                    *count = count.saturating_add(1);
                    let part_side = if side == 0 { Side::Top } else { Side::Bottom };
                    if matches!(id, 21 | 22)
                        || (matches!(id, 25 | 26) && matches!(tag, "text" | "attribute"))
                    {
                        if let Some(owner) = owner.filter(|i| {
                            out.board
                                .components
                                .get(*i)
                                .is_some_and(|p| p.side == part_side)
                        }) {
                            face.parts
                                .entry(owner)
                                .and_modify(|b| b.include(bounds))
                                .or_insert(bounds);
                        }
                    }
                }
            }
        }
    }
    pub(super) fn finish(
        &mut self,
        options: &ReadOptions,
        bodies: &mut Vec<Graphic>,
        out: &mut ReadOutcome,
    ) -> [bool; 2] {
        if options.silk_from != SilkFrom::Made && self.faces.iter().all(|f| f.total == 0) {
            return [false; 2];
        }
        for (side, face) in self.faces.iter_mut().enumerate() {
            if face.total == 0 {
                if options.silk_from == SilkFrom::Made && !face.explicit {
                    note(&mut out.notes, Severity::Info, format!(
                        "We print no {} silkscreen: no readable drawings on a layer named {}. Use --silk-from auto|drawing|made|both to change our choice by layer name.",
                        if side == 0 { "top" } else { "bottom" }, if side == 0 { "_tsilk" } else { "_bsilk" }
                    ));
                }
                if options.silk_from == SilkFrom::Made && !face.explicit {
                    face.print = Print::Extra;
                }
                continue;
            }
            let (covered, capped) = coverage(face, &out.board, MAX_COVERAGE_COMPARISONS);
            let normal = face
                .counts
                .iter()
                .filter(|(id, _)| matches!(id, 21 | 22 | 25 | 26))
                .fold(0usize, |n, (_, count)| n.saturating_add(*count));
            let plausible = if face.parts.is_empty() {
                face.readable >= normal
            } else {
                covered.saturating_mul(COVERAGE_DENOMINATOR) >= face.parts.len()
            };
            face.print = match options.silk_from {
                _ if face.explicit => Print::Normal,
                SilkFrom::Made => Print::Extra,
                SilkFrom::Drawing => Print::Normal,
                _ if face.readable == 0 => Print::Normal,
                SilkFrom::Both => Print::Both,
                SilkFrom::Auto if capped => Print::Normal,
                SilkFrom::Auto if plausible => Print::Extra,
                SilkFrom::Auto => Print::Both,
            };
            let named = named(face, &out.board);
            face.names =
                named > 0 && named.saturating_mul(COVERAGE_DENOMINATOR) >= face.parts.len();
            let names = face
                .layers
                .iter()
                .map(|id| {
                    let name = self
                        .ids
                        .iter()
                        .position(|n| n == id)
                        .and_then(|i| out.board.layers.get(i))
                        .map(|l| l.name.as_str())
                        .unwrap_or("");
                    format!("{name} ({id})")
                })
                .collect::<Vec<_>>()
                .join(", ");
            let layers = if side == 0 {
                [21, 25, 27]
            } else {
                [22, 26, 28]
            };
            let counts = layers
                .iter()
                .map(|id| {
                    format!(
                        "{} on layer {id}",
                        face.counts.get(id).copied().unwrap_or(0)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let result = if face.explicit {
                "We use the explicit --layer mapping instead of our automatic choice".to_string()
            } else if face.print == Print::Extra {
                format!("We print {names} instead of the normal layers, leaving out {counts}")
            } else if face.print == Print::Both && face.names {
                format!(
                    "We print {names} together with the normal layers ({counts}), except for the \
                     name layer {}, since {names} writes {named} part names itself",
                    if side == 0 { 25 } else { 26 }
                )
            } else if face.print == Print::Both {
                format!("We print {names} together with the normal layers ({counts})")
            } else {
                format!(
                    "We keep the editable normal layers ({counts}); {names} stays out of the print"
                )
            };
            let cap = if capped {
                " The coverage comparison cap was reached; auto keeps the normal layers."
            } else {
                ""
            };
            let text = if face.print == Print::Extra && options.part_text_given {
                " --part-text was given and has no effect on this side."
            } else {
                ""
            };
            let assumption = if face.mirrored > 0 {
                " We assume drawings of mirrored packages stay on the side the custom layer's name states; no pairing rule is established."
            } else {
                ""
            };
            note(&mut out.notes, Severity::Info, format!(
                "{result}: {names} holds {} drawings, {} readable; {covered}/{} parts drawn again within 0.5 mm; {normal} normal place/name drawings. This is our choice by layer name, with a threshold of at least half the parts, not an Eagle rule or proof of the exported print. Use --silk-from auto|drawing|made|both to change it.{cap}{text}{assumption}",
                face.total, face.readable, face.parts.len()
            ));
            if face.print != Print::Normal {
                for id in &face.layers {
                    if let Some(layer) = self
                        .ids
                        .iter()
                        .position(|n| n == id)
                        .and_then(|i| out.board.layers.get_mut(i))
                    {
                        layer.kind = LayerKind::Silkscreen;
                        layer.side = Some(if side == 0 { Side::Top } else { Side::Bottom });
                    }
                }
            }
        }
        let keep = |layer: usize| {
            let Some(id) = self.ids.get(layer) else {
                // Standard layers need not be declared in a file. The drawing reader may
                // have created a fallback layer for them.
                return !out.board.layers.get(layer).is_some_and(|l| {
                    l.kind == LayerKind::Silkscreen
                        && self.faces.iter().enumerate().any(|(side, f)| {
                            f.print == Print::Extra
                                && l.side == Some(if side == 0 { Side::Top } else { Side::Bottom })
                        })
                });
            };
            for (side, face) in self.faces.iter().enumerate() {
                if face.explicit {
                    continue;
                }
                if face.layers.contains(id) {
                    return face.print != Print::Normal || options.silk_from == SilkFrom::Drawing;
                }
                if normal_side(*id) == Some(side) {
                    let twice = face.names && matches!(id, 25 | 26);
                    return match face.print {
                        Print::Normal => true,
                        Print::Both => !twice,
                        Print::Extra => false,
                    };
                }
            }
            true
        };
        let mut retained = Vec::new();
        for graphic in std::mem::take(&mut out.board.graphics) {
            if keep(graphic_layer(&graphic)) {
                retained.push(graphic);
            } else {
                bodies.push(graphic);
            }
        }
        out.board.graphics = retained;
        out.board.texts.retain(|text| keep(text.layer));
        self.faces.each_ref().map(|f| f.print == Print::Extra)
    }
}
/// How many of the side's parts have their name as a text on its extra layers.
fn named(face: &Face, board: &Board) -> usize {
    let texts: BTreeSet<&str> = face
        .ink
        .iter()
        .flat_map(|ink| board.texts.get(ink.texts.clone()).unwrap_or_default())
        .map(|text| text.content.trim())
        .collect();
    face.parts
        .keys()
        .filter_map(|owner| board.components.get(*owner))
        .filter(|part| texts.contains(part.designator.trim()))
        .count()
}
/// Counts the parts that the extra layers draw again. Texts do not count: a layer that only
/// labels connectors and pins leaves the parts' outlines to the normal layers.
/// Sorted X boxes bound the candidate search; the cap also bounds dense overlaps.
fn coverage(face: &mut Face, board: &Board, limit: usize) -> (usize, bool) {
    face.ink
        .sort_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x));
    let mut parts: Vec<_> = face
        .parts
        .values()
        .map(|b| b.expand(COVERAGE_MARGIN_MM))
        .collect();
    parts.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let mut expires: Vec<_> = face
        .ink
        .iter()
        .enumerate()
        .map(|(i, ink)| (ink.bounds.max.x, i))
        .collect();
    expires.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut active = BTreeSet::new();
    let mut added = 0usize;
    let mut expired = 0usize;
    let mut comparisons = 0usize;
    let mut covered = 0usize;
    for bounds in parts {
        while let Some(ink) = face
            .ink
            .get(added)
            .filter(|ink| ink.bounds.min.x <= bounds.max.x)
        {
            if ink.bounds.max.x >= bounds.min.x {
                active.insert(added);
            }
            added = added.saturating_add(1);
        }
        while let Some((_, index)) = expires.get(expired).filter(|(x, _)| *x < bounds.min.x) {
            active.remove(index);
            expired = expired.saturating_add(1);
        }
        for index in &active {
            let Some(ink) = face.ink.get(*index) else {
                continue;
            };
            comparisons = comparisons.saturating_add(1);
            if comparisons > limit {
                return (covered, true);
            }
            if !bounds.overlaps(ink.bounds) {
                continue;
            }
            let mut hit = false;
            for graphic in board.graphics.get(ink.graphics.clone()).unwrap_or_default() {
                match ink::overlaps(graphic, bounds, &mut comparisons, limit) {
                    None => return (covered, true),
                    Some(true) => {
                        hit = true;
                        break;
                    }
                    Some(false) => {}
                }
            }
            if hit {
                covered = covered.saturating_add(1);
                break;
            }
        }
    }
    (covered, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_comparisons_stop_at_the_cap() {
        let b = Bounds::point(Point { x: 0.0, y: 0.0 });
        let mut face = Face::default();
        face.parts.insert(0, b);
        face.ink = (0..10)
            .map(|_| Ink {
                bounds: Bounds::point(Point { x: 0.0, y: 2.0 }),
                graphics: 0..0,
                texts: 0..0,
            })
            .collect();
        assert_eq!(coverage(&mut face, &Board::default(), 3), (0, true));
    }
    #[test]
    fn reaching_the_cap_keeps_normal_layers_and_explains_why() {
        let mut face = Face {
            layers: BTreeSet::from([121]),
            total: 1000,
            readable: 1000,
            ..Default::default()
        };
        let b = Bounds::point(Point { x: 0.0, y: 0.0 });
        for owner in 0..1001 {
            face.parts.insert(owner, b);
        }
        face.ink = (0..1000)
            .map(|_| Ink {
                bounds: Bounds::point(Point { x: 0.0, y: 2.0 }),
                graphics: 0..0,
                texts: 0..0,
            })
            .collect();
        let mut selection = Selection {
            faces: [face, Face::default()],
            ids: vec![121],
        };
        let mut out = ReadOutcome::default();
        let result = selection.finish(
            &ReadOptions {
                silk_from: SilkFrom::Auto,
                ..Default::default()
            },
            &mut Vec::new(),
            &mut out,
        );
        assert_eq!(result, [false, false]);
        assert!(out.notes.iter().any(|n| n.severity == Severity::Info
            && n.message
                .contains("cap was reached; auto keeps the normal layers")));
    }
    #[test]
    fn the_sweep_expires_distant_boxes_before_the_next_part() {
        let mut face = Face::default();
        for i in 0..1000 {
            let x = f64::from(i) * 2.0;
            face.parts
                .insert(i as usize, Bounds::point(Point { x, y: 0.0 }));
            face.ink.push(Ink {
                bounds: Bounds::point(Point { x, y: 2.0 }),
                graphics: 0..0,
                texts: 0..0,
            });
        }
        assert_eq!(coverage(&mut face, &Board::default(), 5000), (0, false));
    }
}
