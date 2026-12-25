//! Parts of the drawing that are no parts to solder: test points, fiducials, solder jumpers, net
//! ties, mounting holes, and printed marks. They get no body.

use super::Part;

/// Why a part gets no body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bare {
    /// Its name says that it is a mark, a test point, a hole, or a joint of solder.
    Named,
    /// Its footprint has one pad or none, so we find no body in its pads, and its name does not
    /// tell what it is.
    FewPads,
}

/// Names that say it.
const NAMES: [&str; 19] = [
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
    "test-point",
    "test_point",
    "testpoint",
    "wave-hole",
    "wave_hole",
    "oshw",
];

/// Whether the name says it: "tp", "tp_via", "tpx3", or one of the names above. The names above
/// are looked for `anywhere`, or else at the start alone: a connector with "MountingHoles" in
/// its name is still a connector.
fn names_bare(name: &str, anywhere: bool) -> bool {
    let point = name.strip_prefix("tp").is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with(['_', '-'])
            || rest
                .strip_prefix('x')
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    });
    point
        || NAMES.iter().any(|n| {
            if anywhere {
                name.contains(n)
            } else {
                name.starts_with(n)
            }
        })
}

/// Whether the pads and the name say that this is a joint of solder.
fn joint(part: &Part<'_>, anywhere: bool) -> bool {
    let name = part.footprint.as_str();
    // "jumper2-0402_nc", "pad-jumper-3", and "jump_3way": flat pads with nothing on them.
    let flat = part.pads.iter().all(|p| !p.through);
    let jumper = name.starts_with("jumper")
        || name.starts_with("pad-jumper")
        || name.starts_with("jump_")
        || (anywhere && name.contains("jumper"));
    if flat && jumper {
        return true;
    }
    // "sj", "sj_2s-no", "sj_3_connected": pads that a drop of solder joins. A jumper with pins
    // has holes in all of its pads.
    let sj = name.strip_prefix("sj").is_some_and(|rest| {
        rest.is_empty() || rest.starts_with(['_', '-']) || rest.starts_with(char::is_numeric)
    });
    sj && !part.pads.iter().all(|p| p.through)
}

/// Whether the name alone says it, when we cannot tell which pads are the part's.
pub(in super::super) fn is_named_bare(part: &Part<'_>) -> bool {
    names_bare(&part.footprint, false)
}

/// Why the part gets no body, `None` when it gets one. With two or more pads the names count at
/// the start of the footprint's name alone.
pub(in super::super) fn bare(part: &Part<'_>) -> Option<Bare> {
    let few = part.pads.len() <= 1;
    // A part without a pad says nothing with its pads, so they say nothing against a joint.
    let joined = !part.pads.is_empty() && joint(part, few);
    if names_bare(&part.footprint, few) || joined {
        Some(Bare::Named)
    } else {
        few.then_some(Bare::FewPads)
    }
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
        let why = |footprint: &str, pads: &[StdPad]| {
            bare(&Part {
                letters: String::new(),
                footprint: footprint.into(),
                led: crate::standard::names_led(footprint),
                pads,
                drawn: None,
            })
        };
        let named = |name: &str, pads: &[StdPad]| why(name, pads) == Some(Bare::Named);
        for name in [
            "sj",
            "sj_2s-no",
            "sj2w",
            "solderjumper-2_p1.3mm_open",
            "nettie-2_smd_pad0.5mm",
            "jumper2-0402_nc",
            "jump_3way - small",
        ] {
            assert!(named(name, &flat), "{name}");
        }
        assert!(named("mountinghole_4.3mm_m4_pad_via", &holes));
        assert!(named("tpx3", &holes) && named("tp_via", &holes));
        for name in ["sja1000", "d_sma", "r_0603", "tps62", "tpd4e"] {
            assert_eq!(why(name, &flat), None, "{name}");
        }
        assert!(why("sj_2pin", &holes).is_none() && why("jumper2", &holes).is_none());
        // With two or more pads a name counts at its start alone.
        for name in [
            "dsub-9_female_horizontal_p2.77x2.84mm_mountingholesoffset4.94mm",
            "usb_c_with_testpoint",
            "conn_logo",
        ] {
            assert_eq!(why(name, &holes), None, "{name}");
        }
        // With one pad or none it counts anywhere, and the other names tell nothing.
        for pads in [&flat[..1], &holes[..1], &flat[..0]] {
            assert!(named("pad_mountinghole", pads) && named("testpoint_loop", pads));
            for name in ["anything", "heatsink_38mm", "pinheader_1x01"] {
                assert_eq!(why(name, pads), Some(Bare::FewPads), "{name}");
            }
        }
    }
}
