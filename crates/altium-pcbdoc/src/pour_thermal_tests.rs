#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::thermal_of;
use board_model::{DesignRule, PourThermal};

#[test]
fn only_the_measured_relief_angle_is_read() {
    for (value, expected) in [
        (Some("90 Angle"), Some(90.0)),
        (Some("45 Angle"), None),
        (Some("90"), None),
        (Some("90 Angle "), None),
        (None, None),
    ] {
        let mut rule = DesignRule {
            fields: [
                ("CONNECTSTYLE", "Relief"),
                ("AIRGAPWIDTH", "10mil"),
                ("RELIEFCONDUCTORWIDTH", "10mil"),
                ("RELIEFENTRIES", "4"),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
            ..DesignRule::default()
        };
        if let Some(value) = value {
            rule.fields
                .insert("POLYGONRELIEFANGLE".into(), value.into());
        }
        assert_eq!(
            thermal_of(&rule),
            Some(PourThermal::Relief {
                gap: 0.254,
                spoke_width: 0.254,
                spoke_count: 4,
                spoke_angle: expected,
            }),
            "{value:?}",
        );
    }
}
