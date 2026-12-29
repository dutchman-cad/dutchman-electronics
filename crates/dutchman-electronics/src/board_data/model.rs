//! The `dutchman.board-data/1` file: what a board says about its parts beyond their shape.
//! docs/board-data.md explains every field, and schemas/dutchman.board-data-1.schema.json is
//! its JSON Schema.
//!
//! Anything that the files do not prove is `None` here, and `null` or `"unknown"` in the file.

use std::collections::{BTreeMap, BTreeSet};

use board_model::Side;
use serde_json::{json, Map, Value};

/// The `schema` string of the file.
pub const SCHEMA: &str = "dutchman.board-data/1";
/// The file's name in a package folder.
pub const FILE: &str = "board-data.json";

/// The color of one channel of an LED.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LedColor {
    Red,
    Orange,
    Amber,
    Yellow,
    Green,
    Blue,
    Purple,
    Pink,
    White,
}

impl LedColor {
    /// The color's name in the file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Amber => "amber",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::White => "white",
        }
    }

    /// The color we draw a lit LED of this color with: our own choice, not a measurement of any
    /// part.
    pub fn lit(self) -> &'static str {
        match self {
            Self::Red => "#ff2a1a",
            Self::Orange => "#ff7a00",
            Self::Amber => "#ffae00",
            Self::Yellow => "#ffd800",
            Self::Green => "#20ff40",
            Self::Blue => "#2060ff",
            Self::Purple => "#9020ff",
            Self::Pink => "#ff40a0",
            Self::White => "#ffffff",
        }
    }
}

/// Where we found the evidence for an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Schematic,
    PartsList,
    PartsTable,
    Layout,
}

impl Source {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Schematic => "schematic",
            Self::Layout => "layout",
            Self::PartsList => "parts list",
            Self::PartsTable => "parts table",
        }
    }
}

/// What level of its net lights a channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LitWhen {
    Low,
    High,
    Always,
    #[default]
    Unknown,
}

impl LitWhen {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::High => "high",
            Self::Always => "always",
            Self::Unknown => "unknown",
        }
    }
}

/// One light of an LED: a plain LED has one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channel {
    /// `None` is "unknown".
    pub color: Option<LedColor>,
    /// The net whose level lights it.
    pub net: Option<String>,
    /// The supply net.
    pub rail: Option<String>,
    pub lit_when: LitWhen,
    pub series_ohm: Option<f64>,
    /// The parts between the LED and the net, by reference.
    pub through: Vec<String>,
    pub color_from: Option<Source>,
    pub circuit_from: Option<Source>,
    pub series_from: Option<Source>,
}

/// The place of an addressable LED in its data chain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    pub data_in_net: Option<String>,
    pub data_out_net: Option<String>,
    /// From 1; `None` when the chain has no start.
    pub index: Option<u32>,
}

/// One LED of the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Led {
    /// The body's name in the design; `None` when the design has no body for it.
    pub body: Option<String>,
    pub reference: String,
    /// The name printed beside it.
    pub label: Option<String>,
    /// A key of [`BoardData::led_types`].
    pub led_type: String,
    /// The center of the lens top.
    pub at: Option<[f64; 3]>,
    pub rotation_deg: f64,
    pub side: Side,
    pub protocol: Option<&'static str>,
    pub chain: Option<Chain>,
    /// Never empty.
    pub channels: Vec<Channel>,
}

/// Whether the lens scatters the light, when a file says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lens {
    Clear,
    Diffused,
    #[default]
    Unknown,
}

impl Lens {
    fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Diffused => "diffused",
            Self::Unknown => "unknown",
        }
    }
}

/// What LEDs of one kind look like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LedType {
    pub package: String,
    pub lens: Lens,
    /// The unlit body's color (`#rrggbb`) and opacity; `None` when we do not know the body's
    /// look.
    pub off: Option<(String, f64)>,
    /// The channel colors that have a lit look.
    pub on: BTreeSet<LedColor>,
}

/// Optional sections kept together so LED-only files keep their original bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    pub test_points: Vec<Value>,
    pub buttons: Vec<Value>,
    pub jumpers: Vec<Value>,
}

impl Controls {
    pub(super) fn is_empty(&self) -> bool {
        self.test_points.is_empty() && self.buttons.is_empty() && self.jumpers.is_empty()
    }
}

/// Encoders, switches, relays, and buzzers. We write the four lists together when the board has
/// such a part, so that other boards keep their bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knobs {
    pub encoders: Vec<Value>,
    /// Slide, toggle, DIP, and rotary switches; push buttons are in [`Controls`].
    pub switches: Vec<Value>,
    pub relays: Vec<Value>,
    pub buzzers: Vec<Value>,
    /// Whether the board has such a part, also when we have to leave it out.
    pub seen: bool,
    /// Only switches were looked for, so the file has no other of the lists.
    pub only_switches: bool,
}

