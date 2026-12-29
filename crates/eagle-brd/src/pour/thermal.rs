//! Thermal reliefs: the ring around a pad that a pour leaves free, and the four spokes across
//! it. "Thermal reliefs" in docs/eagle/format-notes.md gives the rule, its evidence, and what
//! stays unproven; an unproven case stays solid and is counted in a note.
use super::*;
use board_model::{PadConnection, PadZone};

/// We draw a spoke this much wider on each side. The pen fit takes half the pen from each side
/// of the copper and then gives it back, so nothing is left of a spoke as wide as the pen.
const SPARE: f64 = 2.0 * TOLERANCE;
/// How far a spoke's cut reaches past the ring, so that no sliver of the ring stays across it.
const PAST: f64 = 0.01;
/// The widest gap we take from the design rules, in millimeters.
const WIDEST_GAP: f64 = 100.0;
/// How many pads a note names.
const NAMED: usize = 5;

/// What the fill needs of a pad beyond its copper.
pub(crate) struct Pad {
    /// Turned by other than a whole number of quarter turns.
    pub(crate) turned: bool,
    /// The pad saves `thermals="no"`.
    pub(crate) off: bool,
    /// A long or offset pad with a hole.
    pub(crate) unmeasured: bool,
    /// An octagon, whose spoke direction the new file must state.
    pub(crate) octagon: bool,
}
pub(crate) type Pads = BTreeMap<usize, Pad>;

/// Why a pad or a via under a polygon with thermals stays solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Why {
    /// The pad's own `thermals="no"`: the rule, so no note.
    Off,
    NoGap,
    NoWidth,
    Turned,
    Shape,
    Via,
}
impl Why {
    fn words(self) -> &'static str {
        match self {
            Why::Off => "the pad saves thermals=\"no\"",
            Why::NoGap => "the design rules give no readable slThermalIsolate above zero",
            Why::NoWidth => "the polygon has no pen width, which the spoke width comes from",
            Why::Turned => {
                "the pad is turned by other than a quarter turn, and we have not measured that"
            }
            Why::Shape => "we have not measured spokes on long or offset pads with a hole",
            Why::Via => {
                "the design rules do not save slThermalsForVias as 0, and we have not measured \
                 that case"
            }
        }
    }
}

/// How one polygon joins one pad or via of its net.
pub(super) struct Joint {
    /// Its place in the board's copper.
    index: usize,
    /// The spoke width, or why it stays solid.
    relief: Result<f64, Why>,
    /// The pad's copper on the polygon's layer.
    copper: Area,
    /// The center, and half the width and height of that copper.
    at: Point,
    half: (f64, f64),
}

/// The polygon whose joints we ask about: its layer and pen width, and its shape with the pen
/// before anything is taken from it.
pub(super) struct Under<'a> {
    pub(super) layer: usize,
    pub(super) width: f64,
    pub(super) pen: &'a Area,
    pub(super) board: &'a Board,
}

impl Joint {
    pub(super) fn index(&self) -> usize {
        self.index
    }
}

/// The design rules on thermals.
#[derive(Clone, Copy)]
pub(super) struct Rule {
    pub(super) gap: Option<f64>,
    vias_solid: bool,
}
impl Rule {
    pub(super) fn new(rules: &Attrs) -> Self {
        Rule {
            gap: rules
                .get("slThermalIsolate")
                .and_then(|v| copper::rule_length(v).ok())
                .filter(|gap| *gap > 0.0 && *gap <= WIDEST_GAP),
            vias_solid: rules.get("slThermalsForVias").is_some_and(|v| v == "0"),
        }
    }

    /// Twice the polygon's width, at most half of `least`, the drill or the smaller side of the
    /// pad, and never under the polygon's width.
    fn spoke(width: f64, least: f64) -> f64 {
        (2.0 * width).min(least / 2.0).max(width)
    }

    fn relief(&self, item: &CopperItem, pad: Option<&Pad>, width: f64) -> Result<f64, Why> {
        if pad.is_some_and(|p| p.off) {
            return Err(Why::Off);
        }
        if self.gap.is_none() {
            return Err(Why::NoGap);
        }
        if width <= 0.0 {
            return Err(Why::NoWidth);
        }
        let Some(pad) = pad.filter(|p| !p.unmeasured) else {
            return Err(Why::Shape);
        };
        if pad.turned {
            return Err(Why::Turned);
        }
        match item {
            CopperItem::Pad {
                hole: Some(Hole::Round { diameter }),
                ..
            }
            | CopperItem::PolygonPad {
                hole: Some(Hole::Round { diameter }),
                ..
            } => Ok(Self::spoke(width, *diameter)),
            CopperItem::Pad {
                hole: None,
                size_x,
                size_y,
                ..
            } => Ok(Self::spoke(width, size_x.min(*size_y))),
            _ => Err(Why::Shape),
        }
    }

