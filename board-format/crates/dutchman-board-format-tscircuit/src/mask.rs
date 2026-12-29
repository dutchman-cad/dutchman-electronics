//! Solder mask settings of pads and vias, from the vendored `pcb_via.ts`, `pcb_smtpad.ts`,
//! `pcb_plated_hole.ts`, and `pcb_hole.ts`.
use super::{areas::set, loss, SAME_POINT};
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::*;
use serde_json::{json, Value};

/// Millimeters: a margin this small opens the mask exactly at the copper.
const NO_MARGIN: f64 = 1e-9;

/// What a padstack says about the mask on one side of the board.
#[derive(Clone, Copy, Default)]
pub(super) struct Face {
    tented: Option<bool>,
    margin: Option<f64>,
    /// The margin is a rule of the whole board, not one of this pad.
    ruled: bool,
}

impl Face {
    fn grows(&self) -> bool {
        self.margin.is_some_and(|m| m.abs() > NO_MARGIN)
    }
}

/// Which of the two faces a layer's mask setting is for.
fn face<'f>(board: &Board, id: &str, faces: &'f mut [Face; 2]) -> Option<&'f mut Face> {
    let layer = board.layers.get(id)?;
    let [top, bottom] = faces;
    match (layer.kind, layer.side) {
        (LayerKind::SolderMask, Side::Top) => Some(top),
        (LayerKind::SolderMask, Side::Bottom) => Some(bottom),
        _ => None,
    }
}

/// The mask settings of the top and the bottom. A setting that belongs to neither, contradicts
/// another one, or is a share of the pad's size gets a note here.
fn faces(board: &Board, padstack: &Padstack, path: &str, notes: &mut Vec<Note>) -> [Face; 2] {
    stated(board, padstack, |_| false, path, notes)
}

/// The same, without the margins of the layers that `skip` names.
fn stated(
    board: &Board,
    padstack: &Padstack,
    skip: impl Fn(&str) -> bool,
    path: &str,
    notes: &mut Vec<Note>,
) -> [Face; 2] {
    let mut faces = [Face::default(); 2];
    for (id, tented) in &padstack.tenting {
        match face(board, id, &mut faces) {
            Some(f) if f.tented.is_none_or(|t| t == *tented) => f.tented = Some(*tented),
            _ => loss(notes, &object_path(path, "padstack/tenting", id)),
        }
    }
    for (id, margin) in padstack.margins.iter().filter(|(id, _)| !skip(id)) {
        let share = margin.ratio.is_some_and(|r| r != 0.0);
        let value = margin.absolute.or(margin.ratio);
        match (face(board, id, &mut faces), value) {
            (_, None) => {}
            (Some(f), Some(value)) if !share && f.margin.is_none_or(|m| m == value) => {
                f.margin = Some(value);
                f.ruled = margin.inherited_from == Some(Inheritance::BoardRule);
            }
            _ => loss(notes, &object_path(path, "padstack/margins", id)),
        }
    }
    faces
}

fn lost_margin(notes: &mut Vec<Note>, path: &str, message: &str) {
    notes.push(
        Note::new("target.feature_dropped", Stage::Encode, message)
            .with_path(format!("{path}/padstack/margins")),
    );
}

/// Sets which sides of a via the mask covers. A via has no field for a margin.
pub(super) fn via(
    board: &Board,
    padstack: &Padstack,
    element: &mut Value,
    path: &str,
    notes: &mut Vec<Note>,
) {
    let faces = faces(board, padstack, path, notes);
    for (face, field) in faces.iter().zip(["tented_on_top", "tented_on_bottom"]) {
        if let Some(tented) = face.tented {
            set(element, field, json!(tented));
        }
    }
    if faces.iter().any(|f| f.grows() && f.tented != Some(true)) {
        lost_margin(
            notes,
            path,
            "Circuit JSON cannot set a via's solder mask margin, so the mask opens exactly at \
             its copper",
        );
    } else if faces.iter().any(Face::grows) {
        lost_margin(
            notes,
            path,
            "The mask covers this side of the via, so its margin opens nothing; the value was omitted",
        );
    }
}

