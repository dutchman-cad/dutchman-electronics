//! The room that the paths of a document take. A writer names an object by its path, such as
//! `/boards/main/components/U1/pads/1`, in its working lists, its notes, and, for some formats,
//! its output. The path repeats the ID of the board, and that of the part, for every object
//! below. So a small document with one long ID can ask a writer for gigabytes, much of it in
//! lists that hold nothing yet to count. This check comes before all of them.

//!
//! A note names an object by its path, as a JSON pointer (RFC 6901), and every writer makes
//! those paths here: an ID may hold `/` or `~`, and a pad is in its footprint, not in the part
//! that uses the footprint.

use std::collections::BTreeMap;

use dutchman_board_core::{Budget, BudgetExceeded};

use crate::design::{Component, Footprint};
use crate::document::{Board, Document};
use crate::pads::{Drill, Padstack};

/// An ID or a name as one step of a JSON pointer: RFC 6901, section 3, writes a `~` in a step as
/// `~0` and a `/` as `~1`.
pub fn path_step(id: &str) -> String {
    id.replace('~', "~0").replace('/', "~1")
}

/// The path of a board.
pub fn board_path(board: &str) -> String {
    format!("/boards/{}", path_step(board))
}

/// The path of the object `id` of a board's collection, such as `nets`. `board` is the path of
/// the board.
pub fn object_path(board: &str, collection: &str, id: &str) -> String {
    format!("{board}/{collection}/{}", path_step(id))
}

/// The path of a pad: it is in the footprint, which several parts may use. `board` is the path of
/// the board.
pub fn pad_path(board: &str, footprint: &str, pad: &str) -> String {
    let footprint = object_path(board, "footprints", footprint);
    format!("{footprint}/pads/{}", path_step(pad))
}

/// The path of the net of a pad: that is in the part. `board` is the path of the board.
pub fn pad_net_path(board: &str, component: &str, pad: &str) -> String {
    let component = object_path(board, "components", component);
    format!("{component}/pad_nets/{}", path_step(pad))
}

/// Checks that the path of every object, once each, and the paths of all entries of any one pad,
/// via, or zone fit `max_output_bytes`. An object that is written takes about as many bytes in
/// the output as its path does, so an ordinary board is far below the limit.
pub fn check_paths(document: &Document, budget: &Budget) -> Result<(), BudgetExceeded> {
    let mut paths = Paths { budget, total: 0 };
    for (id, board) in &document.boards {
        paths.board(path(length("/boards"), id), board)?;
    }
    Ok(())
}

fn length(text: &str) -> u64 {
    text.len() as u64
}

/// The length of the path of `id` below a path of `base` bytes.
fn path(base: u64, id: &str) -> u64 {
    base.saturating_add(1).saturating_add(length(id))
}

/// The layers, settings, and holes of a pad or via, each of which can have a path of its own.
fn entries(padstack: &Padstack, drills: &[Drill]) -> u64 {
    [
        padstack.layers.len(),
        padstack.thermal.len(),
        padstack.margins.len(),
        padstack.tenting.len(),
        drills.len(),
    ]
    .into_iter()
    .fold(0, |sum, count| sum.saturating_add(count as u64))
}

/// What the paths of one footprint's items take for each part that uses it.
#[derive(Clone, Copy, Default)]
struct Items {
    count: u64,
    /// The bytes of all their IDs, with the names of their collections.
    ids: u64,
    /// The most entries of one pad, and the most bytes that the ID of a pad takes in the paths
    /// of all its entries.
    most: u64,
    most_ids: u64,
}

impl Items {
    fn new(footprint: &Footprint) -> Items {
        let mut items = Items::default();
        for (id, pad) in &footprint.pads {
            let entries = entries(&pad.padstack, &pad.drills);
            items.add("pads", id);
            items.most = items.most.max(entries);
            items.most_ids = items.most_ids.max(entries.saturating_mul(length(id)));
        }
        for id in footprint.graphics.keys() {
            items.add("graphics", id);
        }
        for id in footprint.texts.keys() {
            items.add("texts", id);
        }
        for id in footprint.rule_areas.keys() {
            items.add("rule_areas", id);
        }
        items
    }

    fn add(&mut self, family: &str, id: &str) {
        self.count = self.count.saturating_add(1);
        self.ids = self.ids.saturating_add(path(path(0, family), id));
    }
}

struct Paths<'a> {
    budget: &'a Budget,
    total: u64,
}

