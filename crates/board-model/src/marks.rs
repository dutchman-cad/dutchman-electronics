//! What a design says about its parts and objects beyond their shape: assembly marks, net ties,
//! locks, and editor groups. Only a read that keeps a design gives them.

use std::collections::{BTreeMap, BTreeSet};

use crate::Note;

/// The marks of a board. It is empty when the source states none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// By index into [`crate::Board::components`].
    pub parts: BTreeMap<usize, PartMarks>,
    /// The locked objects.
    pub locked: BTreeSet<MarkedItem>,
    /// The editor's groups, in the source's order. An object is in at most one, and groups do
    /// not form a cycle.
    pub groups: Vec<ItemGroup>,
    /// The copper shapes that a part's footprint draws: the index into
    /// [`crate::Board::copper`], and the part's index.
    pub part_copper: BTreeMap<usize, usize>,
    /// The solder mask openings that a part's footprint draws: the index into
    /// [`crate::Board::mask_openings`], and the part's index.
    pub part_mask_openings: BTreeMap<usize, usize>,
    /// The drawings on copper that a part's footprint draws and that name no owner themselves:
    /// the index into [`crate::Board::graphics`], and the part's index.
    pub part_graphics: BTreeMap<usize, usize>,
    /// The messages of the read's notes that hold only for an output that keeps no marks.
    pub read_notes: BTreeSet<String>,
    /// What is still lost by an output that keeps marks.
    pub kept_notes: Vec<Note>,
}

/// The marks of one part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartMarks {
    /// The part is not in the bill of materials.
    pub exclude_from_bom: bool,
    /// The part is not in the position (pick-and-place) files.
    pub exclude_from_position_files: bool,
    /// The part is on the board only: no schematic symbol stands for it.
    pub board_only: bool,
    /// The design check accepts that the part has no courtyard.
    pub allow_missing_courtyard: bool,
    /// The design check accepts mask openings of this part that bridge two nets.
    pub allow_solder_mask_bridges: bool,
    /// Each entry is the numbers of pads that the part joins on purpose, although their nets
    /// differ.
    pub net_tie_pad_groups: Vec<Vec<String>>,
}

/// One object of a board, by its place in the board's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkedItem {
    /// [`crate::Board::components`].
    Part(usize),
    /// [`crate::Board::copper`].
    Copper(usize),
    /// [`crate::Board::graphics`].
    Graphic(usize),
    /// [`crate::Board::texts`].
    Text(usize),
    /// [`crate::Board::mask_openings`].
    MaskOpening(usize),
    /// [`crate::Board::pours`].
    Pour(usize),
    /// [`crate::Board::keepouts`].
    Keepout(usize),
    /// [`Marks::groups`].
    Group(usize),
}

/// Objects that the editor selects together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemGroup {
    pub name: String,
    pub locked: bool,
    pub members: BTreeSet<MarkedItem>,
}
