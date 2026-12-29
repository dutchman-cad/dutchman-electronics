//! Names everything that differs between two reads of one board, in any order of its objects:
//! what the shared round trip checks compare, and also what they leave out, such as locks, part
//! fields, solder mask settings, zone settings, stack sheets, and drawings on other layers.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use super::neutral_round_trip::{area_and_edge, Target, Trip};
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, LayerKind, MarkedItem, PadPaste, PadShape, Point,
    PourIslands, PourThermal, Segment, TextFont,
};
use dutchman_board_core::Note;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

/// Millimeters, square millimeters, and degrees.
const TOLERANCE: f64 = 0.001;

/// One thing a board says: words that must be the same, and numbers that must be near.
#[derive(Clone, Debug)]
struct Fact {
    words: String,
    numbers: Vec<f64>,
}

impl Fact {
    fn new(what: &str) -> Fact {
        Fact {
            words: what.to_string(),
            numbers: Vec::new(),
        }
    }
    fn word(mut self, value: impl Debug) -> Fact {
        self.words.push_str(&format!(" {value:?}"));
        self
    }
    fn number(mut self, value: f64) -> Fact {
        self.numbers.push(value);
        self
    }
    fn maybe(self, value: Option<f64>) -> Fact {
        match value {
            Some(value) => self.word("given").number(value),
            None => self.word("not given"),
        }
    }
    fn at(self, p: Point) -> Fact {
        self.number(p.x).number(p.y)
    }
    /// A direction, so that 0 and 360 degrees are the same. An error of 0.001 degrees or less
    /// stays within the tolerance.
    fn turn(self, degrees: f64) -> Fact {
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.number(sin.to_degrees()).number(cos.to_degrees())
    }
    /// A line without its direction.
    fn line(self, from: Point, to: Point) -> Fact {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy);
        let slope = if length > 0.0 { dx * dy / length } else { 0.0 };
        self.number((from.x + to.x) / 2.0)
            .number((from.y + to.y) / 2.0)
            .number(dx.abs())
            .number(dy.abs())
            .number(slope)
    }
    /// An arc without its direction: its circle, its middle, and its length.
    fn arc(self, center: Point, radius: f64, start: f64, sweep: f64) -> Fact {
        let whole = sweep.abs() >= 360.0 - 1e-9;
        // The middle of a whole circle depends on where it starts.
        let middle = if whole {
            center
        } else {
            on_circle(center, radius, start + sweep / 2.0)
        };
        self.at(center)
            .number(radius)
            .at(middle)
            .number(radius * sweep.abs().to_radians())
    }
    /// A closed contour in any winding, start, and splitting: its area, the length of its edge,
    /// and the box around it.
    fn contour(self, contour: &Contour) -> Fact {
        // Nothing has no box, and two of them are the same.
        if contour.segments.is_empty() {
            return self.word("nothing");
        }
        let (area, edge) = area_and_edge(contour);
        let mut fact = self.number(area).number(edge);
        for value in extent(contour) {
            fact = fact.number(value);
        }
        fact
    }
    fn contours(self, contours: &[Contour]) -> Fact {
        let mut sorted: Vec<Fact> = contours.iter().map(|c| Fact::new("").contour(c)).collect();
        sorted.sort_by(|a, b| {
            let order = |f: &Fact| f.numbers.iter().map(|n| (n * 100.0).round()).sum::<f64>();
            order(a).total_cmp(&order(b))
        });
        let mut fact = self.word(contours.len());
        for one in sorted {
            fact.numbers.extend(one.numbers);
        }
        fact
    }
    fn shape(self, shape: PadShape, x: f64, y: f64) -> Fact {
        let (word, ratio) = match shape {
            PadShape::Round => ("round", 0.0),
            PadShape::Rectangle => ("rectangle", 0.0),
            PadShape::Oval => ("oval", 0.0),
            PadShape::RoundedRectangle { radius_ratio } => ("rounded", radius_ratio),
        };
        self.word(word).number(ratio).number(x).number(y)
    }
    fn hole(self, hole: Option<Hole>) -> Fact {
        match hole {
            None => self.word("no hole"),
            Some(Hole::Round { diameter }) => self.word("round hole").number(diameter),
            Some(Hole::Square { side, rotation_deg }) => {
                self.word("square hole").number(side).turn(rotation_deg)
            }
            Some(Hole::Slot {
                width,
                length,
                rotation_deg,
            }) => self
                .word("slot")
                .number(width)
                .number(length)
                .turn(2.0 * rotation_deg),
        }
    }
    fn paste(self, paste: Option<&PadPaste>) -> Fact {
        match paste {
            None => self.word("not said"),
            Some(PadPaste::Rule(by)) => self.word("rule").number(*by),
            Some(PadPaste::Own(by)) => self.word("own").number(*by),
            Some(PadPaste::Scaled {
                expansion,
                ratio,
                ruled,
            }) => self
                .word("scaled")
                .word(ruled)
                .number(*expansion)
                .number(*ratio),
            Some(PadPaste::Off) => self.word("no paste"),
        }
    }
    fn near(&self, other: &Fact) -> bool {
        self.words == other.words
            && self.numbers.len() == other.numbers.len()
            && self
                .numbers
                .iter()
                .zip(&other.numbers)
                .all(|(a, b)| (a - b).abs() <= TOLERANCE)
    }
}

