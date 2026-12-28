//! Boards with more inner copper layers than the vendored `layer_ref.ts` names, which is `inner1`
//! to `inner8`. One note says which layers are left out, and one for each kind of thing that was on
//! them lists those.
use super::areas::{Copper, INNER};
use super::envelope::listed;
use dutchman_board_core::{Listed, Note, Stage};
use dutchman_board_model::*;
use std::collections::{BTreeMap, BTreeSet};

/// The most nets that the note on them names in its message.
const MOST_NAMED: usize = 10;

/// Says which copper layers of the stack the file cannot name, when there are any.
pub(super) fn layers(copper: &Copper, path: &str, notes: &mut Vec<Note>) {
    let lost = copper.beyond();
    if lost.is_empty() {
        return;
    }
    let names: Vec<String> = lost
        .iter()
        .map(|id| {
            let layer = copper.board.layers.get(*id);
            let name = layer.and_then(|l| l.name.as_deref());
            format!("{:?}", name.filter(|n| !n.is_empty()).unwrap_or(id))
        })
        .collect();
    let (what, them) = if names.len() == 1 {
        ("layer", "this layer")
    } else {
        ("layers", "these layers")
    };
    let all = copper.count();
    // The two outer layers and the named inner ones.
    let held = INNER.len().saturating_add(2);
    let message = format!(
        "This board has {all} copper layers; Circuit JSON holds {held}. The copper of the {what} \
         {} is left out, so connections that run through {them} are broken in the file",
        listed(&names)
    );
    let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
    note.field_paths
        .extend(lost.iter().map(|id| object_path(path, "layers", id)));
    note.count = lost.len() as u64;
    notes.push(note);
}

/// What is missing because of those layers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Lost {
    Track,
    Area,
    Via,
    /// The copper of a surface pad on one layer, where the pad also has copper elsewhere.
    Face,
    Pad,
    /// The copper of a via or plated pad whose hole is written.
    Ring,
}

impl Lost {
    fn says(self, count: u64) -> String {
        match self {
            Lost::Track => format!("{count} track(s) on layers that are left out are not there"),
            Lost::Area => {
                format!("{count} copper area(s) on layers that are left out are not there")
            }
            Lost::Via => format!(
                "{count} via(s) that start or end on a layer that is left out are not there, \
                 because the file cannot name their span"
            ),
            Lost::Face => {
                format!("{count} surface pad shape(s) on layers that are left out are not there")
            }
            Lost::Pad => format!(
                "{count} surface pad(s) with copper only on layers that are left out are not there"
            ),
            Lost::Ring => format!(
                "{count} via(s) or plated pad(s) keep their holes, but not their copper on layers \
                 that are left out"
            ),
        }
    }
}

/// The objects of each kind of loss, and the nets that lose copper.
#[derive(Default)]
pub(super) struct Tally<'a> {
    lost: BTreeMap<Lost, Listed>,
    nets: BTreeSet<&'a str>,
    /// The part and the ID of each pad that is left out whole.
    pub(super) gone: BTreeSet<(&'a str, &'a str)>,
}

impl<'a> Tally<'a> {
    /// Counts one object. `net` is the net whose copper this takes away.
    pub(super) fn add(&mut self, what: Lost, path: String, net: Option<&'a NetRef>) {
        if let Some(NetRef::Net { id }) = net {
            self.nets.insert(id);
        }
        self.lost.entry(what).or_default().add_times(path, 1);
    }

    /// Counts a surface pad that has copper on no layer of the file.
    pub(super) fn pad(&mut self, pad: (&'a str, &'a str), path: String, net: Option<&'a NetRef>) {
        self.gone.insert(pad);
        self.add(Lost::Pad, path, net);
    }

    /// Counts a written via or plated pad that has copper on a layer the file lacks. Its hole
    /// still connects the layers of the file, so it takes nothing from its net.
    pub(super) fn ring(&mut self, copper: &Copper, (stack, bottom): (&Padstack, bool), path: &str) {
        let mut layers = stack.layers.iter();
        if layers.any(|(id, l)| {
            copper.is_beyond(copper.placed(id, bottom)) && matches!(l, LayerShape::Shape { .. })
        }) {
            self.add(Lost::Ring, path.to_string(), None);
        }
    }

    /// One note for each kind of loss, and one that names the nets.
    pub(super) fn notes(&mut self, board: &Board, bp: &str, notes: &mut Vec<Note>) {
        for (what, objects) in std::mem::take(&mut self.lost) {
            let message = what.says(objects.count());
            let note = Note::new("target.feature_dropped", Stage::Encode, message);
            notes.push(objects.note(note));
        }
        if self.nets.is_empty() {
            return;
        }
        let mut names: Vec<String> = self
            .nets
            .iter()
            .take(MOST_NAMED)
            .map(|id| {
                let net = board.nets.get(*id);
                format!("{:?}", net.map_or(*id, |n| n.net_name.as_str()))
            })
            .collect();
        let more = self.nets.len().saturating_sub(names.len());
        if more > 0 {
            names.push(format!("{more} more"));
        }
        let message = format!(
            "Copper of these nets is left out, so it may not join all their pads in the file: {}",
            listed(&names)
        );
        let note = Note::new("target.feature_dropped", Stage::Encode, message);
        let nets: Listed = (self.nets.iter())
            .map(|id| object_path(bp, "nets", id))
            .collect();
        notes.push(nets.note(note));
    }
}
