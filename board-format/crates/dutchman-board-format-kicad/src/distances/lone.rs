//! Copper written as filled shapes that touches no pad, via, or track of its net.
//!
//! KiCad 10.0.9 asks for no connection to copper of zones alone, and asks for one to each group of
//! filled shapes that stands by itself. We group the copper of the finished board text, as
//! `docs/neutral-format/kicad-writer.md` describes, and say how many such groups each net has.
use super::*;
use crate::quoted;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model::Board;
use std::collections::BTreeSet;

/// Copper this close meets, in millimeters: the file holds whole nanometers.
const MEET: f64 = 0.000001;

/// Adds one note for each net that has such copper, or one that says we cannot tell. `shapes` are
/// the neutral paths of the filled shapes that have a named net, in the order they are written.
pub(crate) fn note(
    text: &str,
    board: &Board,
    shapes: &[String],
    budget: &Budget,
    notes: &mut Vec<Note>,
    path: &str,
) {
    if shapes.is_empty() {
        return;
    }
    let mut meter = WorkMeter::new(budget);
    let mut parts = Parts::default();
    let found = forms(text, |form| {
        meter.spend(1)?;
        parts.add(form);
        Ok(())
    })
    .and_then(|()| parts.lone(&mut meter));
    let Ok(found) = found else {
        let message = "Whether saved copper written as filled shapes touches no pad, via, or \
             track is unknown: the board has too much copper to compare";
        notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
        return;
    };
    // Each name by the form the file writes it in, so that no net looks through all of them.
    let mut names: BTreeMap<String, &str> = BTreeMap::new();
    for net in board.nets.values() {
        names.entry(quoted(&net.net_name)).or_insert(&net.net_name);
    }
    for lone in found {
        let name = names.get(&format!("\"{}\"", lone.net)).copied();
        let message = format!(
            "{} piece(s) of saved copper on net {} touch no pad, via, or track; KiCad's design \
             rule check lists each as unconnected",
            lone.count,
            name.unwrap_or(lone.net)
        );
        let mut note = Note::new("target.intent_flattened", Stage::Encode, message);
        let pours: BTreeSet<&String> = lone.shapes.iter().filter_map(|i| shapes.get(*i)).collect();
        note.field_paths = pours.into_iter().cloned().collect();
        // The pours are mostly fewer than the pieces that lie in them; one piece that lies in
        // two of them counts for each.
        note.count = (lone.count as u64).max(note.field_paths.len() as u64);
        note.omitted_examples = note.count.saturating_sub(note.field_paths.len() as u64);
        notes.push(note);
    }
}

/// The lone copper of one net.
struct Lone<'t> {
    /// The net as the file writes it.
    net: &'t str,
    /// How many connections the lone groups leave open.
    count: usize,
    /// The filled shapes of those groups, by their place among the shapes that have a net.
    shapes: Vec<usize>,
}

/// Filled shapes and zone fills that touch each other.
#[derive(Default)]
struct Group {
    anchored: bool,
    shapes: Vec<usize>,
}

/// The first object of the group of an object.
fn root(parent: &mut [usize], mut at: usize) -> usize {
    while let Some(&up) = parent.get(at) {
        if up == at {
            break;
        }
        let over = parent.get(up).copied().unwrap_or(up);
        if let Some(slot) = parent.get_mut(at) {
            *slot = over;
        }
        at = over;
    }
    at
}

fn join(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    if let Some(slot) = parent.get_mut(a) {
        *slot = b;
    }
}

fn is_area(copper: &Copper) -> bool {
    matches!(copper.kind, Kind::Drawing | Kind::Fill)
}