fn on_circle(center: Point, radius: f64, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

/// Left, bottom, right, and top of a contour, arcs included.
pub fn extent(contour: &Contour) -> [f64; 4] {
    let mut points = Vec::new();
    for segment in &contour.segments {
        match segment {
            Segment::Line { from, to } => points.extend([*from, *to]),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap();
                points.push(on_circle(*center, *radius, *start_deg));
                points.push(on_circle(*center, *radius, start_deg + sweep));
                for quarter in [0.0, 90.0, 180.0, 270.0] {
                    let along = ((quarter - start_deg) * sweep.signum()).rem_euclid(360.0);
                    if along <= sweep.abs() {
                        points.push(on_circle(*center, *radius, quarter));
                    }
                }
            }
        }
    }
    points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)],
    )
}

/// The place of a copper layer in the stack from the top, or what another layer is for. A target
/// has names of its own for the layers, so only a layer without a kind goes by its name.
pub fn layer_name(board: &Board, layer: usize) -> String {
    let on = &board.layers[layer];
    if !matches!(on.kind, LayerKind::Copper | LayerKind::Plane) {
        return if on.kind == LayerKind::Other {
            format!("{} {:?}", on.name, on.side)
        } else {
            format!("{:?} {:?}", on.kind, on.side)
        };
    }
    let Some(own) = on.position else {
        return if board.is_all_copper(layer) {
            "all copper".into()
        } else {
            format!("copper {} {:?}", on.name, on.side)
        };
    };
    let above = board
        .layers
        .iter()
        .filter(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
        .filter_map(|l| l.position)
        .filter(|p| p.depth < own.depth)
        .count();
    format!("copper {above}")
}

/// The designator of each part. A designator names one part of a written file, and a note names
/// each later part that loses it, so only the first part of a name has it here.
fn part_names(board: &Board) -> Vec<&str> {
    let mut used = BTreeSet::new();
    let own = board.components.iter().map(|part| part.designator.as_str());
    own.map(|name| if used.insert(name) { name } else { "" })
        .collect()
}

fn stroke_segments(contour: &Contour) -> impl Iterator<Item = Fact> + '_ {
    contour.segments.iter().map(|s| match s {
        Segment::Line { from, to } => Fact::new("line").line(*from, *to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => Fact::new("arc").arc(*center, *radius, *start_deg, s.sweep_deg().unwrap()),
    })
}

/// Everything a board says, by what it is about.
fn facts(board: &Board) -> BTreeMap<&'static str, Vec<Fact>> {
    let mut all: BTreeMap<&'static str, Vec<Fact>> = BTreeMap::new();
    let mut say = |what: &'static str, fact: Fact| {
        all.entry(what).or_default().push(fact);
    };
    let layer = |i: usize| layer_name(board, i);
    let names = part_names(board);
    let part_name = |part: Option<usize>| {
        let name = part.and_then(|i| names.get(i).copied());
        name.unwrap_or_default().to_string()
    };

    say("name", Fact::new("").word(&board.name));
    say("thickness", Fact::new("").maybe(board.thickness));
    say("outline", Fact::new("edge").contour(&board.outline.outer));
    for cutout in &board.outline.cutouts {
        say("outline", Fact::new("cutout").contour(cutout));
    }
    say("outline width", Fact::new("").maybe(board.outline_width));
    for widths in &board.outline_segment_widths {
        let sum = widths.iter().sum();
        say(
            "outline width",
            Fact::new("each").word(widths.len()).number(sum),
        );
    }
    for (i, l) in board.layers.iter().enumerate() {
        if let Some(position) = l.position {
            let fact = Fact::new("").word(layer(i)).word(l.side);
            let fact = fact.number(position.depth).number(position.thickness);
            say("copper layers", fact);
        }
    }
    say("layer names", Fact::new("").word(&board.shown_names));
    for sheet in &board.strata {
        let on = sheet.layer.map(layer);
        // That a copper sheet is of copper is no news, and the writers leave it out.
        let own = sheet.material.as_deref();
        let own = own.filter(|m| on.is_none() || !m.eq_ignore_ascii_case("copper"));
        let fact = Fact::new("")
            .word(sheet.kind)
            .word(on)
            .word(own)
            .word(&sheet.dielectric_type)
            .word(&sheet.finish)
            .word(&sheet.color)
            .word(sheet.locked)
            .maybe(sheet.dielectric_constant)
            .maybe(sheet.loss_tangent)
            .number(sheet.thickness);
        say("stack sheets", fact);
    }
    say("fabrication", Fact::new("").word(&board.fabrication));
    let mut look = board.appearance.clone();
    look.line_styles.clear();
    say("look", Fact::new("").word(&look));
    say(
        "board mask margin",
        Fact::new("").maybe(board.solder_mask_expansion),
    );
    say("nets stated", Fact::new("").word(board.nets_stated));

    for (i, item) in board.copper.iter().enumerate() {
        let part = board.marks.part_copper.get(&i).copied();
        let part = part_name(part);
        match item {
            CopperItem::Track {
                layer: on,
                from,
                to,
                width,
                net,
            } => say(
                "tracks",
                Fact::new("line")
                    .word(layer(*on))
                    .word(net)
                    .word(&part)
                    .line(*from, *to)
                    .number(*width),
            ),
            CopperItem::TrackArc {
                layer: on,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            } => {
                let sweep = (end_deg - start_deg).rem_euclid(360.0);
                let sweep = if sweep < 1e-9 { 360.0 } else { sweep };
                say(
                    "tracks",
                    Fact::new("arc")
                        .word(layer(*on))
                        .word(net)
                        .word(&part)
                        .arc(*center, *radius, *start_deg, sweep)
                        .number(*width),
                );
            }
            CopperItem::Via {
                protection,
                net,
                at,
                diameter,
                drill,
                tented,
                mask_expansion,
                layers,
            } => {
                let span = layers.map(|(a, z)| (layer(a), layer(z)));
                say(
                    "vias",
                    Fact::new("")
                        .word(span)
                        .word(net)
                        .at(*at)
                        .number(*diameter)
                        .number(*drill),
                );
                if !protection.is_unknown() {
                    say("via protection", Fact::new("").at(*at).word(protection));
                }
                say(
                    "via mask",
                    Fact::new("")
                        .at(*at)
                        .word(tented)
                        .maybe(mask_expansion[0])
                        .maybe(mask_expansion[1]),
                );
                for (on, ring) in board.via_rings.get(&i).into_iter().flatten() {
                    say(
                        "via rings",
                        Fact::new("").at(*at).word(layer(*on)).number(*ring),
                    );
                }
            }
            CopperItem::Pad {
                number,
                net,
                inner,
                layer: on,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                hole,
                plated,
                owner,
                tented,
                mask_expansion,
            } => {
                let mut fact = Fact::new("plain")
                    .word(number)
                    .word(net)
                    .word(owner)
                    .word(layer(*on))
                    .word(plated)
                    .at(*at)
                    .turn(2.0 * rotation_deg)
                    .shape(*shape, *size_x, *size_y)
                    .hole(*hole);
                if let Some((shape, x, y)) = bottom {
                    fact = fact.word("behind").shape(*shape, *x, *y);
                }
                for (on, shapes) in inner {
                    fact = fact.word(layer(*on)).contours(shapes);
                }
                say("pads", fact);
                pad_settings(board, i, *at, *tented, *mask_expansion, &mut say);
            }
            CopperItem::PolygonPad {
                number,
                net,
                inner,
                layer: on,
                at,
                shapes,
                bottom,
                hole,
                plated,
                owner,
                tented,
                mask_expansion,
            } => {
                let mut fact = Fact::new("drawn")
                    .word(number)
                    .word(net)
                    .word(owner)
                    .word(layer(*on))
                    .word(plated)
                    .at(*at)
                    .contours(shapes)
                    .hole(*hole);
                if let Some(shapes) = bottom {
                    fact = fact.word("behind").contours(shapes);
                }
                for (on, shapes) in inner {
                    fact = fact.word(layer(*on)).contours(shapes);
                }
                say("pads", fact);
                pad_settings(board, i, *at, *tented, *mask_expansion, &mut say);
            }
            CopperItem::Region {
                layer: on,
                contour,
                holes,
                net,
            } => say(
                "copper areas",
                Fact::new("")
                    .word(layer(*on))
                    .word(net)
                    .word(&part)
                    .contour(contour)
                    .contours(holes),
            ),
        }
    }

    for (i, opening) in board.mask_openings.iter().enumerate() {
        let part = board.marks.part_mask_openings.get(&i).copied();
        say(
            "mask openings",
            Fact::new("")
                .word(opening.side)
                .word(part_name(part))
                .contour(&opening.contour)
                .contours(&opening.holes),
        );
    }
    for (i, graphic) in board.graphics.iter().enumerate() {
        let style = board.appearance.line_styles.get(&i);
        let part = part_name(board.marks.part_graphics.get(&i).copied());
        let end = |fact: Fact, on: usize, owner: &Option<String>| {
            fact.word(layer(on))
                .word(owner.as_deref().unwrap_or_default())
                .word(&part)
                .word(style)
        };
        match graphic {
            Graphic::Path {
                layer: on,
                contour,
                width,
                owner,
            } => {
                for fact in stroke_segments(contour) {
                    say("drawings", end(fact, *on, owner).number(*width));
                }
            }
            Graphic::Area {
                layer: on,
                contour,
                holes,
                owner,
            } => {
                let fact = Fact::new("area").contour(contour).contours(holes);
                say("drawings", end(fact, *on, owner));
            }
            Graphic::Line {
                layer: on,
                from,
                to,
                width,
                owner,
            } => {
                let fact = Fact::new("line").line(*from, *to);
                say("drawings", end(fact, *on, owner).number(*width));
            }
            Graphic::Arc {
                layer: on,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner,
            } => {
                let sweep = (end_deg - start_deg).rem_euclid(360.0);
                let sweep = if sweep < 1e-9 { 360.0 } else { sweep };
                let fact = Fact::new("arc").arc(*center, *radius, *start_deg, sweep);
                say("drawings", end(fact, *on, owner).number(*width));
            }
        }
    }
    for text in &board.texts {
        let fact = Fact::new("")
            .word(&text.content)
            .word(layer(text.layer))
            .word(part_name(text.component))
            .word(text.mirrored)
            .word(text.anchor)
            .word(text.knockout)
            .at(text.at)
            .turn(text.rotation_deg)
            .number(text.height)
            .maybe(text.width)
            .maybe(text.line_pitch)
            .maybe(text.wrap_width)
            .maybe(text.knockout_margin);
        let fact = match &text.font {
            TextFont::Stroke { width, font } => fact.word(font).number(*width),
            font => fact.word(font),
        };
        say("texts", fact);
    }

    for (i, part) in board.components.iter().enumerate() {
        let named = || Fact::new("").word(part_name(Some(i))).at(part.at);
        say(
            "parts",
            named()
                .word(&part.footprint)
                .word(&part.comment)
                .word(part.side)
                .word(part.fitted)
                .maybe(part.height)
                .turn(part.rotation_deg),
        );
        // A field without a value says nothing, and Circuit JSON has no place for it.
        for (name, value) in part.properties.iter().filter(|(_, v)| !v.is_empty()) {
            say("part fields", named().word(name).word(value));
        }
        for model in &part.models {
            say("part models", named().word(&model.name));
        }
        if let Some(marks) = board.marks.parts.get(&i) {
            say("part marks", named().word(marks));
        }
    }
    say(
        "part models",
        Fact::new("free").word(board.free_models.len()),
    );
    for variant in &board.variants {
        say("variants", Fact::new("").word(variant));
    }

    for area in &board.keepouts {
        let mut on: Vec<_> = area.layers.iter().map(|l| layer(*l)).collect();
        on.sort();
        let asks = [area.tracks, area.vias, area.pads, area.pours, area.parts];
        let fact = Fact::new("").word(on).word(asks);
        say(
            "keepouts",
            fact.contour(&area.contour).contours(&area.holes),
        );
    }
    for (i, pour) in board.pours.iter().enumerate() {
        let on: Vec<_> = pour.layers.iter().map(|l| layer(*l)).collect();
        let named = |what: &str| {
            Fact::new(what)
                .word(&on)
                .word(&pour.net)
                .contour(&pour.outline)
        };
        say("zones", named("").word(pour.fill));
        if let Some(clearance) = pour.clearance {
            say("zone clearances", named("").number(clearance));
        }
        if let Some(width) = pour.min_width {
            say("zone widths", named("").number(width));
        }
        say(
            "zone fills",
            named("").word(pour.copper.len()).word(pour.priority),
        );
        let joins = match pour.thermal {
            Some(PourThermal::Relief {
                gap,
                spoke_width,
                spoke_count,
                spoke_angle,
            }) => named("relief")
                .word(spoke_count)
                .maybe(spoke_angle)
                .number(gap)
                .number(spoke_width),
            Some(PourThermal::Spokes { gap, spoke_width }) => {
                named("spokes").number(gap).number(spoke_width)
            }
            other => named("").word(other),
        };
        say("zone settings", joins);
        let islands = match pour.islands {
            Some(PourIslands::RemoveSmaller(area)) => named("small islands").number(area),
            other => named("islands").word(other),
        };
        say("zone settings", islands);
        if let Some(own) = board.zone_settings.pours.get(&i) {
            let hatch = own.hatch;
            say(
                "zone settings",
                named("own")
                    .word(&own.name)
                    .word(own.locked)
                    .word(&own.own)
                    .contours(&own.holes)
                    .maybe(own.thermal_gap)
                    .maybe(own.spoke_width)
                    .maybe(hatch.map(|h| h[0]))
                    .maybe(hatch.map(|h| h[1]))
                    .maybe(hatch.map(|h| h[2])),
            );
        }
    }
    for dimension in &board.dimensions {
        let mut same = dimension.clone();
        // What points into the lists of the board, and what is compared as a number.
        same.graphics.clear();
        same.text = None;
        same.layer = 0;
        let ends = [same.from, same.to];
        (same.from, same.to) = (Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 0.0 });
        let height = std::mem::take(&mut same.height);
        say(
            "dimensions",
            Fact::new("")
                .word(layer(dimension.layer))
                .word(&same)
                .word(dimension.graphics.len())
                .word(dimension.text.is_some())
                .at(ends[0])
                .at(ends[1])
                .number(height),
        );
    }

    let kind = |item: &MarkedItem| match *item {
        MarkedItem::Part(i) => format!("part {}", part_name(Some(i))),
        MarkedItem::Copper(i) => match board.copper.get(i) {
            Some(CopperItem::Via { .. }) => "via".into(),
            Some(CopperItem::Region { .. }) => "copper area".into(),
            Some(CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }) => "pad".into(),
            _ => "track".into(),
        },
        MarkedItem::Graphic(_) => "drawing".into(),
        MarkedItem::Text(_) => "text".into(),
        MarkedItem::MaskOpening(_) => "mask opening".into(),
        MarkedItem::Pour(_) => "zone".into(),
        MarkedItem::Keepout(_) => "keepout".into(),
        MarkedItem::Group(_) => "group".into(),
    };
    for item in &board.marks.locked {
        // Every read holds a zone's lock with the zone, where it is compared. Only a read for a
        // design has a list of locks.
        if !matches!(item, MarkedItem::Pour(_)) {
            say("locks", Fact::new("").word(kind(item)));
        }
    }
    for group in &board.marks.groups {
        let mut members: Vec<String> = group.members.iter().map(kind).collect();
        members.sort();
        let fact = Fact::new("").word(&group.name).word(group.locked);
        say("groups", fact.word(members));
    }

    for rule in &board.design_rules {
        say("design rules", Fact::new("").word(rule));
    }
    for class in &board.net_classes {
        say("classes", Fact::new("nets").word(class));
    }
    for pair in &board.differential_pairs {
        say("classes", Fact::new("pair").word(pair));
    }
    for class in &board.part_classes {
        let mut parts: Vec<_> = class.parts.iter().map(|p| part_name(Some(*p))).collect();
        parts.sort();
        say("classes", Fact::new("parts").word(&class.name).word(parts));
    }
    all
}

