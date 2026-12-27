//! Where heat sinks sit: on the lids and the copper that the person's own table names.

mod lid;
mod patch;

use std::collections::BTreeSet;

use board_model::{Placement, Side};
use serde_json::{json, Value};

use super::{label, own_texts, HeatsinkMap, Notes, Request};
use crate::board_data::{lens, model::number};
use crate::heatsink_map::SinkKind;
use crate::standard::Recognizer;

const MAX_SURFACES: usize = 1000;

/// What the surfaces are read from.
pub(super) struct Sinks<'a, 'b> {
    pub request: &'b Request<'a>,
    pub recognizer: &'b Recognizer<'a>,
    /// References that several parts have.
    pub shared: &'b BTreeSet<&'a str>,
    pub body: &'b dyn Fn(usize) -> Option<String>,
}

/// A flat rectangle of the design.
struct Place {
    /// `None` when the board's thickness is not known.
    at: Option<[f64; 3]>,
    size: [f64; 2],
}

impl Sinks<'_, '_> {
    /// The entries of the table's parts, in the order of the board.
    pub fn read(
        &self,
        table: &HeatsinkMap,
        notes: &mut Notes,
        lines: &mut Vec<String>,
    ) -> Vec<Value> {
        let board = self.request.board;
        let file = crate::model_map::file_name(self.request.path);
        let (chosen, said) = table.choose(&file, &board.components);
        lines.extend(said.into_iter().map(|line| format!("Board data: {line}")));
        let wanted = chosen.iter().map(|(index, _)| *index).collect();
        let mut trouble = Vec::new();
        let texts = if chosen.is_empty() {
            Default::default()
        } else {
            own_texts(self.request, &wanted, &mut trouble)
        };
        let mut copper = None;
        let mut out = Vec::new();
        for (index, kinds) in chosen {
            let Some(part) = board.components.get(index) else {
                continue;
            };
            let reference = part.designator.as_str();
            if !trouble.is_empty() {
                notes.add("the text printed for the chip is not known", reference);
            }
            let texts = texts.get(&index).map_or(&[][..], Vec::as_slice);
            let label = label(board, texts, part);
            for kind in kinds {
                if out.len() >= MAX_SURFACES {
                    notes.add(
                        "heat sink surfaces after the first 1000 are left out",
                        reference,
                    );
                    continue;
                }
                let head = Head {
                    part,
                    body: (self.body)(index),
                    label: label.clone(),
                    kind,
                };
                out.push(match kind {
                    SinkKind::Chip => self.chip(&head, notes),
                    SinkKind::Copper => {
                        let copper = copper.get_or_insert_with(|| patch::Copper::new(self.request));
                        self.copper(&head, copper, notes)
                    }
                });
            }
        }
        out
    }

    fn chip(&self, head: &Head<'_>, notes: &mut Notes) -> Value {
        let (part, request) = (head.part, self.request);
        let lid = if part.fitted {
            lid::lid(part, request.embedded, self.recognizer, request.bodies)
        } else {
            Err("the part is not fitted")
        };
        let place = match lid {
            Ok(lid) => Some(Place {
                at: request
                    .planes
                    .map(|planes| lens::on_board(part, lid.center, planes)),
                size: lid.size,
            }),
            Err(why) => {
                notes.add(
                    &format!("the heat sink surface on the chip is not known, since {why}"),
                    part.designator.as_str(),
                );
                None
            }
        };
        head.entry(place.as_ref(), part.side, notes)
    }

    fn copper(&self, head: &Head<'_>, copper: &mut patch::Copper<'_>, notes: &mut Notes) -> Value {
        let part = head.part;
        let reference = part.designator.as_str();
        let other = match part.side {
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        };
        let known = !reference.trim().is_empty() && !self.shared.contains(reference);
        let pad = if known {
            copper.thermal_pad(part)
        } else {
            Err("its pads are not told apart from another part's")
        };
        let net = pad.as_ref().ok().map(|pad| pad.net);
        let found = pad.and_then(|pad| copper.patch(part, &pad, other, notes));
        let place = found.as_ref().ok().map(|patch| Place {
            at: patch.height(self.request, other).map(|z| {
                let [x, y] = patch.center;
                [x, y, z]
            }),
            size: patch.size,
        });
        let mut entry = head.entry(place.as_ref(), other, notes);
        let (mut bare, mut beside) = (None, Vec::new());
        match &found {
            Ok(patch) => {
                bare = patch.bare;
                beside = patch.beside.iter().flatten().map(String::as_str).collect();
            }
            Err(why) => notes.add(
                &format!("the copper for the chip's heat sink is not known, since {why}"),
                reference,
            ),
        }
        if let Some(fields) = entry.as_object_mut() {
            fields.insert("chip".into(), json!(reference));
            fields.insert("net".into(), json!(net));
            fields.insert("bare".into(), json!(bare));
            fields.insert("beside".into(), json!(beside));
            if let Some(from) = fields.get_mut("from").and_then(Value::as_object_mut) {
                let layout = |known: bool| json!(known.then_some("layout"));
                from.insert("net".into(), layout(net.is_some()));
                from.insert("bare".into(), layout(bare.is_some()));
                from.insert(
                    "beside".into(),
                    layout(found.as_ref().is_ok_and(|p| p.beside.is_some())),
                );
            }
        }
        entry
    }
}

/// What both kinds of entry share.
struct Head<'a> {
    part: &'a Placement,
    body: Option<String>,
    label: Option<String>,
    kind: SinkKind,
}

impl Head<'_> {
    /// `faces` is the side of the board that the sink stands on.
    fn entry(&self, place: Option<&Place>, faces: Side, notes: &mut Notes) -> Value {
        let part = self.part;
        if place.is_some_and(|p| p.at.is_none()) {
            notes.add(
                "the height of its heat sink surface is not known, since the board's thickness \
                 is not known",
                part.designator.as_str(),
            );
        }
        let at = place.and_then(|p| p.at);
        let up = match faces {
            Side::Top => 1.0,
            Side::Bottom => -1.0,
        };
        let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
        json!({
            "ref": part.designator,
            "label": self.label,
            "kind": self.kind.name(),
            "body": self.body,
            "at": at.map(|p| p.map(number)),
            "normal": [0.0, 0.0, up],
            "along": [number(cos), number(sin), number(0.0)],
            "size": place.map(|p| p.size.map(number)),
            "from": {
                "kind": "map",
                "label": self.label.as_ref().map(|_| "layout"),
                "at": at.map(|_| "layout"),
                "size": place.map(|_| "layout"),
            },
        })
    }
}