/// Sets the one mask setting an element of a pad has.
fn fields(face: Face, element: &mut Value, path: &str, notes: &mut Vec<Note>) {
    let covered = "is_covered_with_solder_mask";
    match (face.tented, face.margin) {
        (Some(true), _) => {
            set(element, covered, json!(true));
            if face.grows() {
                lost_margin(
                    notes,
                    path,
                    "The mask covers the pad, so its margin opens nothing; the value was omitted",
                );
            }
        }
        // A pad that is covered and has a margin is open by that margin: see docs/tscircuit.md.
        (_, Some(margin)) if face.grows() => {
            set(element, covered, json!(true));
            set(element, "soldermask_margin", json!(margin));
        }
        (Some(false), _) | (None, Some(_)) => set(element, covered, json!(false)),
        (None, None) => {}
    }
}

/// The mask settings of a pad without a hole, for the top and the bottom of its padstack. Its paste
/// settings are those of `surface.rs`.
pub(super) fn surface(
    board: &Board,
    padstack: &Padstack,
    path: &str,
    notes: &mut Vec<Note>,
) -> [Face; 2] {
    let paste = |id: &str| board.layers.get(id).map(|l| l.kind) == Some(LayerKind::Paste);
    stated(board, padstack, paste, path, notes)
}

/// Sets the mask of a surface pad with its copper on this side of the padstack, which a part on
/// the bottom side turns to the other side of the board. No mask covers an inner layer.
pub(super) fn on_face(
    [top, bottom]: &[Face; 2],
    side: Option<Side>,
    element: &mut Value,
    path: &str,
    notes: &mut Vec<Note>,
) {
    match side {
        Some(Side::Top) => fields(*top, element, path, notes),
        Some(Side::Bottom) => fields(*bottom, element, path, notes),
        _ => {}
    }
}

/// Notes the settings of a face where a surface pad has no copper. Only a setting of the pad's own
/// that differs from the one on its copper is lost there.
pub(super) fn off_face(
    [top, bottom]: &[Face; 2],
    faces: &[super::surface::Face],
    path: &str,
    notes: &mut Vec<Note>,
) {
    let has = |side| faces.iter().any(|face| face.local == Some(side));
    let (own, other) = match (has(Side::Top), has(Side::Bottom)) {
        (true, true) => return,
        (false, true) => (*bottom, top),
        (true, false) => (*top, bottom),
        // Copper on inner layers only.
        (false, false) => {
            for face in [top, bottom] {
                lost_there(Face::default(), face, path, notes);
            }
            return;
        }
    };
    lost_there(own, other, path, notes);
}

/// An unplated pad that has no copper on an outer face opens over its hole only there. A margin of
/// that face would open the mask around the hole as far as the pad's copper elsewhere reaches, also
/// a margin of the whole board, so a note says that this opening is not there. `faces` are those
/// with copper of a pad whose holes have no wall.
pub(super) fn beside_copper(
    masks: &[Face; 2],
    faces: &[super::surface::Face],
    path: &str,
    notes: &mut Vec<Note>,
) {
    let lost = [Side::Top, Side::Bottom]
        .into_iter()
        .zip(masks)
        .any(|(side, mask)| {
            mask.margin.is_some()
                && mask.tented != Some(true)
                && !faces.iter().any(|face| face.local == Some(side))
        });
    if lost {
        lost_margin(
            notes,
            path,
            "The mask opens only over the hole on the side where an unplated pad has no copper; \
             the wider opening of its margin there was omitted",
        );
    }
}

fn lost_there(own: Face, other: &Face, path: &str, notes: &mut Vec<Note>) {
    if other.tented.is_some() && other.tented != own.tented {
        loss(notes, &format!("{path}/padstack/tenting"));
    }
    if other.grows() && !other.ruled && other.margin != own.margin {
        loss(notes, &format!("{path}/padstack/margins"));
    }
}

/// Sets the mask of a plated through pad. Its element has one setting for both faces, and always
/// opens the mask.
pub(super) fn through_pad(
    board: &Board,
    padstack: &Padstack,
    element: &mut Value,
    path: &str,
    notes: &mut Vec<Note>,
) {
    // Its paste settings are those of `paste.rs`.
    let [top, bottom] = surface(board, padstack, path, notes);
    if top.tented == bottom.tented && top.margin == bottom.margin && top.tented != Some(true) {
        fields(top, element, path, notes);
        return;
    }
    let tented = [top, bottom].iter().any(|f| f.tented == Some(true));
    if tented || top.tented != bottom.tented {
        loss(notes, &format!("{path}/padstack/tenting"));
    }
    if top.grows() || bottom.grows() {
        loss(notes, &format!("{path}/padstack/margins"));
    }
}