/// What a board says about one pad beside its copper.
fn pad_settings(
    board: &Board,
    i: usize,
    at: Point,
    tented: [Option<bool>; 2],
    expansion: [Option<f64>; 2],
    say: &mut impl FnMut(&'static str, Fact),
) {
    let named = || Fact::new("").at(at);
    say(
        "pad mask",
        named()
            .word(tented)
            .word(board.footprint_mask.contains(&i))
            .maybe(expansion[0])
            .maybe(expansion[1]),
    );
    let own = board.pad_paste.get(&i);
    let holes = board.hole_paste.get(&i);
    let face = |f: usize| holes.and_then(|h| h[f].as_ref());
    say(
        "pad paste",
        named()
            .word(board.footprint_paste.contains(&i))
            .paste(own)
            .paste(face(0))
            .paste(face(1)),
    );
    if let Some(zone) = board.zone_settings.pads.get(&i) {
        say(
            "pad zone settings",
            named()
                .word(zone.connection)
                .maybe(zone.clearance)
                .maybe(zone.thermal_gap)
                .maybe(zone.spoke_width)
                .maybe(zone.spoke_angle),
        );
    }
}

/// Where the notes about one kind of fact point: how a path starts, and what it also contains.
fn places(what: &str) -> &'static [(&'static str, &'static str)] {
    const STACK: &[(&str, &str)] = &[
        ("/boards/board/stackup", ""),
        ("/strata", ""),
        ("/stack", ""),
    ];
    const COMPONENTS: &str = "/boards/board/components/";
    match what {
        "name" => &[("/boards/board/name", ""), ("/name", "")],
        "thickness" | "stack sheets" | "fabrication" => STACK,
        "outline" | "outline width" => &[("/boards/board/boundary", ""), ("/outline", "")],
        "copper layers" | "layer names" => &[("/boards/board/layers", ""), ("/layers", "")],
        "look" => &[("/boards/board/appearance", ""), ("/appearance", "")],
        "tracks" => &[
            ("/boards/board/routes/", ""),
            ("/boards/board/graphics/", ""),
            ("/copper/", ""),
        ],
        "vias" => &[("/boards/board/vias/", "")],
        "via protection" => &[
            ("/copper/", "/protection"),
            ("/boards/board/vias/", "/protection"),
        ],
        "via mask" => &[
            ("/boards/board/vias/", "/padstack/"),
            ("/boards/board/graphics/mask-opening-", ""),
        ],
        "via rings" => &[("/boards/board/vias/", "/padstack")],
        "pads" => &[(COMPONENTS, "/pads/"), ("/copper/", "")],
        "board mask margin" => &[("/solder_mask_expansion", "")],
        "pad mask" => &[(COMPONENTS, "/padstack"), ("/solder_mask_expansion", "")],
        "pad paste" => &[
            (COMPONENTS, "/padstack"),
            (COMPONENTS, "/paste"),
            ("/pad_paste", ""),
        ],
        "pad zone settings" => &[(COMPONENTS, "/padstack")],
        "copper areas" => &[
            ("/boards/board/copper_regions/", ""),
            ("/boards/board/zones/", "/fill"),
            ("/copper/", ""),
        ],
        "mask openings" => &[("/boards/board/graphics/mask-opening-", "")],
        "drawings" => &[("/boards/board/graphics/", ""), ("/graphics/", "")],
        "texts" => &[("/boards/board/texts/", ""), ("/texts/", "")],
        "parts" | "part marks" => &[(COMPONENTS, ""), ("/components/", "")],
        "part fields" => &[(COMPONENTS, "/properties"), ("/components/", "/properties")],
        "part models" => &[
            (COMPONENTS, ""),
            ("/components/", ""),
            ("/resources", ""),
            ("/free_models", ""),
        ],
        "variants" => &[("/boards/board/variants", "")],
        "keepouts" => &[("/boards/board/keepouts", ""), ("/keepouts", "")],
        "zones" => &[("/boards/board/zones/", ""), ("/pours", "")],
        "zone clearances" => &[("/boards/board/zones/", "/clearance"), ("/pours", "")],
        "zone widths" => &[("/boards/board/zones/", "/min_width"), ("/pours", "")],
        "zone fills" => &[
            ("/boards/board/zones/", "/fill"),
            ("/boards/board/zones/", "/priority"),
            ("/pours", ""),
        ],
        "zone settings" => &[("/boards/board/zones/", ""), ("/pours", "")],
        "dimensions" => &[
            ("/dimensions", ""),
            ("/extensions/board_neutral.dimensions", ""),
        ],
        "locks" => &[("/boards/board/", "/locked"), ("/marks", "")],
        "groups" => &[("/boards/board/groups", ""), ("/marks", "")],
        "design rules" => &[
            ("/design_rules", ""),
            ("/boards/board/rules", ""),
            ("/extensions/board_neutral.source_rules", ""),
        ],
        "classes" => &[
            ("/boards/board/netclasses", ""),
            ("/boards/board/groups", ""),
            ("/boards/board/differential_pairs", ""),
            ("/part_classes/", ""),
        ],
        _ => &[],
    }
}

