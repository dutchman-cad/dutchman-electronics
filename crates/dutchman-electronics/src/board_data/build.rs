//! Fills [`BoardData`] from a board that was read.

mod controls;
mod devices;
mod knobs;
mod surfaces;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use board_model::circuit::{CircuitFacts, PartFacts};
use board_model::{
    english_list, Board, Conjunction, CopperItem, EmbeddedModel, LayerKind, Placement, Severity,
    Text,
};

use super::detect::{self, Colors, Words};
use super::evidence::Evidence;
use super::formats::{self, looks_beyond_leds};
use super::lens;
use super::nets::{self, Graph, Kind, Node, Role, Walk};
use super::pads as pads_once;
use super::pins::{self, Light, Pad, PadNames};
use super::{BoardData, Chain, Channel, Led, LedColor, LedType, LitWhen, Source};
use crate::heatsink_map::{self, HeatsinkMap};
use crate::model_format::AcceptModels;
use crate::package::Bodies;
use crate::standard::{names_led, Recognizer, Standard};

/// The most LEDs the file lists.
const MAX_LEDS: usize = 10_000;
/// The most references that one note names.
const MAX_NOTED: usize = 20;
/// The most distinct pads of one part that are looked at.
const MAX_PADS: usize = 512;

/// What the file is made from.
pub(crate) struct Request<'a> {
    pub board: &'a Board,
    pub embedded: &'a [EmbeddedModel],
    /// The input format's id.
    pub format: &'a str,
    pub name: &'a str,
    /// The board file and its bytes.
    pub path: &'a Path,
    pub bytes: &'a [u8],
    pub bodies: (Bodies, AcceptModels),
    /// The z of the faces that top and bottom parts stand on; `None` when the board's thickness
    /// is not known.
    pub planes: Option<[f64; 2]>,
    /// The LED light colors that the parts table states.
    pub lights: &'a [crate::model_map_light::Request],
    /// The user's table of sockets and plugs.
    pub modules: Option<&'a crate::module_map::ModuleMap>,
    /// The person's own table of the chips that take a heat sink.
    pub heatsinks: Option<&'a HeatsinkMap>,
}

/// The file's content and what to tell the reader of the package about it.
pub(crate) struct Built {
    pub data: BoardData,
    pub notes: Vec<String>,
}

/// Notes about parts, each reason once with the parts it is true of.
#[derive(Default)]
pub(super) struct Notes(BTreeMap<String, Vec<String>>);

impl Notes {
    pub(super) fn add(&mut self, why: &str, reference: &str) {
        let parts = self.0.entry(why.to_string()).or_default();
        if parts.last().is_none_or(|last| last != reference) {
            parts.push(reference.to_string());
        }
    }

    fn lines(self) -> Vec<String> {
        self.0
            .into_iter()
            .map(|(why, parts)| {
                let more = parts.len().saturating_sub(MAX_NOTED);
                let mut named: Vec<String> = parts.into_iter().take(MAX_NOTED).collect();
                if more > 0 {
                    named.push(format!("{more} more"));
                }
                let named: Vec<&str> = named.iter().map(String::as_str).collect();
                format!(
                    "Board data: {why}: {}",
                    english_list(&named, Conjunction::And)
                )
            })
            .collect()
    }
}

/// A part's pads: each number with its net, `None` when pads of one number differ.
type Pads = BTreeMap<String, Option<String>>;

fn pads_by_part<'a>(copper: impl Iterator<Item = &'a CopperItem>) -> BTreeMap<&'a str, Pads> {
    let mut parts: BTreeMap<&str, Pads> = BTreeMap::new();
    for item in copper {
        let (owner, number, net) = match item {
            CopperItem::Pad {
                owner, number, net, ..
            }
            | CopperItem::PolygonPad {
                owner, number, net, ..
            } => (owner, number, net),
            _ => continue,
        };
        let (Some(owner), Some(number)) = (owner.as_deref(), number.as_deref()) else {
            continue;
        };
        if number.is_empty() {
            continue;
        }
        let pads = parts.entry(owner).or_default();
        if let Some(known) = pads.get_mut(number) {
            if known != net {
                *known = None;
            }
        } else if pads.len() < MAX_PADS {
            pads.insert(number.to_string(), net.clone());
        }
    }
    parts
}