    /// How a polygon joins the pad or via at `index`, and what its fill loses around it.
    /// Nothing when the item is not one that the pour reaches.
    pub(super) fn join(
        &self,
        index: usize,
        under: &Under<'_>,
        pads: &Pads,
        work: &Work,
    ) -> Result<Option<(Joint, Option<Area>)>, ReadError> {
        let Under {
            layer,
            width,
            pen,
            board,
        } = *under;
        let Some(item) = board.copper.get(index) else {
            return Ok(None);
        };
        let (at, relief) = match item {
            CopperItem::Via { at, .. } if !self.vias_solid => (*at, Err(Why::Via)),
            CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                (*at, self.relief(item, pads.get(&index), width))
            }
            _ => return Ok(None),
        };
        let Some(copper) = geometry(item, layer, board, 0.0, false)? else {
            return Ok(None);
        };
        let Some(bounds) = copper.bounding_rect() else {
            return Ok(None);
        };
        let half = (bounds.width() / 2.0, bounds.height() / 2.0);
        let mut cut = None;
        let gap = self.gap.unwrap_or(0.0);
        let reach = if relief.is_ok() {
            geometry(item, layer, board, gap, true)?
        } else {
            None
        };
        if !any_meets(
            pen,
            std::slice::from_ref(reach.as_ref().unwrap_or(&copper)),
            work,
        ) {
            return Ok(None);
        }
        if let (Ok(spoke), Some(ring)) = (relief, reach) {
            let across = spoke / 2.0 + SPARE;
            let along = (half.0 + gap + PAST, half.1 + gap + PAST);
            let arm = |x: f64, y: f64| {
                Rect::new(
                    Coord {
                        x: at.x - x,
                        y: at.y - y,
                    },
                    Coord {
                        x: at.x + x,
                        y: at.y + y,
                    },
                )
                .to_polygon()
            };
            let spokes = batch(vec![
                MultiPolygon(vec![arm(along.0, across)]),
                MultiPolygon(vec![arm(across, along.1)]),
            ])?;
            cut = Some(checked(ring.difference(&spokes))?);
        }
        let joint = Joint {
            index,
            relief,
            copper,
            at,
            half,
        };
        Ok(Some((joint, cut)))
    }
}

/// A small square, to ask whether a piece of fill has copper at a point.
fn dot(at: Point, x: f64, y: f64) -> Polygon<f64> {
    let (x, y, half) = (at.x + x, at.y + y, TOLERANCE / 4.0);
    Rect::new(
        Coord {
            x: x - half,
            y: y - half,
        },
        Coord {
            x: x + half,
            y: y + half,
        },
    )
    .to_polygon()
}
fn touches(piece: &Piece<'_>, shape: &Polygon<f64>, work: &Work) -> Result<bool, ReadError> {
    match shape.bounding_rect() {
        Some(bounds) => piece.touches(&MultiPolygon(vec![shape.clone()]), bounds, work),
        None => Ok(false),
    }
}

