//! Stop rules observed in the pinned public boards, not a CAM rule evaluator.
use super::*;
use copper::Attrs;
pub(super) struct Rules {
    limit: Option<f64>,
    /// How far a paste opening extends beyond its pad, when the cream frame rules decide it.
    paste: Option<f64>,
}
impl Rules {
    pub(super) fn new(a: &Attrs, out: &mut ReadOutcome) -> Self {
        let length = |k: &str| a.get(k).and_then(|v| copper::rule_length(v).ok());
        let frame = a.get("mvStopFrame").and_then(|v| num(v).ok());
        let lo = length("mlMinStopFrame");
        let hi = length("mlMaxStopFrame");
        match (frame, lo, hi) {
            (Some(r), Some(lo), Some(hi)) if r >= 0.0 && lo >= 0.0 && hi == lo && hi <= 10.0 => {
                out.board.solder_mask_expansion = Some(lo);
                note(&mut out.notes, Severity::Info, "1 stop-frame rule assumption: equal saved minimum and maximum decide the expansion; the multiplier's reference dimension is unmeasured");
            }
            _ => note(&mut out.notes, Severity::Dropped, "1 unavailable or unmeasured stop-frame rule: missing, negative, oversized, or unequal bounds; no expansion invented"),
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
        // Our test boards show no other frame, so its size and sign are not known.
        let paste = (length("mlMinCreamFrame") == Some(0.0)
            && length("mlMaxCreamFrame") == Some(0.0))
        .then_some(0.0);
        Self { limit, paste }
    }
    pub(super) fn paste(&self) -> Option<f64> {
        self.paste
    }
    pub(super) fn via(&self, drill: f64) -> Option<bool> {
        self.limit.map(|limit| drill <= limit)
    }
}