/// Whether a path is that of one whole object of the board, such as `/boards/board/zones/pour-0`.
fn is_an_object(path: &str) -> bool {
    path.starts_with("/boards/board/") && path.split('/').count() == 5
}

fn explained(what: &str, notes: &[Note]) -> bool {
    let of_a_part = matches!(what, "parts" | "part marks" | "part models");
    notes.iter().any(|note| {
        // An object that is left out takes all that it says with it, and so does a zone that is
        // only copper now.
        let gone = note.code == "target.feature_dropped";
        note.field_paths.iter().any(|path| {
            // What a note says of a pad does not explain its part.
            if of_a_part && path.contains("/pads/") {
                return false;
            }
            places(what).iter().any(|(start, inside)| {
                let whole = is_an_object(path) && (gone || start.contains("/zones/"));
                path.starts_with(start) && (path.contains(inside) || whole)
            })
        })
    })
}

/// What differs between two reads of one board without a note about it. `only` limits the
/// comparison to some kinds of facts; an empty list takes all of them.
pub fn unexplained(from: &Board, to: &Board, notes: &[Note], only: &[&str]) -> Vec<String> {
    let (from, mut to) = (facts(from), facts(to));
    let mut found = Vec::new();
    let mut compare = |what: &str, wanted: Vec<Fact>, mut left: Vec<Fact>| {
        if !only.is_empty() && !only.contains(&what) {
            return;
        }
        let gone: Vec<Fact> = wanted
            .into_iter()
            .filter(|fact| match left.iter().position(|b| fact.near(b)) {
                Some(i) => {
                    left.swap_remove(i);
                    false
                }
                None => true,
            })
            .collect();
        if (gone.is_empty() && left.is_empty()) || explained(what, notes) {
            return;
        }
        let some = |facts: &[Fact]| facts.iter().take(3).cloned().collect::<Vec<_>>();
        found.push(format!(
            "{what}: {} gone, such as {:?}; {} new, such as {:?}",
            gone.len(),
            some(&gone),
            left.len(),
            some(&left)
        ));
    };
    for (what, wanted) in from {
        let left = to.remove(what).unwrap_or_default();
        compare(what, wanted, left);
    }
    for (what, left) in to {
        compare(what, Vec::new(), left);
    }
    found
}