/// The facts of the board file and of its schematic.
#[derive(Default)]
pub(super) struct Facts {
    pub(super) evidence: Evidence,
    pub(super) layout: CircuitFacts,
    pub(super) schematic: CircuitFacts,
    /// The names of the files that were read.
    files: Vec<String>,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn layout_facts(request: &Request<'_>) -> Result<CircuitFacts, String> {
    let (format, bytes) = (request.format, request.bytes);
    #[cfg(feature = "kicad")]
    if format == "kicad_pcb" {
        return kicad_pcb::circuit_facts(bytes).map_err(|e| e.to_string());
    }
    #[cfg(feature = "eagle")]
    if format == "eagle_brd" {
        return eagle_brd::circuit_facts(bytes).map_err(|e| e.to_string());
    }
    let _ = bytes;
    Ok(CircuitFacts {
        thickness_stated: formats::states_thickness(format, request.board),
        ..CircuitFacts::default()
    })
}

/// The schematic of the board: the file of the same name beside it.
fn schematic_path(request: &Request<'_>) -> Option<PathBuf> {
    let ending = match request.format {
        "eagle_brd" => "sch",
        "kicad_pcb" => "kicad_sch",
        _ => return None,
    };
    let path = request.path.with_extension(ending);
    path.is_file().then_some(path)
}

/// The facts of the schematic, and the names of the files that were read.
fn schematic_facts(format: &str, path: &Path) -> Result<(CircuitFacts, Vec<String>), String> {
    #[cfg(feature = "kicad")]
    if format == "kicad_pcb" {
        return super::kicad::read(path);
    }
    #[cfg(feature = "eagle")]
    if format == "eagle_brd" {
        let bytes = crate::package::read_file(path)?;
        let facts = eagle_brd::schematic_facts(&bytes).map_err(|e| e.to_string())?;
        return Ok((facts, vec![file_name(path)]));
    }
    let _ = (format, path);
    Ok((CircuitFacts::default(), Vec::new()))
}

fn facts(request: &Request<'_>, notes: &mut Vec<String>) -> Facts {
    let mut out = Facts {
        files: vec![file_name(request.path)],
        evidence: Evidence::for_format(request.format),
        ..Facts::default()
    };
    match layout_facts(request) {
        Ok(found) => out.layout = found,
        Err(why) => notes.push(format!(
            "Board data: the board's pin and library names are not read ({why})"
        )),
    }
    if let Some(path) = schematic_path(request) {
        match schematic_facts(request.format, &path) {
            Ok((mut found, files)) => {
                // A part whose package differs is not the part on the board.
                let mut changed = Vec::new();
                for part in &request.board.components {
                    let package = found
                        .parts
                        .get(&part.designator)
                        .and_then(|p| p.package.as_deref());
                    if package.is_some_and(|p| p != part.footprint) {
                        found.parts.remove(&part.designator);
                        changed.push(part.designator.as_str());
                    }
                }
                if !changed.is_empty() {
                    notes.push(format!(
                        "Board data: {} parts of the schematic have another package than on the \
                         board, so the schematic is not used for them",
                        changed.len()
                    ));
                }
                // The schematic's own remarks: the first few that say something was lost.
                let lost = found.notes.iter().filter(|n| n.severity != Severity::Info);
                let more = lost.clone().count().saturating_sub(MAX_NOTED);
                notes.extend(
                    lost.take(MAX_NOTED)
                        .map(|n| format!("Board data: schematic: {}", n.message)),
                );
                if more > 0 {
                    notes.push(format!("Board data: schematic: {more} more notes"));
                }
                out.files.extend(files);
                out.schematic = found;
            }
            Err(why) => notes.push(format!(
                "Board data: the schematic beside the board is not read ({why})"
            )),
        }
    }
    out
}

/// The two facts of one part, layout first.
fn part_facts<'a>(facts: &'a Facts, reference: &str) -> [(Option<&'a PartFacts>, Source); 2] {
    [
        (facts.layout.parts.get(reference), Source::Layout),
        (facts.schematic.parts.get(reference), Source::Schematic),
    ]
}

fn words<'a>(part: &'a Placement, facts: &'a Facts) -> Words<'a> {
    let mut words = facts.evidence.words(part);
    for (found, _) in part_facts(facts, &part.designator) {
        let Some(found) = found else { continue };
        words.names.extend(found.names.iter().map(String::as_str));
        words.values.extend(found.value.as_deref());
        words.colors.extend(found.colors.iter().map(String::as_str));
    }
    words
}

/// The file that the part's colors come from: the schematic only when the board names none.
fn color_source(part: &Placement, facts: &Facts, proves: impl Fn(&Words<'_>) -> bool) -> Source {
    let mut alone = facts.evidence.words(part);
    if let Some(found) = facts.layout.parts.get(&part.designator) {
        alone.names.extend(found.names.iter().map(String::as_str));
    }
    facts.evidence.color_source(alone, proves)
}

/// Each pad's names: its number, and what the files call its pin.
fn pad_names(part: &Placement, pads: &Pads, facts: &Facts) -> Vec<PadNames> {
    pads.keys()
        .map(|number| {
            let mut names = vec![(number.clone(), Source::Layout)];
            for (found, source) in part_facts(facts, &part.designator) {
                let pin = found.and_then(|f| f.pins.get(number));
                if let Some(pin) = pin.filter(|p| !p.name.is_empty()) {
                    names.push((pin.name.clone(), source));
                }
            }
            PadNames {
                number: number.clone(),
                names,
            }
        })
        .collect()
}

/// A resistor's value: the board's and the schematic's must agree.
fn resistance(part: &Placement, facts: &Facts) -> Option<(f64, Source)> {
    let board = nets::ohms(&part.comment);
    let schematic = facts
        .schematic
        .parts
        .get(&part.designator)
        .and_then(|p| p.value.as_deref())
        .and_then(nets::ohms);
    match (board, schematic) {
        (Some(a), Some(b)) if a != b => None,
        (Some(a), _) => Some((a, facts.evidence.value_source())),
        (None, Some(b)) if part.comment.trim().is_empty() => Some((b, Source::Schematic)),
        _ => None,
    }
}

fn kind(part: &Placement, pads: &Pads, facts: &Facts) -> Kind {
    let test_point = part.footprint.to_ascii_lowercase().contains("testpoint");
    match detect::letters(&part.designator).as_str() {
        "R" if pads.len() == 2 => Kind::Resistor(resistance(part, facts)),
        "C" | "TP" | "H" | "MH" | "FID" => Kind::Ignored,
        _ if test_point => Kind::Ignored,
        "R" | "RN" | "RP" | "L" | "FB" | "F" | "D" | "JP" | "SJ" | "SB" | "Z" | "Y" => {
            Kind::Blocking
        }
        "Q" | "T" => {
            let roles: Option<BTreeMap<String, (Role, Source)>> =
                pins_roles(&pad_names(part, pads, facts));
            Kind::Transistor(roles)
        }
        _ => Kind::Driver,
    }
}

/// A transistor's pads by role, when every pad's names give one and all three are there.
fn pins_roles(pads: &[PadNames]) -> Option<BTreeMap<String, (Role, Source)>> {
    let mut roles = BTreeMap::new();
    for pad in pads {
        let mut found: Option<(Role, Source)> = None;
        for (name, source) in &pad.names {
            let Some(role) = nets::role(name) else {
                continue;
            };
            if found.is_some_and(|f| f.0 != role) {
                return None;
            }
            found.get_or_insert((role, *source));
        }
        roles.insert(pad.number.clone(), found?);
    }
    [Role::Control, Role::Switched, Role::Common]
        .iter()
        .all(|role| roles.values().any(|r| r.0 == *role))
        .then_some(roles)
}

/// The texts that belong to each of these parts.
fn own_texts<'a>(
    request: &Request<'a>,
    parts: &BTreeSet<usize>,
    lines: &mut Vec<String>,
) -> BTreeMap<usize, Vec<&'a Text>> {
    #[cfg(feature = "kicad")]
    let owners = if request.format == "kicad_pcb" {
        super::kicad::text_owners(request.board, request.bytes, lines)
    } else {
        Vec::new()
    };
    #[cfg(not(feature = "kicad"))]
    let owners: Vec<Option<usize>> = {
        let _ = lines;
        Vec::new()
    };
    let mut texts: BTreeMap<usize, Vec<&Text>> = BTreeMap::new();
    for (i, text) in request.board.texts.iter().enumerate() {
        let owner = text.component.or_else(|| owners.get(i).copied().flatten());
        if let Some(component) = owner.filter(|c| parts.contains(c)) {
            texts.entry(component).or_default().push(text);
        }
    }
    texts
}

