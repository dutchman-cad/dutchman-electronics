//! `--layer` for a job: a mapping names layers as the matrix does, and moves what they hold by the
//! rules that every reader shares ([`board_model::map_board`]).
use super::*;
use board_model::{map_board, Layer, LayerKind, LayerMap, MappedBoard, StackPosition};

/// The prefix of an entry that names a purpose, not a layer.
const PURPOSE: &str = "purpose:";

fn refuse(message: impl std::fmt::Display) -> ReadError {
    bad(format!("layer mapping: {message}"))
}

/// The names the mapping gives, without the purposes.
fn names(map: &LayerMap) -> impl Iterator<Item = &str> {
    map.0.iter().map(|(name, _)| name.as_str()).filter(|name| {
        !name
            .get(..PURPOSE.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(PURPOSE))
    })
}

impl Job {
    /// Refuses a name the matrix does not have, and a layer whose role cannot change.
    fn check_names(&self, map: &LayerMap) -> Result<(), ReadError> {
        for name in names(map) {
            let Some(layer) = self.matrix.layers.iter().find(|l| l.name == name) else {
                let all: Vec<&str> = self.matrix.layers.iter().map(|l| l.name.as_str()).collect();
                return Err(refuse(format!(
                    "no layer named {name}; available layers: {}",
                    all.join(", ")
                )));
            };
            let holds = match layer.kind.as_str() {
                "DOCUMENT" if name == OUTLINE_LAYER => {
                    return Err(refuse(format!(
                        "{name} is the board edge and keeps its role"
                    )));
                }
                "DRILL" => "the drilled holes",
                "COMPONENT" => "the parts",
                "DIELECTRIC" => "a sheet of the stack",
                "DOCUMENT" if !documents::is_drawing(layer) => "how vias are protected",
                _ => continue,
            };
            return Err(refuse(format!("{name} holds {holds} and keeps its role")));
        }
        Ok(())
    }

    /// Applies `map` to a board read from this job.
    pub(super) fn map_layers(
        &self,
        board: &mut Board,
        map: &LayerMap,
        notes: &mut Vec<Note>,
    ) -> Result<MappedBoard, ReadError> {
        self.check_names(map)?;
        let signals = self.signals();
        let named: BTreeSet<&str> = names(map).collect();
        let mut masks = Vec::new();
        for row in &self.matrix.layers {
            if board.layers.iter().any(|l| l.name == row.name) {
                continue;
            }
            let side = mask::side_of(row.row, &signals);
            let is_mask = row.kind == "SOLDER_MASK" && side.is_some();
            let layer = Layer {
                name: row.name.clone(),
                kind: if is_mask {
                    LayerKind::SolderMask
                } else {
                    LayerKind::Other
                },
                side: side.filter(|_| is_mask),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            };
            if is_mask {
                // Also one that the mapping does not name: via tenting comes from all of them.
                masks.push(layer);
            } else if named.contains(row.name.as_str()) {
                // The read said why it holds nothing: no file, no side, or unreadable.
                board.layers.push(layer);
            }
        }
        map_board(board, &masks, map, notes)
    }

    /// Changes a listing of this job to the roles that `map` gives.
    pub fn map_listing(
        &self,
        listing: &mut [LayerListing],
        map: &LayerMap,
    ) -> Result<(), ReadError> {
        self.check_names(map)?;
        // The place of each copper layer in the listing stands for its place in the stack.
        let place = |k: usize| StackPosition {
            depth: f64::from(u32::try_from(k).unwrap_or(u32::MAX)),
            thickness: 0.0,
        };
        let sources: Vec<Layer> = listing
            .iter()
            .map(|row| Layer {
                name: row.name.clone(),
                kind: match row.drawn_as {
                    DrawnAs::Copper(_) => LayerKind::Copper,
                    DrawnAs::Silkscreen(_) => LayerKind::Silkscreen,
                    DrawnAs::Mask(_) => LayerKind::SolderMask,
                    _ => LayerKind::Other,
                },
                side: row.side,
                position: match row.drawn_as {
                    DrawnAs::Copper(number) => Some(place(number.unwrap_or(1))),
                    _ => None,
                },
                purpose: row.purpose.clone(),
                pair: None,
                counts: None,
            })
            .collect();
        let before: Vec<DrawnAs> = listing.iter().map(|row| row.drawn_as).collect();
        let retained = map.retained_drawings(&sources);
        for (index, target) in map.resolve(&sources, &mut Vec::new())? {
            let number = sources.iter().zip(&before).find_map(|(s, drawn)| {
                (s.position.is_some() && s.position == target.position).then_some(*drawn)
            });
            let Some(row) = listing.get_mut(index) else {
                continue;
            };
            row.drawn_as = match (target.kind, target.side) {
                (LayerKind::Copper, _) => number.unwrap_or(DrawnAs::Copper(None)),
                (LayerKind::Silkscreen, side) => DrawnAs::Silkscreen(side),
                (LayerKind::SolderMask, Some(side)) => DrawnAs::Mask(side),
                (LayerKind::Paste, Some(side)) => DrawnAs::Paste(side),
                _ => DrawnAs::LeftOut,
            };
            // A courtyard destination assigns its side explicitly, including no side.
            if retained.contains(&index) {
                row.purpose = target.purpose;
                row.role_source = Some("mapping".into());
                row.side = target.side;
                row.pair = None;
            } else if row.drawn_as != DrawnAs::LeftOut {
                row.side = target.side;
            }
        }
        Ok(())
    }
}
