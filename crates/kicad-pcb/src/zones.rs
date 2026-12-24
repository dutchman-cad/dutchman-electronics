//! What a zone and a pad say about filling: the settings a KiCad zone is filled again from.
//!
//! Every token here is in a board of ours that KiCad 10.0.9 saved: `k10-zone-settings` (its
//! README.txt has the numbers) and, for hatched zones, `k10-feature-sweep`. A zone with a token
//! or a word that is not listed stays fixed copper, because filling it again without that setting
//! could open connections.

use std::collections::BTreeMap;

use board_model::{
    Contour, PadConnection, PadZone, Point, PourIslands, PourSettings, PourThermal, Segment,
};

use crate::geom::{inside, pts_contour, Frame};
use crate::sexpr::Node;

/// The most holes of one outline.
const MAX_HOLES: usize = 10_000;
/// The most edge tests that place the holes of one zone in its outline.
const MAX_HOLE_TESTS: usize = 50_000_000;

const UNKNOWN_SETTING: &str = "with a setting that we do not read";
const BAD_NUMBER: &str = "with a setting whose value we cannot use";
const UNSTATED: &str = "that do not state their clearance, minimum width, and thermal relief";
const BAD_OUTLINE: &str = "without one readable outline around all their holes";

/// Everything a zone states, apart from its layers, its net, and its saved fill.
pub(crate) struct Settings {
    pub outline: Contour,
    pub clearance: f64,
    pub min_width: f64,
    pub thermal: PourThermal,
    pub islands: PourIslands,
    /// The higher number is filled first; KiCad leaves out 0.
    pub priority: i32,
    pub more: PourSettings,
}

/// The number of a child that must be there: finite and zero or more.
fn length(node: &Node, key: &str) -> Result<Option<f64>, &'static str> {
    let Some(child) = node.child(key) else {
        return Ok(None);
    };
    child
        .num(0)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(Some)
        .ok_or(BAD_NUMBER)
}

/// Whether every item of a list is one of `heads`, or one of the words `atoms`.
fn only(node: &Node, heads: &[&str], atoms: &[&str]) -> Result<(), &'static str> {
    let known = node.args().iter().all(|item| match item.head() {
        Some(head) => heads.contains(&head),
        None => item.text().is_some_and(|word| atoms.contains(&word)),
    });
    known.then_some(()).ok_or(UNKNOWN_SETTING)
}

/// Whether the text has the form of a UUID: hex digits in groups of 8, 4, 4, 4, and 12.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// A zone's ID. KiCad 5 saved a time stamp of up to eight digits, which KiCad 10 makes the end of
/// an ID (our `k5-board` and `k5-text` with their upgrades). A stamp of zero names nothing.
fn zone_id(text: &str) -> Option<String> {
    if is_uuid(text) {
        return Some(text.into());
    }
    let stamp = (1..=8).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_hexdigit())
        && text.bytes().any(|b| b != b'0');
    stamp.then(|| format!("00000000-0000-0000-0000-{:0>12}", text.to_ascii_lowercase()))
}

