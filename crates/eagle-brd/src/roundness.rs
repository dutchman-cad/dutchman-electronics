//! The corner radius of surface pads. "Rounded corners of surface pads" in
//! docs/eagle/format-notes.md gives the rule, its evidence, and what stays unproven.
use super::*;
use copper::Attrs;

/// `srRoundness`, `srMinRoundness`, and `srMaxRoundness`.
pub(super) struct Rule {
    share: f64,
    min: f64,
    max: f64,
}

/// What a pad's corners rest on that we have not measured.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Assumed {
    No,
    /// `srMinRoundness` decides the radius.
    Minimum,
    /// The pad's own roundness is below the board's.
    OwnBelow,
}

impl Rule {
    pub(super) fn new(a: &Attrs, out: &mut ReadOutcome) -> Self {
        let none = Rule {
            share: 0.0,
            min: 0.0,
            max: 0.0,
        };
        let Some(share) = a.get("srRoundness") else {
            return none;
        };
        let length = |k: &str| {
            a.get(k)
                .and_then(|v| copper::rule_length(v).ok())
                .filter(|v| *v >= 0.0)
        };
        match (
            num(share).ok().filter(|v| (0.0..=1.0).contains(v)),
            length("srMinRoundness"),
            length("srMaxRoundness"),
        ) {
            (Some(0.0), _, _) => none,
            (Some(share), Some(min), Some(max)) => Rule { share, min, max },
            _ => {
                note(&mut out.notes, Severity::Warning, "1 unavailable or invalid roundness rule: srRoundness, srMinRoundness, or srMaxRoundness; surface pads without a roundness of their own have sharp corners");
                none
            }
        }
    }

    /// The corner radius of a surface pad as a part of its smaller side, `side`, which is above
    /// zero. `own` is the pad's `roundness` in percent, from 0 to 100.
    pub(super) fn ratio(&self, own: f64, side: f64) -> (f64, Assumed) {
        let wanted = self.share * side / 2.0;
        // `max` before `min`, so that a minimum above the maximum cannot panic.
        let radius = wanted.min(self.max).max(self.min).min(side / 2.0);
        let board = if self.share > 0.0 { radius / side } else { 0.0 };
        let by_minimum = self.share > 0.0 && radius > wanted.min(self.max);
        let own = own / 200.0;
        if own > 0.0 {
            let below = own < board;
            (
                own,
                if below {
                    Assumed::OwnBelow
                } else {
                    Assumed::No
                },
            )
        } else if by_minimum {
            (board, Assumed::Minimum)
        } else {
            (board, Assumed::No)
        }
    }
}