/// A silkscreen text of the part's own that is neither its reference, its value, nor a mark.
fn label(board: &Board, texts: &[&Text], part: &Placement) -> Option<String> {
    let mut found = BTreeSet::new();
    for text in texts {
        let silkscreen = board
            .layers
            .get(text.layer)
            .is_some_and(|l| l.kind == LayerKind::Silkscreen);
        let content = text.content.trim();
        let word = content.to_ascii_lowercase();
        let same = |other: &str| content.eq_ignore_ascii_case(other.trim());
        if silkscreen
            && content.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && !content.contains("${")
            && !content.starts_with('>')
            && !same(&part.designator)
            && !same(&part.comment)
            && !same(&part.footprint)
            && !word.starts_with("led")
            && detect::color_word(&word).is_none()
        {
            found.insert(content.to_string());
        }
    }
    let first = found.iter().next().cloned();
    first.filter(|_| found.len() == 1)
}

/// The lights of a plain LED, from its pins and the colors its texts name.
fn lights(
    pads: &[Pad],
    words: &Words<'_>,
    from: Source,
    reference: &str,
    notes: &mut Notes,
    stated: bool,
) -> Vec<Light> {
    let text = match detect::colors(words) {
        Colors::Named(colors) => Some(colors),
        Colors::None => None,
        Colors::Disagree => {
            notes.add(
                "its texts name different colors, so none is taken",
                reference,
            );
            None
        }
    };
    let disagree = matches!(detect::colors(words), Colors::Disagree);
    if let Some(mut found) = pins::by_color(pads) {
        let named: BTreeSet<LedColor> = found.iter().filter_map(|l| l.color).collect();
        if disagree || text.as_ref().is_some_and(|t| *t != named) {
            notes.add(
                "its pin names and its texts name different colors",
                reference,
            );
            for light in &mut found {
                light.color = None;
                light.color_from = None;
            }
        }
        return found;
    }
    let colors: Vec<LedColor> = text.unwrap_or_default().into_iter().collect();
    if colors.len() >= 2 {
        if pads.len() >= 3 {
            notes.add(
                "which pads drive which of its colors is not proven",
                reference,
            );
            return colors
                .into_iter()
                .map(|color| Light {
                    color: Some(color),
                    color_from: Some(from),
                    ..Light::default()
                })
                .collect();
        }
        notes.add("two colors are named on a part with two pads", reference);
        return vec![pins::single(pads)];
    }
    let mut light = pins::single(pads);
    if let Some(&color) = colors.first() {
        light.color = Some(color);
        light.color_from = Some(from);
    }
    if light.color.is_none() && !stated {
        notes.add("its color is not stated", reference);
    }
    vec![light]
}