/// Whether one spoke of `joint` leads from the pad into copper of this piece of fill.
fn spoke_reaches(
    piece: &Piece<'_>,
    joint: &Joint,
    gap: f64,
    work: &Work,
) -> Result<bool, ReadError> {
    for (dx, dy, half) in [
        (1.0, 0.0, joint.half.0),
        (-1.0, 0.0, joint.half.0),
        (0.0, 1.0, joint.half.1),
        (0.0, -1.0, joint.half.1),
    ] {
        let at = |r: f64| dot(joint.at, dx * r, dy * r);
        if touches(piece, &at(half + gap / 2.0), work)?
            && touches(piece, &at(half + gap + PAST), work)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn named(board: &Board, index: usize) -> String {
    let (owner, number) = match board.copper.get(index) {
        Some(CopperItem::Pad { owner, number, .. })
        | Some(CopperItem::PolygonPad { owner, number, .. }) => (owner, number),
        _ => return "a pad".into(),
    };
    format!(
        "{}.{}",
        short(owner.as_deref().unwrap_or("?")),
        short(number.as_deref().unwrap_or("?"))
    )
}

/// The notes on the final fills: the pads and vias that stay solid, and the pads that no spoke
/// connects. A check that runs out of work counts a solid contact and no lost one.
pub(super) fn report(drawn: &[Drawn], rule: Rule, board: &Board, notes: &mut Vec<Note>) {
    let work = Work::new();
    let mut solid: BTreeMap<Why, BTreeSet<usize>> = BTreeMap::new();
    let (mut lost, mut held) = (BTreeSet::new(), BTreeSet::new());
    for d in drawn {
        if d.joints.is_empty() {
            continue;
        }
        let pieces: Vec<Piece<'_>> = d.fill.0.iter().filter_map(Piece::new).collect();
        let under: Vec<Piece<'_>> = d.pen.0.iter().filter_map(Piece::new).collect();
        for joint in &d.joints {
            match joint.relief {
                Err(Why::Off) => (),
                Err(why) => {
                    let met = pieces.iter().any(|piece| {
                        joint
                            .copper
                            .0
                            .iter()
                            .any(|c| touches(piece, c, &work).unwrap_or(true))
                    });
                    if met {
                        solid.entry(why).or_default().insert(joint.index);
                    }
                }
                Ok(_) => {
                    let gap = rule.gap.unwrap_or(0.0);
                    if pieces
                        .iter()
                        .any(|p| spoke_reaches(p, joint, gap, &work).unwrap_or(true))
                    {
                        held.insert(joint.index);
                    } else if under
                        .iter()
                        .any(|p| touches(p, &dot(joint.at, 0.0, 0.0), &work).unwrap_or(false))
                    {
                        lost.insert(joint.index);
                    }
                }
            }
        }
    }
    for (why, items) in solid {
        let what = if why == Why::Via { "via(s)" } else { "pad(s)" };
        note(
            notes,
            Severity::Warning,
            format!(
                "Polygon fills: thermal reliefs were not drawn for {} {what}, which are joined solidly: {}",
                items.len(),
                why.words()
            ),
        );
    }
    let lost: Vec<usize> = lost.difference(&held).copied().collect();
    if !lost.is_empty() {
        let first: Vec<String> = lost.iter().take(NAMED).map(|&i| named(board, i)).collect();
        note(
            notes,
            Severity::Warning,
            format!(
                "Polygon fills: thermal reliefs leave {} pad(s) with no spoke to their pour (first: {}): other copper, a cutout, or the board's edge blocks all four, so check how these pads connect",
                lost.len(),
                first.join(", ")
            ),
        );
    }
}

/// What the zones say for each pad whose joint differs from its zone's own setting. `zoned`
/// gives, for each zone that joins pads with reliefs, its spoke width and its pads.
pub(super) fn pad_settings(zoned: &[(f64, Vec<Joint>)], pads: &Pads, out: &mut ReadOutcome) {
    #[derive(Default)]
    struct Said {
        solid: bool,
        narrowest: Option<f64>,
        widest: f64,
        differs: bool,
    }
    let mut said: BTreeMap<usize, Said> = BTreeMap::new();
    for (of_zone, joints) in zoned {
        for joint in joints {
            if !matches!(
                out.board.copper.get(joint.index),
                Some(CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })
            ) {
                continue;
            }
            let entry = said.entry(joint.index).or_default();
            match joint.relief {
                Err(_) => entry.solid = true,
                Ok(width) => {
                    entry.narrowest = Some(entry.narrowest.map_or(width, |w| w.min(width)));
                    entry.widest = entry.widest.max(width);
                }
            }
        }
    }
    // A pad under two zones takes the narrower spoke, which either zone's own setting may not be.
    for (of_zone, joints) in zoned {
        for joint in joints {
            if let Some(entry) = said.get_mut(&joint.index) {
                if entry
                    .narrowest
                    .is_some_and(|w| (w - of_zone).abs() > SHARED)
                {
                    entry.differs = true;
                }
            }
        }
    }
    let mut narrowed = 0usize;
    for (index, entry) in said {
        let mut pad = PadZone::default();
        if entry.solid {
            pad.connection = Some(PadConnection::Solid);
        } else if entry.differs {
            pad.spoke_width = entry.narrowest;
        }
        if entry.narrowest.is_some_and(|w| entry.widest - w > SHARED) {
            narrowed = narrowed.saturating_add(1);
        }
        // Spokes along X and Y, which a round or octagon pad does not take on its own.
        if pad != PadZone::default() || pads.get(&index).is_some_and(|p| p.octagon) {
            pad.spoke_angle = Some(90.0);
            out.board.zone_settings.pads.insert(index, pad);
        }
    }
    if narrowed > 0 {
        note(
            &mut out.board.pour_notes,
            Severity::Info,
            format!("{narrowed} pad(s) under polygons that need different spoke widths take the narrower one in the zones; the saved fill has each polygon's own"),
        );
    }
}
