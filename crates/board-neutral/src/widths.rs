//! Lines whose width is zero. The document has no line without a width.
use crate::{plain::on_circle, repair::near};
use board_model as b;
use dutchman_board_core::{Disposition, Note, Stage};

/// Millimeters: the width the new file gives a drawing whose source states zero. KiCad 10.0.9,
/// run as a program, gives a line or an arc of width 0 this width when it loads a board.
const STATED_WIDTH: f64 = 0.1;

/// What becomes of a drawing with a width.
pub(crate) enum Drawn {
    /// It keeps this width.
    As(f64),
    /// Its source states no width, and it lies where a stated one changes no product.
    Widened(f64),
    /// It is left out, and the note says why.
    Out(Box<Note>),
}

/// The width the document gives a drawing on `layer` whose source says `width`. A negative width
/// is kept, and validation refuses it.
pub(crate) fn drawing(
    index: usize,
    layer: Option<&b::Layer>,
    width: f64,
    at: Option<b::Point>,
) -> Drawn {
    let kind = layer.map(|l| l.kind);
    let name = layer.map_or("", |l| l.name.as_str());
    let out = |why: &str| {
        let message = format!(
            "A drawing on the layer {name:?}{} {why}, so it is omitted from the new file. Draw it \
             there by hand if the board needs it.",
            near(at)
        );
        let note = Note::new("target.feature_dropped", Stage::Encode, message);
        Drawn::Out(Box::new(note.with_path(format!("/graphics/{index}"))))
    };
    if !width.is_finite() {
        return out("has a width that is not a number");
    }
    if width != 0.0 {
        return Drawn::As(width);
    }
    match kind {
        Some(b::LayerKind::Silkscreen | b::LayerKind::Other) => Drawn::Widened(STATED_WIDTH),
        _ => out("has a width of zero"),
    }
}

/// The point where a drawn line or arc starts.
pub(crate) fn start(graphic: &b::Graphic) -> Option<b::Point> {
    match graphic {
        b::Graphic::Line { from, .. } => Some(*from),
        b::Graphic::Arc {
            center,
            radius,
            start_deg,
            ..
        } => Some(on_circle(*center, *radius, *start_deg)),
        b::Graphic::Path { contour, .. } => contour.segments.first().map(|s| match *s {
            b::Segment::Line { from, .. } => from,
            b::Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => on_circle(center, radius, start_deg),
        }),
        b::Graphic::Area { .. } => None,
    }
}

/// The one note for every drawing that got [`STATED_WIDTH`], by their places in the board.
pub(crate) fn widened(paths: Vec<String>) -> Option<Note> {
    let count = paths.len();
    if count == 0 {
        return None;
    }
    let message = format!(
        "{count} drawing(s) on silkscreen or documentation layers have a width of zero in the \
         original. The new file draws them {STATED_WIDTH} mm wide, so you can still see them. \
         Nothing on copper, solder mask, paste, or the board outline changed."
    );
    let mut note = Note::new("geometry.approximated", Stage::Encode, message)
        .with_disposition(Disposition::Approximated);
    note.count = count as u64;
    note.field_paths = paths;
    note.method = Some("stated width".into());
    note.error_bound = Some(STATED_WIDTH);
    Some(note)
}

/// The note for a track or track arc of width zero, which makes no copper to keep.
pub(crate) fn track(index: usize, layer: Option<&b::Layer>, at: b::Point) -> Note {
    let name = layer.map_or("", |l| l.name.as_str());
    let message = format!(
        "A track on the copper layer {name:?}{} has a width of zero, so it is omitted from the \
         new file. If two points should be joined there, draw the track by hand.",
        near(Some(at))
    );
    Note::new("target.feature_dropped", Stage::Encode, message)
        .with_path(format!("/copper/{index}"))
}
