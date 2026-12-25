//! Filling, capping, plugging, and covering of a via.
//!
//! The words, their values, and their order are those that KiCad 10.0.8 and 10.0.9 saved in our CC0
//! boards `k10-via-fill` and `k10-via-protection`. A side that says nothing is `none`: KiCad 10.0.9
//! loaded `(covering (front yes))` and saved `(covering (front yes) (back none))`. It took a
//! property with no known side, or a `none` for a whole property, back out of the file.
//!
//! A via that leaves a property out follows the board's own setting. We write none of those, and
//! KiCad 10.0.9 then took `no` for all four, so nothing unknown turns into a yes.
use dutchman_board_model::{Via, ViaFill, ViaSides};

fn word(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "yes",
        Some(false) => "no",
        None => "none",
    }
}

fn whole(name: &str, value: Option<bool>) -> String {
    match value {
        Some(_) => format!(" ({name} {})", word(value)),
        None => String::new(),
    }
}

fn sides(name: &str, sides: ViaSides) -> String {
    if sides.is_unknown() {
        return String::new();
    }
    let (front, back) = (word(sides.top), word(sides.bottom));
    format!(" ({name} (front {front}) (back {back}))")
}

/// The tokens of what is known, each with a space before it. They follow `tenting`. The one word of
/// the via's `fill` counts where the property itself says nothing.
pub(super) fn tokens(via: &Via) -> String {
    let own = &via.protection;
    let named = |fill: ViaFill| (via.fill == Some(fill)).then_some(true);
    [
        whole("capping", own.capped.or(named(ViaFill::Capped))),
        sides("covering", own.covered),
        sides("plugging", own.plugged),
        whole("filling", own.filled.or(named(ViaFill::Filled))),
    ]
    .concat()
}

/// Whether the via's `fill` says that it is plugged and nothing says from which side, which KiCad
/// asks for.
pub(super) fn plugged_somewhere(via: &Via) -> bool {
    let sides = via.protection.plugged;
    via.fill == Some(ViaFill::Plugged) && sides.top != Some(true) && sides.bottom != Some(true)
}