/// The series resistance of the two walks, and the file that states it.
fn series(walks: [&Walk; 2]) -> (Option<f64>, Option<Source>) {
    let mut sum = 0.0;
    let mut from = None;
    for value in walks.iter().flat_map(|w| &w.ohms) {
        let Some((ohms, source)) = value else {
            return (None, None);
        };
        sum += ohms;
        if from != Some(Source::Schematic) {
            from = Some(*source);
        }
    }
    (from.map(|_| sum), from)
}

fn channel(light: &Light, pads: &Pads, graph: &Graph<'_>) -> Channel {
    let net = |number: &String| pads.get(number).and_then(Option::as_deref);
    let proven = (light.anode.as_ref(), light.cathode.as_ref());
    // Without a proven anode, the two walks of a part with two pads still find its supply.
    let ends = match proven {
        (Some(a), Some(k)) => Some((net(a), net(k))),
        _ => {
            let mut nets = pads.values().map(Option::as_deref);
            match (nets.next(), nets.next(), nets.next()) {
                (Some(a), Some(b), None) => Some((a, b)),
                _ => None,
            }
        }
    };
    let mut out = Channel {
        color: light.color,
        color_from: light.color_from,
        ..Channel::default()
    };
    let Some((a, k)) = ends else {
        return out;
    };
    let (anode, cathode) = (graph.walk(a, true), graph.walk(k, false));
    let mut schematic = false;
    if proven.0.is_some() && proven.1.is_some() {
        let lighting = nets::combine(&anode, &cathode);
        out.lit_when = lighting.lit_when;
        out.net = lighting.net;
        out.rail = lighting.rail;
        schematic = lighting.schematic || light.end_from == Some(Source::Schematic);
    } else {
        let rails: Vec<&String> = [&anode, &cathode]
            .iter()
            .filter_map(|w| match &w.end {
                nets::End::Rail(name) => Some(name),
                _ => None,
            })
            .collect();
        if let [rail] = rails.as_slice() {
            out.rail = Some((*rail).clone());
        }
        schematic |= anode.schematic_supply || cathode.schematic_supply;
    }
    if out.lit_when != LitWhen::Unknown || out.rail.is_some() {
        out.circuit_from = Some(if schematic {
            Source::Schematic
        } else {
            Source::Layout
        });
    }
    (out.series_ohm, out.series_from) = series([&anode, &cathode]);
    out.through = anode.through.into_iter().chain(cathode.through).collect();
    out
}