impl Paths<'_> {
    fn check(&self, bytes: u64) -> Result<(), BudgetExceeded> {
        let allowed = self.budget.max_output_bytes;
        self.budget.check("max_output_bytes", allowed, bytes)
    }

    fn add(&mut self, bytes: u64) -> Result<(), BudgetExceeded> {
        self.total = self.total.saturating_add(bytes);
        self.check(self.total)
    }

    /// The paths of one collection of a board whose own path has `base` bytes.
    fn family<'k>(
        &mut self,
        base: u64,
        name: &str,
        ids: impl Iterator<Item = &'k String>,
    ) -> Result<(), BudgetExceeded> {
        let base = path(base, name);
        for id in ids {
            self.add(path(base, id))?;
        }
        Ok(())
    }

    fn board(&mut self, base: u64, board: &Board) -> Result<(), BudgetExceeded> {
        self.family(base, "layers", board.layers.keys())?;
        self.family(base, "nets", board.nets.keys())?;
        self.family(base, "netclasses", board.netclasses.keys())?;
        self.family(base, "differential_pairs", board.differential_pairs.keys())?;
        self.family(base, "rules", board.rules.keys())?;
        self.family(base, "footprints", board.footprints.keys())?;
        self.family(base, "variants", board.variants.keys())?;
        self.family(base, "groups", board.groups.keys())?;
        self.family(base, "routes", board.routes.keys())?;
        self.family(base, "copper_regions", board.copper_regions.keys())?;
        self.family(base, "keepouts", board.keepouts.keys())?;
        self.family(base, "texts", board.texts.keys())?;
        self.family(base, "graphics", board.graphics.keys())?;
        self.family(base, "frames", board.frames.keys())?;
        self.family(base, "tables", board.tables.keys())?;
        self.family(base, "barcodes", board.barcodes.keys())?;
        self.family(base, "dimensions", board.dimensions.keys())?;
        self.family(base, "bodies", board.bodies.keys())?;
        self.family(base, "drills", board.drills.iter().map(|d| &d.id))?;
        if let Some(stackup) = &board.stackup {
            self.family(base, "stackup", stackup.strata.iter().map(|s| &s.id))?;
        }
        self.family(base, "vias", board.vias.keys())?;
        for (id, via) in &board.vias {
            let own = path(path(base, "vias"), id);
            self.check(own.saturating_mul(entries(&via.padstack, &via.drills)))?;
        }
        self.family(base, "zones", board.zones.keys())?;
        for (id, zone) in &board.zones {
            let own = path(path(base, "zones"), id);
            self.check(own.saturating_mul(zone.layers.len() as u64))?;
        }
        self.parts(path(base, "components"), board)
    }

    /// The parts, each with the items of its footprint.
    fn parts(&mut self, base: u64, board: &Board) -> Result<(), BudgetExceeded> {
        let items: BTreeMap<&str, Items> = (board.footprints.iter())
            .map(|(id, footprint)| (id.as_str(), Items::new(footprint)))
            .collect();
        for (id, part) in &board.components {
            let own = path(base, id);
            self.add(own)?;
            self.add(own.saturating_mul(part.models.len() as u64))?;
            self.items(own, part, &items)?;
        }
        Ok(())
    }

    fn items(
        &mut self,
        own: u64,
        part: &Component,
        items: &BTreeMap<&str, Items>,
    ) -> Result<(), BudgetExceeded> {
        let Some(items) = items.get(part.footprint.as_str()) else {
            return Ok(());
        };
        self.add(own.saturating_mul(items.count).saturating_add(items.ids))?;
        self.check(
            own.saturating_mul(items.most)
                .saturating_add(items.most_ids),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_holds_no_slash_and_no_bare_tilde() {
        assert_eq!(path_step("a/b~c"), "a~1b~0c");
        // The tilde first, or the `~1` of a slash would be taken for one of the ID.
        assert_eq!(path_step("~1"), "~01");
        assert_eq!(path_step("net-3V3"), "net-3V3");
    }

    #[test]
    fn a_pad_is_in_its_footprint_and_its_net_in_the_part() {
        let board = board_path("b/1");
        assert_eq!(board, "/boards/b~11");
        assert_eq!(object_path(&board, "nets", "A/B"), "/boards/b~11/nets/A~1B");
        let pad = pad_path(&board, "f~1", "p/2");
        assert_eq!(pad, "/boards/b~11/footprints/f~01/pads/p~12");
        let net = pad_net_path(&board, "c/1", "p/2");
        assert_eq!(net, "/boards/b~11/components/c~11/pad_nets/p~12");
    }
}