/// The margin by which an opening is larger than the copper on every side of it. `None` when the
/// opening is not the copper with one margin: it lies elsewhere, is turned, or has another shape.
fn margin_of(copper: &LayerShape, opening: &LayerShape) -> Option<f64> {
    let (
        LayerShape::Shape {
            shape: copper,
            offset: at,
            rotation: turn,
        },
        LayerShape::Shape {
            shape,
            offset,
            rotation,
        },
    ) = (copper, opening)
    else {
        return None;
    };
    if at.distance(*offset) > SAME_POINT {
        return None;
    }
    let turned = (turn - rotation).abs() > NO_MARGIN;
    if let (Shape::Circle { diameter: a }, Shape::Circle { diameter: b }) = (copper, shape) {
        return Some((b - a) / 2.0);
    }
    if turned {
        return None;
    }
    if copper == shape {
        return Some(0.0);
    }
    match (copper, shape) {
        (
            Shape::Rectangle {
                width: a,
                height: b,
            },
            Shape::Rectangle { width, height },
        )
        | (
            Shape::Oval {
                width: a,
                height: b,
            },
            Shape::Oval { width, height },
        ) => {
            let (x, y) = ((width - a) / 2.0, (height - b) / 2.0);
            ((x - y).abs() <= SAME_POINT).then_some(x)
        }
        _ => None,
    }
}

const UNSAID: &str = "Circuit JSON cannot say this solder mask opening of the pad's own, so the \
                      pad is left uncovered: the mask opens over all of its copper, also where \
                      the source covers it, and not beyond the copper";

const OTHER_MARGIN: &str =
    "Circuit JSON has one solder mask margin for both faces of a plated pad. \
    The source opens the mask on this face exactly at the copper, and the file opens it by the \
    margin of the other face";
const LOST_BESIDE: &str =
    "Circuit JSON has one solder mask setting for both faces of a plated pad, \
    and one face has an opening of its own, so the margin of the other face was omitted: the mask \
    opens there exactly at the copper";

/// Writes the mask openings that the padstack draws itself on `sides`, the faces the element opens
/// to. An element has a margin and no shape, so an opening that is the copper with one margin, the
/// same on all of these faces, is written as that margin. Any other leaves the pad uncovered, which
/// opens no less than the source does over the copper, with a note at the opening.
pub(super) fn openings(
    board: &Board,
    padstack: &Padstack,
    sides: &[Side],
    element: &mut Value,
    path: &str,
    notes: &mut Vec<Note>,
) {
    let on = |id: &str, kind: LayerKind, side: Side| {
        let layer = board.layers.get(id);
        layer.is_some_and(|l| l.kind == kind && l.side == side)
    };
    // Each drawn opening, by its layer, with its margin.
    let mut drawn = Vec::new();
    let mut faces = 0usize;
    for side in sides {
        let copper = padstack
            .layers
            .iter()
            .find(|(id, _)| on(id, LayerKind::Copper, *side))
            .map(|(_, shape)| shape);
        let before = drawn.len();
        for (id, opening) in &padstack.layers {
            if matches!(opening, LayerShape::Shape { .. }) && on(id, LayerKind::SolderMask, *side) {
                drawn.push((id, copper.and_then(|c| margin_of(c, opening))));
            }
        }
        faces = faces.saturating_add(usize::from(drawn.len() > before));
    }
    let Some(&(_, first)) = drawn.first() else {
        return;
    };
    for (id, _) in &drawn {
        // The drawn opening is the opening, so a margin or tenting of the pad beside it is not
        // applied.
        let own = padstack.margins.get(*id).is_some_and(|m| {
            m.inherited_from != Some(Inheritance::BoardRule)
                && [m.absolute, m.ratio]
                    .iter()
                    .any(|v| v.is_some_and(|v| v != 0.0))
        });
        if own {
            loss(notes, &object_path(path, "padstack/margins", id));
        }
        if padstack.tenting.get(*id) == Some(&true) {
            loss(notes, &object_path(path, "padstack/tenting", id));
        }
    }
    let alike = |margin: Option<f64>| {
        margin
            .zip(first)
            .is_some_and(|(m, first)| (m - first).abs() <= SAME_POINT)
    };
    let said = faces == sides.len() && drawn.iter().all(|(_, margin)| alike(*margin));
    let at_copper = |margin: Option<f64>| margin.is_some_and(|m| m.abs() <= SAME_POINT);
    let written = element.get("soldermask_margin").and_then(Value::as_f64);
    let written = written.is_some_and(|m| m.abs() > SAME_POINT);
    // An opening at the copper on one face says nothing against the setting of the other.
    if !said && drawn.iter().all(|(_, margin)| at_copper(*margin)) {
        for (id, _) in drawn.iter().filter(|_| written) {
            notes.push(
                Note::new("target.feature_dropped", Stage::Encode, OTHER_MARGIN)
                    .with_path(object_path(path, "padstack/layers", id)),
            );
        }
        return;
    }
    let margin = first.filter(|m| said && m.abs() > SAME_POINT);
    if let Some(fields) = element.as_object_mut() {
        fields.remove("soldermask_margin");
    }
    // The face without a drawing of its own loses the margin that it had.
    if written && faces < sides.len() {
        lost_margin(notes, path, LOST_BESIDE);
    }
    set(
        element,
        "is_covered_with_solder_mask",
        json!(margin.is_some()),
    );
    if let Some(margin) = margin {
        set(element, "soldermask_margin", json!(margin));
    }
    if !said {
        for (id, margin) in drawn {
            if !at_copper(margin) {
                notes.push(
                    Note::new("target.feature_dropped", Stage::Encode, UNSAID)
                        .with_path(object_path(path, "padstack/layers", id)),
                );
            }
        }
    }
}