/// The net of the one pad whose pin has one of these names, and the file that names the pin:
/// the board when it does.
fn net_named(names: &[PadNames], pads: &Pads, wanted: &[&str]) -> Option<(String, Source)> {
    let named = |pad: &PadNames| {
        let mut sources = pad
            .names
            .iter()
            .filter(|(n, _)| wanted.iter().any(|w| n.eq_ignore_ascii_case(w)))
            .map(|(_, source)| *source);
        let first = sources.next()?;
        let board = first == Source::Layout || sources.any(|s| s == Source::Layout);
        Some(if board { Source::Layout } else { first })
    };
    let mut found = names
        .iter()
        .filter_map(|pad| named(pad).map(|source| (pad, source)));
    let (pad, source) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let net = pads.get(&pad.number).cloned().flatten()?;
    Some((net, source))
}

/// The channels, chain, and supply of an addressable LED.
fn addressable(
    part: &Placement,
    pads: &Pads,
    facts: &Facts,
    words: &Words<'_>,
) -> (Vec<Channel>, Option<Chain>) {
    let names = pad_names(part, pads, facts);
    let rail = net_named(&names, pads, &["VDD", "VCC", "5V", "+5V"])
        .filter(|(net, _)| !nets::is_ground(net));
    // The colors come with the protocol, from the file whose texts name it.
    let color_from = color_source(part, facts, |w| detect::protocol(w).is_some());
    let mut colors = vec![LedColor::Red, LedColor::Green, LedColor::Blue];
    if matches!(detect::colors(words), Colors::Named(c) if c.contains(&LedColor::White)) {
        colors.push(LedColor::White);
    }
    let channels = colors
        .into_iter()
        .map(|color| Channel {
            color: Some(color),
            color_from: Some(color_from),
            circuit_from: rail.as_ref().map(|(_, source)| *source),
            rail: rail.as_ref().map(|(net, _)| net.clone()),
            ..Channel::default()
        })
        .collect();
    let data_in_net = net_named(&names, pads, &["DIN", "DI", "IN"]).map(|n| n.0);
    let data_out_net = net_named(&names, pads, &["DOUT", "DO", "OUT"]).map(|n| n.0);
    let chain = (data_in_net.is_some() || data_out_net.is_some()).then_some(Chain {
        data_in_net,
        data_out_net,
        index: None,
    });
    (channels, chain)
}

