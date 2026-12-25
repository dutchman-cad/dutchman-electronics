//! Parts of the drawing that are no parts to solder: test points, fiducials, solder jumpers, net
//! ties, mounting holes, and printed marks. They get no body.

use super::Part;

/// Names that say it, whatever the pads are.
const NAMES: [&str; 17] = [
    "barcode",
    "fiducial",
    "logo",
    "mount-hole",
    "mounting-hole",
    "mountinghole",
    "mounting_hole",
    "net-tie",
    "net_tie",
    "nettie",
    "solder_jumper",
    "solderjumper",
    "test point",
    "testpoint",
    "wave-hole",
    "wave_hole",
    "oshw",
];

/// Whether the name alone says it: one of the names above, or "tp", "tp_via", and "tpx3".
pub(in super::super) fn is_named_bare(part: &Part<'_>) -> bool {
    let name = part.footprint.as_str();
    let point = name.strip_prefix("tp").is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with(['_', '-'])
            || rest
                .strip_prefix('x')
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    });
    point || NAMES.iter().any(|n| name.contains(n))
}

/// Whether nobody can solder a part here: the footprint has no pad or a single one, or its name
/// says that it is a mark, a hole, or a joint of solder.
pub(in super::super) fn is_bare(part: &Part<'_>) -> bool {
    if part.pads.len() <= 1 {
        return true;
    }
    if is_named_bare(part) {
        return true;
    }
    let name = part.footprint.as_str();
    // "jumper2-0402_nc", "pad-jumper-3", and "jump_3way": flat pads with nothing on them.
    let flat = part.pads.iter().all(|p| !p.through);
    if flat && (name.contains("jumper") || name.starts_with("jump_")) {
        return true;
    }
    // "sj", "sj_2s-no", "sj_3_connected": pads that a drop of solder joins. A jumper with pins
    // has holes in all of its pads.
    let jumper = name.strip_prefix("sj").is_some_and(|rest| {
        rest.is_empty() || rest.starts_with(['_', '-']) || rest.starts_with(char::is_numeric)
    });
    jumper && !part.pads.iter().all(|p| p.through)
}

#[cfg(test)]
mod tests {
    use super::super::super::StdPad;
    use super::*;

    #[test]
    fn marks_and_joints_are_told_from_parts() {
        let pad = |x: f64, through: bool| StdPad {
            x,
            y: 0.0,
            w: 0.6,
            h: 1.3,
            through,
            drill: if through { 1.0 } else { 0.0 },
        };
        let flat = [pad(-0.5, false), pad(0.5, false)];
        let holes = [pad(-1.27, true), pad(1.27, true)];
        let bare = |footprint: &str, pads: &[StdPad]| {
            is_bare(&Part {
                letters: String::new(),
                footprint: footprint.into(),
                pads,
                drawn: None,
            })
        };
        for name in [
            "sj",
            "sj_2s-no",
            "sj2w",
            "solderjumper-2_p1.3mm_open",
            "nettie-2_smd_pad0.5mm",
            "jumper2-0402_nc",
            "jump_3way - small",
        ] {
            assert!(bare(name, &flat), "{name}");
        }
        assert!(bare("anything", &flat[..1]) && bare("anything", &[]));
        assert!(bare("mountinghole_4.3mm_m4_pad_via", &holes));
        assert!(bare("tpx3", &holes) && bare("tp_via", &holes));
        for name in ["sja1000", "d_sma", "r_0603", "tps62", "tpd4e"] {
            assert!(!bare(name, &flat), "{name}");
        }
        assert!(!bare("sj_2pin", &holes) && !bare("jumper2", &holes));
    }
}