impl Knobs {
    fn lists(&self) -> [(&'static str, &Vec<Value>); 4] {
        [
            ("encoders", &self.encoders),
            ("switches", &self.switches),
            ("relays", &self.relays),
            ("buzzers", &self.buzzers),
        ]
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.seen
    }
}

/// Displays, motors, and haptics, written together only when a part is found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Devices {
    pub displays: Vec<Value>,
    pub motors: Vec<Value>,
    pub haptics: Vec<Value>,
    pub seen: bool,
}

impl Devices {
    pub(super) fn is_empty(&self) -> bool {
        !self.seen
    }
}

/// The whole file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardData {
    pub board: String,
    /// The input format's id.
    pub format: String,
    /// The names of the files that were read.
    pub files: Vec<String>,
    pub led_types: BTreeMap<String, LedType>,
    pub leds: Vec<Led>,
    /// `None` when we do not look for connectors in the board's format.
    pub connectors: Option<Vec<super::Connector>>,
    pub controls: Controls,
    pub knobs: Knobs,
    pub devices: Devices,
    /// `None` without a module map, and in a format in which we do not look for sockets.
    pub modules: Option<super::Modules>,
    /// Where heat sinks sit; `None` when no table asks for them.
    pub surfaces: Option<Vec<Value>>,
}

/// A coordinate, rounded to a millionth of a millimeter, without a negative zero.
pub(super) fn number(value: f64) -> Value {
    let rounded = (value * 1e6).round() / 1e6;
    json!(if rounded == 0.0 { 0.0 } else { rounded })
}

pub(super) fn channel(c: &Channel) -> Value {
    json!({
        "color": c.color.map_or("unknown", LedColor::name),
        "net": c.net,
        "rail": c.rail,
        "lit_when": c.lit_when.name(),
        "series_ohm": c.series_ohm,
        "through": c.through,
        "from": {
            "color": c.color_from.map(Source::name),
            "circuit": c.circuit_from.map(Source::name),
            "series_ohm": c.series_from.map(Source::name),
        },
    })
}

fn led(l: &Led) -> Value {
    json!({
        "body": l.body,
        "ref": l.reference,
        "label": l.label,
        "type": l.led_type,
        "at": l.at.map(|at| at.map(number)),
        "rotation_deg": number(l.rotation_deg),
        "side": match l.side { Side::Top => "top", Side::Bottom => "bottom" },
        "protocol": l.protocol,
        "chain": l.chain.as_ref().map(|c| json!({
            "data_in_net": c.data_in_net,
            "data_out_net": c.data_out_net,
            "index": c.index,
        })),
        "channels": l.channels.iter().map(channel).collect::<Vec<_>>(),
    })
}

fn led_type(t: &LedType) -> Value {
    let on: Map<String, Value> =
        t.on.iter()
            .map(|c| {
                (
                    c.name().to_string(),
                    json!({"color": c.lit(), "strength": 1}),
                )
            })
            .collect();
    json!({
        "package": t.package,
        "lens": t.lens.name(),
        "off": t.off.as_ref().map(|(color, opacity)| json!({"color": color, "opacity": opacity})),
        "on": on,
    })
}

impl BoardData {
    /// The file's JSON.
    pub fn to_json(&self) -> Value {
        let types: Map<String, Value> = self
            .led_types
            .iter()
            .map(|(name, t)| (name.clone(), led_type(t)))
            .collect();
        let mut data = json!({
            "schema": SCHEMA,
            "board": self.board,
            "units": "mm",
            "source": {"format": self.format, "files": self.files},
            "led_types": types,
            "leds": self.leds.iter().map(led).collect::<Vec<_>>(),
        });
        if let (Some(fields), Some(connectors)) = (data.as_object_mut(), &self.connectors) {
            let list: Vec<_> = connectors.iter().map(super::Connector::to_json).collect();
            fields.insert("connectors".into(), json!(list));
        }
        if let Some(fields) = data.as_object_mut().filter(|_| !self.controls.is_empty()) {
            fields.insert("test_points".into(), json!(self.controls.test_points));
            fields.insert("buttons".into(), json!(self.controls.buttons));
            fields.insert("jumpers".into(), json!(self.controls.jumpers));
        }
        if let Some(fields) = data.as_object_mut().filter(|_| !self.knobs.is_empty()) {
            let lists = self.knobs.lists().into_iter();
            for (name, list) in
                lists.filter(|(name, _)| !self.knobs.only_switches || *name == "switches")
            {
                fields.insert(name.into(), json!(list));
            }
        }
        if let Some(fields) = data.as_object_mut().filter(|_| !self.devices.is_empty()) {
            fields.insert("displays".into(), json!(self.devices.displays));
            fields.insert("motors".into(), json!(self.devices.motors));
            fields.insert("haptics".into(), json!(self.devices.haptics));
        }
        if let (Some(fields), Some(modules)) = (data.as_object_mut(), &self.modules) {
            modules.write(fields);
        }
        if let (Some(fields), Some(surfaces)) = (data.as_object_mut(), &self.surfaces) {
            fields.insert("surfaces".into(), json!(surfaces));
        }
        data
    }
}