/// Numbers the addressable LEDs along their data lines, from 1 at each chain's start. A ring has
/// no start and keeps no numbers.
fn number_chains(leds: &mut [Led], graph: &Graph<'_>) {
    let mut at_input: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, led) in leds.iter().enumerate() {
        if let Some(net) = led.chain.as_ref().and_then(|c| c.data_in_net.clone()) {
            at_input.entry(net).or_default().push(i);
        }
    }
    let inputs: BTreeSet<String> = at_input.keys().cloned().collect();
    // The input net that each output net reaches.
    let next: Vec<Option<String>> = leds
        .iter()
        .map(|led| {
            let net = led.chain.as_ref()?.data_out_net.as_deref()?;
            graph.reaches(net, &inputs)
        })
        .collect();
    let fed: BTreeSet<&String> = next.iter().flatten().collect();
    let mut queue: VecDeque<(&String, u32)> = inputs
        .iter()
        .filter(|net| !fed.contains(net))
        .map(|net| (net, 1))
        .collect();
    let mut seen = BTreeSet::new();
    while let Some((net, index)) = queue.pop_front() {
        if !seen.insert(net) {
            continue;
        }
        for &i in at_input.get(net).into_iter().flatten() {
            if let Some(chain) = leds.get_mut(i).and_then(|l| l.chain.as_mut()) {
                chain.index = Some(index);
            }
            if let Some(Some(after)) = next.get(i) {
                queue.push_back((after, index.saturating_add(1)));
            }
        }
    }
}

/// The key of a type: an equal type keeps its name, a different one gets a number.
fn type_key(types: &mut BTreeMap<String, LedType>, channels: &[Channel], new: LedType) -> String {
    let colors: BTreeSet<LedColor> = channels.iter().filter_map(|c| c.color).collect();
    let rgb = BTreeSet::from([LedColor::Red, LedColor::Green, LedColor::Blue]);
    let color = if colors.is_empty() || channels.iter().any(|c| c.color.is_none()) {
        "unknown".to_string()
    } else if colors == rgb {
        "rgb".to_string()
    } else {
        colors
            .iter()
            .map(|c| c.name())
            .collect::<Vec<_>>()
            .join("-")
    };
    let base = format!("{color}-{}", new.package);
    let mut key = base.clone();
    for n in 2..=MAX_LEDS.saturating_add(1) {
        match types.get(&key) {
            Some(known) if *known == new => return key,
            Some(_) => key = format!("{base}-{n}"),
            None => break,
        }
    }
    types.insert(key.clone(), new);
    key
}

/// The board's parts for the walks along its nets. We pass the parts in `ignored`: they drive
/// nothing and stand in no way.
fn nodes(
    board: &Board,
    pads: &BTreeMap<&str, Pads>,
    shared: &BTreeSet<&str>,
    facts: &Facts,
    ignored: &BTreeSet<usize>,
) -> Vec<Node> {
    let empty = Pads::new();
    let mut listed = BTreeSet::new();
    board
        .components
        .iter()
        .enumerate()
        .filter(|(_, part)| listed.insert(part.designator.as_str()))
        .map(|(i, part)| {
            let pads = pads.get(part.designator.as_str()).unwrap_or(&empty);
            let kind = if shared.contains(part.designator.as_str()) {
                Kind::Blocking
            } else if ignored.contains(&i) {
                Kind::Ignored
            } else {
                kind(part, pads, facts)
            };
            Node {
                reference: part.designator.clone(),
                kind,
                pads: pads
                    .iter()
                    .map(|(n, net)| (n.clone(), net.clone()))
                    .collect(),
            }
        })
        .collect()
}

/// The nets that a file marks as supplies, each with the file.
fn supplies(facts: &Facts) -> BTreeMap<String, Source> {
    [
        (&facts.schematic.supplies, Source::Schematic),
        (&facts.layout.supplies, Source::Layout),
    ]
    .iter()
    .flat_map(|(names, source)| names.iter().map(|n| (n.clone(), *source)))
    .collect()
}

