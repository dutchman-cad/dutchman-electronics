//! Stop and cream rules observed in published boards, not a CAM rule evaluator.
use super::*;
use copper::Attrs;
/// A frame that grows with a pad: `mvStopFrame`, `mlMinStopFrame`, and `mlMaxStopFrame`, or the
/// same three of the cream frame.
#[derive(Clone, Copy)]
struct Frame {
    ratio: f64,
    min: f64,
    max: f64,
}
/// The mask growth of one pad or via, per side, in mm.
pub(super) struct Growth {
    pub(super) by: f64,
    /// Smaller than the largest stop frame, which is the board's rule.
    pub(super) below_max: bool,
}
/// The paste opening of one surface pad.
pub(super) struct Paste {
    /// How far the opening extends beyond the pad's edge: not above zero.
    pub(super) expansion: f64,
    /// Smaller than the largest cream frame, which is the board's rule.
    pub(super) below_max: bool,
    /// The smallest cream frame decides it, which no board that we measured shows.
    pub(super) by_min: bool,
}
pub(super) struct Rules {
    limit: Option<f64>,
    /// The stop frame when its smallest and largest size differ, so that each pad has its own.
    frame: Option<Frame>,
    /// The cream frame, which a paste opening lies inside its pad by.
    cream: Option<Frame>,
}
impl Rules {
    pub(super) fn new(a: &Attrs, out: &mut ReadOutcome) -> Self {
        let length = |k: &str| a.get(k).and_then(|v| copper::rule_length(v).ok());
        let frame = a.get("mvStopFrame").and_then(|v| num(v).ok());
        let lo = length("mlMinStopFrame");
        let hi = length("mlMaxStopFrame");
        let mut own = None;
        match (frame, lo, hi) {
            (Some(r), Some(lo), Some(hi)) if r >= 0.0 && lo >= 0.0 && hi == lo && hi <= 10.0 => {
                out.board.solder_mask_expansion = Some(lo);
                note(&mut out.notes, Severity::Info, "1 stop-frame rule assumption: equal saved minimum and maximum decide the expansion; the multiplier's reference dimension is unmeasured");
            }
            // The largest size is the board's rule: large pads and drilled pads get it.
            (Some(ratio), Some(min), Some(max))
                if ratio >= 0.0 && min >= 0.0 && min < max && max <= 10.0 =>
            {
                out.board.solder_mask_expansion = Some(max);
                own = Some(Frame { ratio, min, max });
            }
            _ => note(&mut out.notes, Severity::Dropped, "1 unavailable or invalid stop-frame rule: missing, negative, oversized, or with a minimum above the maximum; no expansion invented"),
        }
        let limit = length("mlViaStopLimit").filter(|v| *v >= 0.0 && *v <= 100_000.0);
        if limit.is_none() {
            note(
                &mut out.notes,
                Severity::Dropped,
                "1 missing or invalid via-stop limit; via tenting unknown",
            );
        }
        // A minimum and a maximum of zero give no frame, whatever `mvCreamFrame` multiplies.
        let cream = match (
            a.get("mvCreamFrame").and_then(|v| num(v).ok()),
            length("mlMinCreamFrame"),
            length("mlMaxCreamFrame"),
        ) {
            (_, Some(0.0), Some(0.0)) => Some(Frame {
                ratio: 0.0,
                min: 0.0,
                max: 0.0,
            }),
            (Some(ratio), Some(min), Some(max))
                if ratio >= 0.0 && min >= 0.0 && min <= max && max <= 10.0 =>
            {
                Some(Frame { ratio, min, max })
            }
            _ => None,
        };
        Self {
            limit,
            frame: own,
            cream,
        }
    }
    /// How far the mask opens past each edge of a pad whose smaller side is `side`, when that
    /// is not the same for every pad. For a drilled pad or a via, `side` is its ring's diameter.
    pub(super) fn growth(&self, side: f64) -> Option<Growth> {
        self.frame.map(|Frame { ratio, min, max }| {
            // `min < max`, both finite, so `clamp` cannot panic.
            let by = (ratio * side).clamp(min, max);
            Growth {
                by,
                below_max: by < max,
            }
        })
    }
    /// Whether the board's expansion is the largest of several sizes, not the only one.
    pub(super) fn varies(&self) -> bool {
        self.frame.is_some()
    }
    /// The paste opening of a surface pad whose smaller side is `side`, the same on all its
    /// edges. `None` when the board's cream frame rules do not say.
    pub(super) fn paste(&self, side: f64) -> Option<Paste> {
        self.cream.map(|Frame { ratio, min, max }| {
            let wanted = ratio * side;
            // `min <= max`, both finite, so `clamp` cannot panic.
            let by = wanted.clamp(min, max);
            Paste {
                // Not `-by`, which would make a frame of zero a negative zero.
                expansion: 0.0 - by,
                below_max: by < max,
                by_min: wanted < min,
            }
        })
    }
    pub(super) fn via(&self, drill: f64) -> Option<bool> {
        self.limit.map(|limit| drill <= limit)
    }
}
