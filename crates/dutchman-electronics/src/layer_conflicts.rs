//! Shared Gerber roles in the `layers` reply. A listing reports conflicts before a board can
//! be read, and reports the effective roles when a mapping is supplied.

use board_model::{DrawnAs, LayerListing, Side};
use std::collections::BTreeMap;

pub const HINT: &str = "Choose which file keeps each shared role with --layer FILE=ROLE or --layer-map FILE, and give the other file a different role or none.";

/// File names sharing a role that the Gerber board reader requires to be unique. Drills and
/// left-out drawings may share their roles without a conflict.
pub fn shared_roles(format: &str, listed: &[LayerListing]) -> BTreeMap<String, String> {
    if format != "gerber_x2" {
        return BTreeMap::new();
    }
    let mut roles = BTreeMap::<String, (String, usize)>::new();
    let side = |side| match side {
        Side::Top => "top",
        Side::Bottom => "bottom",
    };
    let label = |row: &LayerListing| match row.drawn_as {
        DrawnAs::Copper(Some(1)) => Some("top copper".into()),
        DrawnAs::Copper(Some(n)) => Some(format!("copper layer L{n}")),
        DrawnAs::Mask(s) => Some(format!("{} solder mask", side(s))),
        DrawnAs::Silkscreen(Some(s)) => Some(format!("{} silkscreen", side(s))),
        DrawnAs::Outline => Some("outline".into()),
        _ => None,
    };
    for row in listed {
        if let Some(label) = label(row) {
            let (_, count) = roles.entry(row.drawn_as.name()).or_insert((label, 0));
            *count = count.saturating_add(1);
        }
    }
    listed
        .iter()
        .filter_map(|row| {
            let (label, count) = roles.get(&row.drawn_as.name())?;
            (*count > 1).then(|| (row.name.clone(), label.clone()))
        })
        .collect()
}