impl<'t> Parts<'t> {
    /// The nets with groups of filled shapes and zone fills that hold a filled shape and touch no
    /// pad, via, or track, so that each is one more open connection.
    fn lone(&self, meter: &mut WorkMeter) -> Result<Vec<Lone<'t>>, Refusal> {
        let nets: BTreeSet<&str> = self
            .copper
            .iter()
            .filter(|c| c.kind == Kind::Drawing && !c.of_part && !c.net.is_empty())
            .map(|c| c.net)
            .collect();
        if nets.is_empty() {
            return Ok(Vec::new());
        }
        // The pieces of each object; those of one object follow each other.
        let mut own = vec![0..0; self.copper.len()];
        let mut first = 0;
        for pieces in self.pieces.chunk_by(|a, b| a.copper == b.copper) {
            let end = first + pieces.len();
            if let Some(slot) = pieces.first().and_then(|p| own.get_mut(p.copper)) {
                *slot = first..end;
            }
            first = end;
        }
        let around = |p: &Piece| p.edge.bounds().grown(p.half);
        let index = BoxIndex::new(self.pieces.iter().map(around));
        let mut rings = Rings::default();
        let mut parent: Vec<usize> = (0..self.copper.len()).collect();
        let mut anchored = vec![false; self.copper.len()];
        for (a, copper) in self.copper.iter().enumerate() {
            // Zone fill and filled shapes look for what they touch; a filled pad may hold one.
            if copper.of_part
                || !nets.contains(copper.net)
                || !(is_area(copper) || !copper.filled.is_empty())
            {
                continue;
            }
            let pieces = self
                .pieces
                .get(own.get(a).cloned().unwrap_or(0..0))
                .unwrap_or_default();
            let beside = |b: usize| {
                self.copper.get(b).filter(|other| {
                    b != a
                        && !other.of_part
                        && other.net == copper.net
                        && other.layers & copper.layers != 0
                        && (is_area(copper) || is_area(other))
                })
            };
            let mut touched = BTreeSet::new();
            let mut whole = Bounds::EMPTY;
            for piece in pieces {
                let place = around(piece);
                whole = whole.with(&place);
                for near in index.near(&place.grown(MEET), meter)? {
                    let Some(other) = self.pieces.get(near) else {
                        continue;
                    };
                    if beside(other.copper).is_none() || touched.contains(&other.copper) {
                        continue;
                    }
                    meter.spend(1)?;
                    if piece.edge.gap(&other.edge).0 - piece.half - other.half <= MEET {
                        touched.insert(other.copper);
                    }
                }
            }
            // One may lie wholly inside the other, away from its edges.
            let mut within = BTreeSet::new();
            for near in index.near(&whole, meter)? {
                if let Some(other) = self.pieces.get(near) {
                    within.insert(other.copper);
                }
            }
            for b in within {
                let Some(other) = beside(b) else {
                    continue;
                };
                if touched.contains(&b) {
                    continue;
                }
                let theirs = self.pieces.get(own.get(b).cloned().unwrap_or(0..0));
                let theirs = theirs.unwrap_or_default();
                if self.holds_one(copper, other, theirs, &mut rings, meter)?
                    || self.holds_one(other, copper, pieces, &mut rings, meter)?
                {
                    touched.insert(b);
                }
            }
            for b in touched {
                let Some(other) = self.copper.get(b) else {
                    continue;
                };
                if is_area(copper) && is_area(other) {
                    join(&mut parent, a, b);
                } else {
                    let area = if is_area(copper) { a } else { b };
                    if let Some(anchor) = anchored.get_mut(area) {
                        *anchor = true;
                    }
                }
            }
        }
        // Each group by its first object, for each net.
        let mut groups: BTreeMap<(&str, usize), Group> = BTreeMap::new();
        let mut shapes = 0usize;
        for (i, copper) in self.copper.iter().enumerate() {
            if copper.of_part || !is_area(copper) || copper.net.is_empty() {
                continue;
            }
            // Its place among the shapes that have a net.
            let shape = (copper.kind == Kind::Drawing).then(|| {
                shapes += 1;
                shapes - 1
            });
            if !nets.contains(copper.net) {
                continue;
            }
            let group = groups
                .entry((copper.net, root(&mut parent, i)))
                .or_default();
            group.anchored |= anchored.get(i) == Some(&true);
            group.shapes.extend(shape);
        }
        // Sorted by net once: there can be as many nets as shapes.
        let mut by_net: BTreeMap<&str, Vec<&Group>> = BTreeMap::new();
        for (&(net, _), group) in &groups {
            if !group.anchored && !group.shapes.is_empty() {
                by_net.entry(net).or_default().push(group);
            }
        }
        let others: BTreeSet<&str> = self
            .copper
            .iter()
            .filter(|c| !is_area(c))
            .map(|c| c.net)
            .collect();
        let mut found = Vec::new();
        for net in nets {
            let lone = by_net.get(net).map_or(&[][..], Vec::as_slice);
            // A net of such copper alone needs one connection less than it has groups.
            let other = others.contains(net);
            let count = lone.len().saturating_sub(usize::from(!other));
            if count > 0 {
                let shapes = lone.iter().flat_map(|g| g.shapes.iter().copied()).collect();
                found.push(Lone { net, count, shapes });
            }
        }
        Ok(found)
    }

    /// Whether the filled part of `outer` holds a point of `inner`, whose pieces are `pieces`.
    fn holds_one(
        &self,
        outer: &Copper,
        inner: &Copper,
        pieces: &[Piece],
        rings: &mut Rings,
        meter: &mut WorkMeter,
    ) -> Result<bool, Refusal> {
        if outer.filled.is_empty() {
            return Ok(false);
        }
        // The start of the object and of each of its contours.
        let starts = inner
            .filled
            .iter()
            .filter_map(|contour| self.pieces.get(contour.start))
            .chain(pieces.first());
        for piece in starts {
            if self.covers(outer, piece.edge.from, rings, meter)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
