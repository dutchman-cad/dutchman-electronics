//! Solder mask settings of pads and vias, from the vendored `pcb_via.ts`, `pcb_smtpad.ts`, and
//! `pcb_plated_hole.ts`.
use super::{areas::set, loss};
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
            _ => loss(notes, &format!("{path}/padstack/tenting/{id}")),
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
            _ => loss(notes, &format!("{path}/padstack/margins/{id}")),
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
            "A Circuit JSON via has no mask margin, so its mask opens exactly at its copper",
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
    let [top, bottom] = faces(board, padstack, path, notes);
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

/// Notes the mask settings of a pad that is written as a hole without copper. An open mask with
/// no margin says nothing about a hole.
pub(super) fn bare_hole(board: &Board, padstack: &Padstack, path: &str, notes: &mut Vec<Note>) {
    let faces = faces(board, padstack, path, notes);
    if faces.iter().any(|f| f.tented == Some(true)) {
        loss(notes, &format!("{path}/padstack/tenting"));
    }
    if faces.iter().any(Face::grows) {
        loss(notes, &format!("{path}/padstack/margins"));
    }
}