/// What the shared checks do not compare, and every target either holds or names.
const BESIDE_THE_SHARED_CHECKS: [&str; 13] = [
    "part fields",
    "stack sheets",
    "via protection",
    "via rings",
    "zones",
    "zone clearances",
    "zone widths",
    "design rules",
    "classes",
    "dimensions",
    "locks",
    "groups",
    "keepouts",
];

/// The board with its part fields under the names that a target gives them, which is no loss:
/// Circuit JSON has one name for the manufacturer part number, and KiCad has its own spelling of
/// the data sheet and the description.
pub fn with_the_names_of(board: &Board, target: Target) -> Board {
    let mut board = board.clone();
    for part in &mut board.components {
        let fields = &mut part.properties;
        let renamed: Vec<(String, &str)> = match target {
            Target::Circuit => {
                let own = "manufacturer_part_number";
                let stated = [own, "MANUFACTURER_PART_NUMBER", "MPN"]
                    .into_iter()
                    .find(|name| fields.get(*name).is_some_and(|value| !value.is_empty()));
                let renamed = stated.map(|name| (name.to_string(), own));
                renamed.into_iter().collect()
            }
            Target::Kicad => ["Datasheet", "Description"]
                .into_iter()
                .filter(|own| !fields.contains_key(*own))
                .filter_map(|own| {
                    let name = fields.keys().find(|name| name.eq_ignore_ascii_case(own))?;
                    Some((name.clone(), own))
                })
                .collect(),
        };
        for (name, own) in renamed {
            if let Some(value) = fields.remove(&name) {
                fields.insert(own.to_string(), value);
            }
        }
    }
    board
}

