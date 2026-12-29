//! Copper that is drawn, not routed: lines, arcs, and filled shapes on a copper layer that are on
//! no net. A line or arc becomes a `pcb_trace` without a source trace, from the vendored
//! `pcb_trace.ts`. A filled shape becomes a `pcb_copper_pour`, which `areas::pours` writes.
use super::areas::Copper;
use super::beyond::{Lost, Tally};
use super::drawings::{Counted, Sink, UNKNOWN_FILL};
use super::{bare_graphic, loss, SAME_POINT};
use dutchman_board_core::Refusal;
use dutchman_board_model::*;
use serde_json::{json, Value};

const NO_NAME: &str = "Circuit JSON has no name for this copper layer, so it is left out";
const NEGATIVE: &str = "A drawing on a negative plane is a gap in its copper, which Circuit JSON \
    cannot hold, so it is left out";
const NO_INK: &str =
    "It has no line width, and Circuit JSON cannot draw it without one, so it is left out";
const NO_PART: &str = "A filled shape of copper in Circuit JSON belongs to no part; the copper \
    stays where it is";

/// Whether a drawing lies on a copper layer.
pub(super) fn on_copper(board: &Board, g: &Graphic) -> bool {
    let layer = board.layers.get(&g.layer);
    layer.is_some_and(|l| l.kind == LayerKind::Copper)
}

/// The region of a drawing on copper that is filled.
pub(super) fn filled<'g>(board: &Board, g: &'g Graphic) -> Option<&'g Region> {
    match &g.geometry {
        GraphicGeometry::Area { region } if g.filled == Some(true) && on_copper(board, g) => {
            Some(region)
        }
        _ => None,
    }
}

/// Writes the strokes of every drawing on copper as traces, and says what of a drawing on copper
/// is left out. The filled shapes themselves are written with the pours.
pub(super) fn traces(
    copper: &Copper,
    (bp, parts): (&str, &super::Parts),
    tally: &mut Tally,
    sink: &mut Sink,
    counted: &mut Counted,
) -> Result<(), Refusal> {
    for (id, g) in &copper.board.graphics {
        if !on_copper(copper.board, g) {
            continue;
        }
        sink.growth.check(sink.out, sink.notes)?;
        let path = object_path(bp, "graphics", id);
        let area = filled(copper.board, g);
        if copper.is_beyond(&g.layer) {
            let what = if area.is_some() {
                Lost::Area
            } else {
                Lost::Track
            };
            tally.add(what, path, None);
            continue;
        }
        let Some(layer) = copper.name(&g.layer) else {
            let layer = copper.board.layers.get(&g.layer);
            let negative = layer.and_then(|l| l.polarity) == Some(Polarity::Negative);
            let why = if negative { NEGATIVE } else { NO_NAME };
            counted.add(&g.layer, why, &path);
            continue;
        };
        let width = g.stroke.as_ref().map(|s| s.width).filter(|w| *w > 0.0);
        let owner = parts.of(g.owner.as_ref());
        match width {
            Some(width) => {
                let pen = Pen {
                    width,
                    layer,
                    owner,
                };
                strokes(g, &pen, &path, sink)?;
                let style = g.stroke.as_ref().and_then(|s| s.style);
                if style.is_some_and(|s| s != StrokeStyle::Solid) {
                    loss(sink.notes, &format!("{path}/stroke/style"));
                }
                // A filled path has no inside that the model gives.
                if area.is_none() && g.filled == Some(true) {
                    loss(sink.notes, &format!("{path}/filled"));
                }
                if matches!(g.geometry, GraphicGeometry::Area { .. }) && g.filled.is_none() {
                    counted.add(&g.layer, UNKNOWN_FILL, &format!("{path}/filled"));
                }
            }
            None if area.is_none() => {
                counted.add(&g.layer, NO_INK, &path);
                continue;
            }
            None => {}
        }
        counted.fields(
            (g.layer.as_str(), "a drawing"),
            &bare_graphic(g),
            &["layer", "geometry", "stroke", "filled", "owner"],
            &path,
        );
        if g.owner.is_some() && owner.is_none() {
            loss(sink.notes, &format!("{path}/owner"));
        } else if area.is_some() && owner.is_some() {
            counted.add(&g.layer, NO_PART, &format!("{path}/owner"));
        }
    }
    Ok(())
}

/// How the traces of one drawing are inked.
struct Pen<'a> {
    width: f64,
    layer: &'static str,
    owner: Option<&'a str>,
}

/// The traces of one drawing, as they are gathered.
#[derive(Default)]
struct Run {
    /// The route of the trace that is being gathered, as text.
    route: Vec<u8>,
    /// Where it ends.
    end: Option<Point>,
    /// The traces that are written.
    written: usize,
}

impl Run {
    /// Writes the gathered route as a trace. The first trace of a drawing has its path as its ID.
    fn close(&mut self, pen: &Pen, path: &str, sink: &mut Sink) -> Result<(), Refusal> {
        self.end = None;
        if self.route.is_empty() {
            return Ok(());
        }
        let id = match self.written {
            0 => path.to_string(),
            n => format!("{path}/{n}"),
        };
        self.written = self.written.saturating_add(1);
        sink.growth
            .keep(sink.out.len(), "route", std::mem::take(&mut self.route));
        let mut trace = json!({"type":"pcb_trace","pcb_trace_id":id,"route":[]});
        if let (Some(owner), Some(fields)) = (pen.owner, trace.as_object_mut()) {
            fields.insert("pcb_component_id".into(), Value::from(owner));
        }
        sink.out.push(trace);
        sink.growth.elements(sink.out)
    }
}

/// Writes a path, or each contour of an area, as traces. A piece that does not start where the one
/// before it ends starts a new trace, so no copper is drawn between them.
fn strokes(g: &Graphic, pen: &Pen, path: &str, sink: &mut Sink) -> Result<(), Refusal> {
    let mut run = Run::default();
    let mut contours: Vec<(String, &[CurveUse])> = Vec::new();
    match &g.geometry {
        GraphicGeometry::Path { path } => contours.push(("geometry/path".into(), path)),
        GraphicGeometry::Area { region } => {
            contours.push(("geometry/region/outer".into(), &region.outer));
            for (i, hole) in region.holes.iter().enumerate() {
                contours.push((format!("geometry/region/holes/{i}"), hole));
            }
        }
    }
    for (field, segments) in contours {
        for (i, segment) in segments.iter().enumerate() {
            let Some(points) = sink.piece(segment, path)? else {
                run.close(pen, path, sink)?;
                loss(sink.notes, &format!("{path}/{field}/{i}"));
                sink.growth.report(sink.notes)?;
                continue;
            };
            let joined = points
                .first()
                .zip(run.end)
                .is_some_and(|(p, end)| p.distance(end) <= SAME_POINT);
            if !joined {
                run.close(pen, path, sink)?;
            }
            run.end = points.last().copied();
            for p in points.into_iter().skip(usize::from(joined)) {
                let wire = json!({"route_type":"wire","x":p.x,"y":p.y,"width":pen.width,"layer":pen.layer});
                sink.growth.entry(&mut run.route, &wire)?;
            }
            sink.growth.report(sink.notes)?;
        }
        run.close(pen, path, sink)?;
    }
    sink.growth.check(sink.out, sink.notes)
}
