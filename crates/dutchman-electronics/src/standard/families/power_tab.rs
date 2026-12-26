//! Typical three-lead D2PAK layout, in the same frame as the other tab packages.
use super::{Part, Place, StdPad};

pub(super) fn check_layout(
    part: &Part<'_>,
    place: Place,
    tab: &StdPad,
    leads: &[(f64, f64, f64)],
) -> Option<()> {
    let (u, v) = place.seen(tab.x, tab.y);
    if !part.is_flat()
        || part.pads.len() != 4
        || !(4.0..=14.).contains(&tab.w)
        || !(4.0..=14.).contains(&tab.h)
        || u.abs() > 1.0
        || !(5.0..=12.0).contains(&v)
    {
        return None;
    }
    for nominal in [-2.54, 0., 2.54] {
        leads
            .iter()
            .find(|(x, _, w)| (x - nominal).abs() < 0.2 && (0.3..=2.3).contains(w))?;
    }
    Some(())
}