/// The settings of a zone, or why it cannot be kept as a zone.
pub(crate) fn settings(zone: &Node) -> Result<Settings, &'static str> {
    only(
        zone,
        &[
            "net",
            "net_name",
            "locked",
            "uuid",
            "tstamp",
            "layer",
            "layers",
            "name",
            "hatch",
            "priority",
            "attr",
            "connect_pads",
            "min_thickness",
            "filled_areas_thickness",
            "fill",
            "polygon",
            "filled_polygon",
        ],
        &["locked"],
    )?;
    let mut more = PourSettings {
        name: zone
            .child("name")
            .and_then(|n| n.str_at(0))
            .map(str::to_string),
        locked: zone.has_flag("locked") || zone.is_yes("locked"),
        ..PourSettings::default()
    };
    let mut priority = 0_i32;
    if let Some(stated) = zone.child("priority") {
        let value = stated
            .num(0)
            .filter(|v| v.fract() == 0.0 && *v >= 0.0 && *v <= f64::from(i32::MAX))
            .ok_or(BAD_NUMBER)?;
        priority = value as i32;
    }
    if let Some(attr) = zone.child("attr") {
        only(attr, &["teardrop"], &[])?;
        if let Some(teardrop) = attr.child("teardrop") {
            only(teardrop, &["type"], &[])?;
            let kind = teardrop.child("type").and_then(|t| t.str_at(0));
            if kind != Some("padvia") {
                return Err(UNKNOWN_SETTING);
            }
            more.own.insert("kicad.teardrop".into(), "padvia".into());
        }
    }
    // Where two zones of one priority overlap, KiCad's refill gives the area by their IDs.
    let id = ["uuid", "tstamp"]
        .iter()
        .find_map(|key| zone.child(key).and_then(|n| n.str_at(0)));
    if let Some(id) = id.and_then(zone_id) {
        more.own.insert("kicad.uuid".into(), id);
    }
    // How the outline is drawn on screen. It changes no copper.
    if let Some(hatch) = zone.child("hatch") {
        if let (Some("edge"), Some(pitch)) =
            (hatch.str_at(0), hatch.num(1).filter(|p| p.is_finite()))
        {
            more.own
                .insert("kicad.hatch_display".into(), format!("edge {pitch}"));
        }
    }
    let connect = zone.child("connect_pads").ok_or(UNSTATED)?;
    only(connect, &["clearance"], &["yes", "no", "thru_hole_only"])?;
    let clearance = length(connect, "clearance")?.ok_or(UNSTATED)?;
    let min_width = length(zone, "min_thickness")?.ok_or(UNSTATED)?;
    if min_width == 0.0 {
        return Err(BAD_NUMBER);
    }
    let fill = zone.child("fill").ok_or(UNSTATED)?;
    only(
        fill,
        &[
            "mode",
            "thermal_gap",
            "thermal_bridge_width",
            "smoothing",
            "radius",
            "island_removal_mode",
            "island_area_min",
            "hatch_thickness",
            "hatch_gap",
            "hatch_orientation",
            "hatch_border_algorithm",
            "hatch_min_hole_area",
        ],
        &["yes"],
    )?;
    more.thermal_gap = length(fill, "thermal_gap")?;
    more.spoke_width = length(fill, "thermal_bridge_width")?.filter(|w| *w > 0.0);
    let thermal = match connect.str_at(0) {
        Some("yes") => PourThermal::Solid,
        Some("no") => PourThermal::Isolated,
        Some("thru_hole_only") => {
            return Err("that relieve only pads with a hole, which we do not carry")
        }
        _ => match (more.thermal_gap, more.spoke_width) {
            (Some(gap), Some(spoke_width)) => PourThermal::Spokes { gap, spoke_width },
            _ => return Err(UNSTATED),
        },
    };
    if let Some(smoothing) = fill.child("smoothing") {
        let kind = smoothing.str_at(0).ok_or(UNKNOWN_SETTING)?;
        if !matches!(kind, "fillet" | "chamfer") {
            return Err(UNKNOWN_SETTING);
        }
        more.own.insert("kicad.smoothing".into(), kind.into());
    }
    if let Some(radius) = length(fill, "radius")? {
        more.own.insert("kicad.radius".into(), radius.to_string());
    }
    let mode = fill.child("island_removal_mode").map(|m| m.num(0));
    let islands = match mode {
        // With no mode, KiCad removes every island.
        None => PourIslands::Remove,
        Some(Some(0.0)) => PourIslands::Remove,
        Some(Some(1.0)) => PourIslands::Keep,
        Some(Some(2.0)) => {
            PourIslands::RemoveSmaller(length(fill, "island_area_min")?.ok_or(BAD_NUMBER)?)
        }
        _ => return Err(UNKNOWN_SETTING),
    };
    match fill.child("mode").map(|m| m.str_at(0)) {
        None => {}
        Some(Some("hatch")) => hatch(fill, &mut more)?,
        _ => return Err(UNKNOWN_SETTING),
    }
    let (outline, holes) = outlines(zone)?;
    more.holes = holes;
    Ok(Settings {
        outline,
        clearance,
        min_width,
        thermal,
        islands,
        priority,
        more,
    })
}

