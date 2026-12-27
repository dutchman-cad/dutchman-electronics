//! Facts about the parts that the [`Board`](crate::Board) model does not hold and that say how a
//! circuit works: the names of pins, the names a part's library gives it, and the supply nets.
//! A reader gives them on request; nothing in them is drawn.

use std::collections::{BTreeMap, BTreeSet};

/// The most parts that facts are kept for.
pub const MAX_FACT_PARTS: usize = 100_000;
/// The most pins of one part that facts are kept for.
pub const MAX_FACT_PINS: usize = 512;
/// The most fields of one part that facts are kept for.
pub const MAX_FACT_FIELDS: usize = 16;
/// The longest name kept, in bytes; a longer one is left out.
pub const MAX_FACT_BYTES: usize = 256;

/// One pin of a part, as a file names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinFact {
    /// The pin's name, such as "A" or "DIN"; empty when the file gives none.
    pub name: String,
    /// The file's word for the pin's electrical type; empty when it gives none.
    pub kind: String,
}

/// What a file says about one part beyond the board model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartFacts {
    /// The names of the part's library, symbol, and device.
    pub names: Vec<String>,
    /// Symbol names confirmed by the schematic, separate from library and device names.
    pub symbols: BTreeSet<String>,
    /// The part's value, when this file is not the board itself.
    pub value: Option<String>,
    /// The part's package or footprint, when this file is not the board itself.
    pub package: Option<String>,
    /// The values of fields that say a color.
    pub colors: Vec<String>,
    /// The fields that speak of detents or pulses, by name, when this file is not the board itself.
    pub fields: BTreeMap<String, String>,
    /// The pins, by pad number.
    pub pins: BTreeMap<String, PinFact>,
}

/// What a file says about the circuit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CircuitFacts {
    /// By reference. A reference that several parts have keeps the facts of the first.
    pub parts: BTreeMap<String, PartFacts>,
    /// Nets that the file marks as supplies.
    pub supplies: BTreeSet<String>,
    /// Whether the file states how thick the board is. A reader may assume a thickness else.
    pub thickness_stated: bool,
    /// What was left out.
    pub notes: Vec<crate::Note>,
}