/// Checks what the shared checks leave out: the part fields, stack sheets, zones, rules, and the
/// others of the list above came back, or a note names what did not.
pub fn check_the_rest(there: &Trip) {
    let mut kinds = BESIDE_THE_SHARED_CHECKS.to_vec();
    // The KiCad reader names no path when it says that a dimension is now only lines and a text.
    if there.dimensions_are_drawings {
        kinds.retain(|kind| *kind != "dimensions");
    }
    let source = with_the_names_of(&there.source, there.target());
    let found = unexplained(&source, &there.reread().board, &there.notes, &kinds);
    assert!(found.is_empty(), "{}: {found:#?}", there.label);
}

/// Checks that a board that comes back from Circuit JSON goes on to KiCad with every object, and
/// one that comes back from KiCad says the same when KiCad gets it again.
pub fn check_the_next_trip(there: &Trip) {
    match there.target() {
        Target::Circuit => there.onward(Target::Kicad).check(),
        Target::Kicad => {
            there.onward(Target::Circuit).check();
            written_a_second_time(there);
        }
    }
}

/// A KiCad board, with the board's own mask margin on each open via that has none of its own:
/// that is the opening KiCad gives it, so a via that states the same margin says nothing else.
fn with_the_mask_of_open_vias(mut board: Board) -> Board {
    let margin = board.solder_mask_expansion.unwrap_or(0.0);
    for item in &mut board.copper {
        if let CopperItem::Via {
            tented,
            mask_expansion,
            ..
        } = item
        {
            for (covered, own) in tented.iter().zip(mask_expansion) {
                if *covered == Some(false) {
                    own.get_or_insert(margin);
                }
            }
        }
    }
    board
}

/// Reads the KiCad board of a trip as the `convert` command does, writes it a second time, and
/// checks that the second board says the same as the first, or that a note names what differs.
pub fn written_a_second_time(first: &Trip) -> Trip {
    let second = first.onward(Target::Kicad);
    second.check();
    let found = unexplained(
        &with_the_mask_of_open_vias(first.reread().board),
        &with_the_mask_of_open_vias(second.reread().board),
        &second.notes,
        &[],
    );
    assert!(found.is_empty(), "{}: {found:#?}", second.label);
    second
}