fn hatch(fill: &Node, more: &mut PourSettings) -> Result<(), &'static str> {
    let width = length(fill, "hatch_thickness")?.filter(|v| *v > 0.0);
    let gap = length(fill, "hatch_gap")?.filter(|v| *v > 0.0);
    let angle = fill
        .child("hatch_orientation")
        .and_then(|a| a.num(0))
        .filter(|a| a.is_finite());
    let (Some(width), Some(gap), Some(angle)) = (width, gap, angle) else {
        return Err(BAD_NUMBER);
    };
    // Our writer states a hatch at 0 or 45 degrees.
    if ![0.0, 45.0].contains(&angle.rem_euclid(90.0)) {
        return Err("hatched at another angle than 0 or 45 degrees");
    }
    more.hatch = Some([width, gap, angle]);
    if let Some(algorithm) = fill.child("hatch_border_algorithm") {
        match algorithm.str_at(0) {
            Some("hatch_thickness") => {
                more.own.insert(
                    "kicad.hatch_border_algorithm".into(),
                    "hatch_thickness".into(),
                );
            }
            _ => return Err(UNKNOWN_SETTING),
        }
    }
    if let Some(area) = length(fill, "hatch_min_hole_area")? {
        more.own
            .insert("kicad.hatch_min_hole_area".into(), area.to_string());
    }
    Ok(())
}

/// Where each segment of a contour starts.
fn corners(contour: &Contour) -> Vec<Point> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let (sin, cos) = start_deg.to_radians().sin_cos();
                Point {
                    x: center.x + radius * cos,
                    y: center.y + radius * sin,
                }
            }
        })
        .collect()
}

/// The first `polygon` is the outline, and each one after it is a hole in it.
fn outlines(zone: &Node) -> Result<(Contour, Vec<Contour>), &'static str> {
    let mut contours = Vec::new();
    for polygon in zone.children("polygon") {
        if contours.len() > MAX_HOLES {
            return Err(BAD_OUTLINE);
        }
        let contour = polygon
            .child("pts")
            .and_then(|p| pts_contour(&Frame::IDENTITY, p))
            .filter(|c| !c.segments.is_empty())
            .ok_or(BAD_OUTLINE)?;
        contours.push(contour);
    }
    let mut contours = contours.into_iter();
    let outline = contours.next().ok_or(BAD_OUTLINE)?;
    let holes: Vec<Contour> = contours.collect();
    let around = corners(&outline);
    let mut tests = 0_usize;
    for hole in &holes {
        let points = corners(hole);
        tests = tests.saturating_add(points.len().saturating_mul(around.len()));
        if tests > MAX_HOLE_TESTS || !points.iter().all(|p| inside(&around, *p)) {
            return Err(BAD_OUTLINE);
        }
    }
    Ok((outline, holes))
}

/// What a pad or a footprint says about the zones around it.
pub(crate) fn pad_zone(node: &Node) -> PadZone {
    let number = |key: &str| {
        node.child(key)
            .and_then(|c| c.num(0))
            .filter(|v| v.is_finite())
    };
    let length = |key: &str| number(key).filter(|v| *v >= 0.0);
    PadZone {
        clearance: length("clearance"),
        connection: match number("zone_connect") {
            Some(0.0) => Some(PadConnection::Isolated),
            Some(1.0) => Some(PadConnection::Relief),
            Some(2.0) => Some(PadConnection::Solid),
            Some(3.0) => Some(PadConnection::ReliefThroughHoles),
            // -1, and no token, leave it to the footprint and the zone.
            _ => None,
        },
        thermal_gap: length("thermal_gap"),
        spoke_width: length("thermal_bridge_width").filter(|w| *w > 0.0),
        spoke_angle: number("thermal_bridge_angle"),
    }
}

/// A pad's own settings, and its footprint's clearance and connection where it has none.
pub(crate) fn inherited(pad: PadZone, footprint: PadZone) -> PadZone {
    PadZone {
        clearance: pad.clearance.or(footprint.clearance),
        connection: pad.connection.or(footprint.connection),
        ..pad
    }
}

/// Zones that could not be kept whole, counted by why.
pub(crate) type Left = BTreeMap<&'static str, usize>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_time_stamp_becomes_the_id_that_kicad_10_gives() {
        let long = "50dec2b7-e816-42e6-8a02-6af4a5a03021";
        for (saved, id) in [
            ("5F000001", Some("00000000-0000-0000-0000-00005f000001")),
            ("1", Some("00000000-0000-0000-0000-000000000001")),
            (long, Some(long)),
            ("0", None),
            ("00000000", None),
            ("", None),
            ("5F00000G", None),
            ("5F0000011", None),
        ] {
            assert_eq!(zone_id(saved).as_deref(), id, "{saved}");
        }
    }
}