/// The board's LEDs, connectors, and controls, or `None` when we find none of them and the user
/// gives no module map. We look up each component's body name in the design by its index.
pub(crate) fn build(
    request: &Request<'_>,
    body: &dyn Fn(usize) -> Option<String>,
    table_notes: &mut Vec<board_model::Note>,
) -> Option<Built> {
    let board = request.board;
    let kicad = request.format == "kicad_pcb";
    let heatsinks = request
        .heatsinks
        .filter(|_| heatsink_map::applies_to(request.format));
    if request.format == "gerber_x2" {
        table_notes.extend(crate::model_map_light::unavailable(request.lights, board));
        return None;
    }
    if board.components.is_empty() && request.modules.is_none() && heatsinks.is_none() {
        return None;
    }
    let pads = pads_by_part(board.copper.iter());
    let empty = Pads::new();
    let pads_of = |part: &Placement| pads.get(part.designator.as_str()).unwrap_or(&empty);
    let mut references = BTreeSet::new();
    let shared: BTreeSet<&str> = board
        .components
        .iter()
        .map(|p| p.designator.as_str())
        .filter(|d| !references.insert(*d))
        .collect();
    let recognizer = Recognizer::new(board).with_kicad(kicad);
    // Looked up once a part: recognizing a body goes over the board's drawings.
    let cache: RefCell<BTreeMap<String, Option<Standard>>> = RefCell::default();
    let drawn = |part: &Placement| {
        if !names_led(&part.footprint) {
            return None;
        }
        cache
            .borrow_mut()
            .entry(format!("{}\n{}", part.designator, part.footprint))
            .or_insert_with(|| recognizer.recognize(part))
            .as_ref()
            .map(|d| d.package.clone())
    };
    let is_led = |part: &Placement, facts: &Facts| {
        let count = if shared.contains(part.designator.as_str()) {
            2
        } else {
            pads_of(part).len()
        };
        !part.designator.trim().is_empty()
            && detect::is_led(&part.designator, &words(part, facts), count)
    };
    let mut lines = Vec::new();
    let mut facts = facts(request, &mut lines);
    let mut found: Vec<usize> = (0..board.components.len())
        .filter(|&i| board.components.get(i).is_some_and(|p| is_led(p, &facts)))
        .collect();
    crate::model_map_light::warn_non_leds(request.lights, board, &found, table_notes);
    let mut notes = Notes::default();
    let looks = looks_beyond_leds(request.format);
    let own = if looks {
        pads_once::of_parts(board, request.format)
    } else {
        Vec::new()
    };
    let (connectors, controls, knobs) = if looks {
        let connected =
            super::connectors::collect(request, &own, &facts, &shared, body, &mut notes);
        // A board without connectors keeps the file it had before we looked in its format.
        let list = Some(connected).filter(|l| !l.is_empty() || formats::is_first(request.format));
        // We have no test boards with encoders, switches, relays, and buzzers in the other formats,
        // but for the switches that a Circuit JSON file names as such.
        let knobs = if formats::finds_switches(request.format) {
            knobs::read(request, body, &facts, &pads, &shared, &found, &mut notes)
        } else {
            Default::default()
        };
        (
            list,
            controls::read(request, body, &facts, &own, &shared, &mut notes),
            knobs,
        )
    } else {
        Default::default()
    };
    let devices = if formats::is_first(request.format) {
        devices::read(request, body, &facts, &pads, &shared, &found, &mut notes)
    } else {
        Default::default()
    };
    let modules = request.modules.filter(|_| looks).map(|map| {
        let said = (&mut lines, &mut notes);
        super::modules::collect(request, &own, map, &facts, &shared, said)
    });
    let surfaces = heatsinks.map(|table| {
        let sinks = surfaces::Sinks {
            request,
            recognizer: &recognizer,
            shared: &shared,
            body,
        };
        sinks.read(table, &mut notes, &mut lines)
    });
    if found.is_empty()
        && connectors.as_ref().is_none_or(Vec::is_empty)
        && controls.is_empty()
        && knobs.is_empty()
        && devices.is_empty()
        && modules.is_none()
        && surfaces.is_none()
    {
        return None;
    }
    let mut data = BoardData {
        board: request.name.to_string(),
        format: request.format.to_string(),
        files: std::mem::take(&mut facts.files),
        connectors,
        controls,
        knobs,
        devices,
        modules,
        surfaces,
        ..BoardData::default()
    };
    if found.is_empty() {
        lines.extend(notes.lines());
        return Some(Built { data, notes: lines });
    }
    if found.len() > MAX_LEDS {
        lines.push(format!(
            "Board data: {} LEDs after the first {MAX_LEDS} are left out",
            found.len().saturating_sub(MAX_LEDS)
        ));
        found.truncate(MAX_LEDS);
    }
    let leds_at: BTreeSet<usize> = found.iter().copied().collect();
    let nodes = nodes(board, &pads, &shared, &facts, &leds_at);
    let supplies = supplies(&facts);
    let graph = Graph::new(&nodes, &supplies);
    let texts = own_texts(request, &leds_at, &mut lines);
    let mut stated: BTreeMap<usize, Vec<crate::model_map_light::Request>> = BTreeMap::new();
    for r in request.lights {
        stated.entry(r.part).or_default().push(*r);
    }
    let mut types = BTreeMap::new();
    let mut leds = Vec::new();
    for index in found {
        let Some(part) = board.components.get(index) else {
            continue;
        };
        let reference = part.designator.as_str();
        let words = words(part, &facts);
        let protocol = detect::protocol(&words);
        let own = if shared.contains(reference) {
            notes.add(
                "several parts have this reference, so its pads are not told apart",
                reference,
            );
            &empty
        } else {
            pads_of(part)
        };
        let statements: &[crate::model_map_light::Request] =
            stated.get(&index).map_or(&[], Vec::as_slice);
        let (mut channels, chain) = if protocol.is_some() {
            addressable(part, own, &facts, &words)
        } else {
            let pads = pins::read(&pad_names(part, own, &facts)).unwrap_or_else(|| {
                notes.add("its pin names contradict each other", reference);
                own.keys()
                    .map(|number| Pad {
                        number: number.clone(),
                        ..Pad::default()
                    })
                    .collect()
            });
            let from = color_source(part, &facts, |w| detect::colors(w) != Colors::None);
            let lights = lights(
                &pads,
                &words,
                from,
                reference,
                &mut notes,
                !statements.is_empty(),
            );
            let channels: Vec<Channel> = lights.iter().map(|l| channel(l, own, &graph)).collect();
            if channels.iter().any(|c| c.lit_when == LitWhen::Unknown) {
                notes.add("what lights it is not proven", reference);
            }
            (channels, None)
        };
        crate::model_map_light::apply(statements, reference, protocol, &mut channels, table_notes);
        let shape = lens::body(part, request.embedded, &recognizer, request.bodies);
        let top = shape.top.and_then(|top| {
            let planes = request.planes.ok_or("the board's thickness is not known")?;
            Ok(lens::on_board(part, top, planes))
        });
        let at = match top {
            Ok(at) => Some(at),
            Err(why) => {
                notes.add(
                    &format!("the place of its light is left out, since {why}"),
                    reference,
                );
                None
            }
        };
        let package = drawn(part);
        let led_type = type_key(
            &mut types,
            &channels,
            LedType {
                package: detect::package(&part.footprint, package.as_deref()),
                lens: detect::lens(&words),
                off: shape.off,
                on: channels.iter().filter_map(|c| c.color).collect(),
            },
        );
        leds.push(Led {
            body: body(index),
            reference: reference.to_string(),
            label: label(board, texts.get(&index).map_or(&[], Vec::as_slice), part),
            led_type,
            at,
            rotation_deg: part.rotation_deg,
            side: part.side,
            protocol,
            chain,
            channels,
        });
    }
    number_chains(&mut leds, &graph);
    lines.extend(notes.lines());
    data.led_types = types;
    data.leds = leds;
    Some(Built { data, notes: lines })
}