/// `padstack` without the openings it draws on the mask of the top and the bottom, or `None` when
/// it draws none.
pub(super) fn without_openings(board: &Board, padstack: &Padstack) -> Option<Padstack> {
    let opening = |id: &str, shape: &LayerShape| {
        let layer = board.layers.get(id);
        matches!(shape, LayerShape::Shape { .. })
            && layer.is_some_and(|l| {
                l.kind == LayerKind::SolderMask && matches!(l.side, Side::Top | Side::Bottom)
            })
    };
    if !padstack.layers.iter().any(|(id, s)| opening(id, s)) {
        return None;
    }
    let mut without = padstack.clone();
    without.layers.retain(|id, shape| !opening(id, shape));
    Some(without)
}

/// How far the copper of a pad without copper left reaches past the edge of its hole: zero when it
/// has none, negative when it lies inside the hole, and `None` when that is not one distance all
/// around.
fn past_hole(board: &Board, pad: &Pad) -> Option<f64> {
    let mut drawn = pad
        .padstack
        .layers
        .iter()
        .filter(|(id, shape)| {
            matches!(shape, LayerShape::Shape { .. })
                && board
                    .layers
                    .get(*id)
                    .is_some_and(|l| l.kind == LayerKind::Copper)
        })
        .peekable();
    if drawn.peek().is_none() {
        return Some(0.0);
    }
    let [Drill {
        profile: DrillProfile::Round { diameter: hole },
        offset: at,
        ..
    }] = pad.drills.as_slice()
    else {
        return None;
    };
    let mut width: Option<f64> = None;
    for (_, copper) in drawn {
        let LayerShape::Shape {
            shape: Shape::Circle { diameter },
            offset,
            ..
        } = copper
        else {
            return None;
        };
        if offset.distance(*at) > SAME_POINT
            || width.is_some_and(|w| (w - diameter).abs() > SAME_POINT)
        {
            return None;
        }
        width = Some(*diameter);
    }
    width.map(|w| (w - hole) / 2.0)
}

/// Sets the mask of a pad that is written as holes without copper. An open mask with no margin says
/// nothing about a hole. A margin is around the copper, or around the hole of a pad that has none,
/// and `pcb_hole.ts` has one around the hole for both faces. So an opening that reaches past the
/// hole, alike on both faces, is written on each hole. One inside the hole changes nothing. A tented
/// side, or another margin on each face, gets a note.
pub(super) fn bare_hole(
    board: &Board,
    pad: &Pad,
    path: &str,
    holes: &mut [Value],
    notes: &mut Vec<Note>,
) {
    let [top, bottom] = faces(board, &pad.padstack, path, notes);
    let tented = [top, bottom].iter().any(|f| f.tented == Some(true));
    if tented {
        loss(notes, &format!("{path}/padstack/tenting"));
    }
    if !top.grows() && !bottom.grows() {
        return;
    }
    if let Some(past) = past_hole(board, pad) {
        let reach = |face: Face| face.margin.unwrap_or(0.0) + past;
        if reach(top) <= NO_MARGIN && reach(bottom) <= NO_MARGIN {
            return;
        }
        if !tented && top.margin.is_some() && top.margin == bottom.margin {
            for hole in holes {
                set(hole, "is_covered_with_solder_mask", json!(true));
                set(hole, "soldermask_margin", json!(reach(top)));
            }
            return;
        }
    }
    loss(notes, &format!("{path}/padstack/margins"));
}
