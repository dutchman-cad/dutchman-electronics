//! The sockets that take a module and the plugs that go into one, from the user's module map.
//! We join pads to the positions of an interface by their places alone, never by a name.

mod fit;
mod heights;

use std::collections::{BTreeMap, BTreeSet};

use board_model::circuit::MAX_FACT_BYTES;
use board_model::{english_list, Conjunction, CopperItem, LayerKind, Placement, Point, Side, Text};
use serde_json::{json, Value};

use super::build::{Facts, Notes, Request};
use super::connectors::pin_name;
use super::model::{number, Source};
use crate::module_map::{Interface, Kind, ModuleMap, Row};
use fit::{fit, Fit};

const MAX_SOCKETS: usize = 1000;
const MAX_PADS: usize = 1000;
/// The most steps that matching takes for one board.
const MAX_STEPS: usize = 200_000_000;
/// The most positions without a pad that a note names.
const MAX_NAMED: usize = 5;
/// Pads of one number whose centers are this close are one pad, in mm.
const SAME_PLACE: f64 = 0.001;

/// What the file says about plugging the board into another. Kept together so that files made
/// without a module map keep their original bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modules {
    /// The bare board's thickness, when the file states it.
    pub thickness: Option<f64>,
    pub sockets: Vec<Value>,
    pub plugs: Vec<Value>,
}

impl Modules {
    pub(super) fn write(&self, fields: &mut serde_json::Map<String, Value>) {
        fields.insert("thickness".into(), json!(self.thickness.map(number)));
        fields.insert("sockets".into(), json!(self.sockets));
        fields.insert("plugs".into(), json!(self.plugs));
    }
}

/// A part of a socket or plug, with the row of the table that put it there.
#[derive(Clone, Copy)]
struct Member<'a> {
    index: usize,
    part: &'a Placement,
    row: &'a Row,
}

struct Group<'a> {
    kind: Kind,
    interface: usize,
    members: Vec<Member<'a>>,
}

impl Group<'_> {
    /// `J1`, or `J1+J2` for a socket of several parts.
    fn reference(&self) -> String {
        self.references().join("+")
    }

    fn references(&self) -> Vec<&str> {
        let parts = self.members.iter().map(|m| m.part);
        parts.map(|part| part.designator.as_str()).collect()
    }

    fn note(&self, notes: &mut Notes, why: &str) {
        for reference in self.references() {
            notes.add(why, reference);
        }
    }
}

/// A numbered pad of a part.
struct Pad<'a> {
    /// The member it belongs to, by index in the group.
    member: usize,
    number: &'a str,
    at: Point,
    net: Option<&'a str>,
}

/// The groups of the table's rows in the order of the board, and the lines that were used.
fn groups<'a>(
    request: &Request<'a>,
    rows: &'a [&'a Row],
    notes: &mut Notes,
) -> (Vec<Group<'a>>, BTreeSet<usize>) {
    type Key<'k> = (Kind, usize, Option<&'k str>, usize);
    let mut at: BTreeMap<Key<'a>, usize> = BTreeMap::new();
    let mut found: Vec<Group<'a>> = Vec::new();
    let mut used = BTreeSet::new();
    for (index, part) in request.board.components.iter().enumerate() {
        for &row in ModuleMap::rows_of(rows, &part.designator, &part.footprint) {
            used.insert(row.line);
            let key = match row.group.as_str() {
                "" => (row.kind, row.interface, None, index),
                group => (row.kind, row.interface, Some(group), 0),
            };
            let member = Member { index, part, row };
            if let Some(group) = at.get(&key).and_then(|i| found.get_mut(*i)) {
                group.members.push(member);
            } else if found.len() >= MAX_SOCKETS {
                notes.add(
                    "sockets and plugs after the first 1000 are left out",
                    &part.designator,
                );
            } else {
                at.insert(key, found.len());
                found.push(Group {
                    kind: row.kind,
                    interface: row.interface,
                    members: vec![member],
                });
            }
        }
    }
    (found, used)
}

type PartPads<'a> = BTreeMap<&'a str, Vec<(&'a str, Point, Option<&'a str>)>>;

/// The numbered pads of the wanted parts, by reference. One more than the limit is kept, so that
/// a part over it is known.
fn pads_of<'a>(own: &[&'a CopperItem], wanted: &BTreeSet<&str>, notes: &mut Notes) -> PartPads<'a> {
    let mut parts = PartPads::new();
    for &item in own {
        let (owner, number, at, net) = match item {
            CopperItem::Pad {
                owner,
                number,
                at,
                net,
                ..
            }
            | CopperItem::PolygonPad {
                owner,
                number,
                at,
                net,
                ..
            } => (owner, number, *at, net.as_deref()),
            _ => continue,
        };
        let Some(reference) = owner.as_deref().filter(|o| wanted.contains(o)) else {
            continue;
        };
        let Some(number) = number.as_deref().filter(|n| !n.trim().is_empty()) else {
            notes.add(
                "pads without a number take no part in a socket or plug",
                reference,
            );
            continue;
        };
        let pads = parts.entry(reference).or_default();
        if pads.len() <= MAX_PADS {
            let net = net.filter(|n| !n.is_empty());
            if net.is_some_and(|n| n.len() > MAX_FACT_BYTES) {
                notes.add(
                    "long net names of socket and plug pins are left out",
                    reference,
                );
            }
            pads.push((number, at, net.filter(|n| n.len() <= MAX_FACT_BYTES)));
        }
    }
    parts
}

/// The pads of one part, with those of one number at one place made one.
fn distinct<'a>(
    pads: &[(&'a str, Point, Option<&'a str>)],
    member: usize,
    reference: &str,
    notes: &mut Notes,
) -> Vec<Pad<'a>> {
    let mut by_number: BTreeMap<&str, Vec<Pad<'a>>> = BTreeMap::new();
    for &(number, at, net) in pads {
        let same = by_number.entry(number).or_default();
        let known = same
            .iter_mut()
            .find(|pad| (pad.at.x - at.x).hypot(pad.at.y - at.y) <= SAME_PLACE);
        if let Some(pad) = known {
            notes.add(
                "pads of one number at the same place count as one pad",
                reference,
            );
            if pad.net != net {
                pad.net = None;
                notes.add(
                    "such pads are on different nets, so none is given",
                    reference,
                );
            }
            continue;
        }
        if !same.is_empty() {
            notes.add(
                "several pads share a number, and each needs a position of its own",
                reference,
            );
        }
        same.push(Pad {
            member,
            number,
            at,
            net,
        });
    }
    by_number.into_values().flatten().collect()
}

/// The side of the holes of a socket, or of the pins of a plug, and whether the table states it.
fn side(member: &Member<'_>) -> (Side, bool) {
    let own = member.part.side;
    match (member.row.side, member.row.kind) {
        (Some(side), _) => (side, true),
        (None, Kind::Socket) => (own, false),
        (None, Kind::Plug) => (
            match own {
                Side::Top => Side::Bottom,
                Side::Bottom => Side::Top,
            },
            false,
        ),
    }
}

/// Whether the board is seen from below when one looks down onto the socket.
fn mirrored(kind: Kind, side: Side) -> bool {
    (kind == Kind::Socket) == (side == Side::Bottom)
}

/// The pads that the rows' anchors name, each with its position; or why there is none.
fn anchors(group: &Group<'_>, pads: &[Pad<'_>]) -> Result<Vec<(usize, usize)>, String> {
    let mut lines = BTreeSet::new();
    let mut found = Vec::new();
    for row in group.members.iter().map(|m| m.row) {
        let Some(anchor) = row.anchor.as_ref().filter(|_| lines.insert(row.line)) else {
            continue;
        };
        let named = |pad: &Pad<'_>| {
            let Some(member) = group.members.get(pad.member) else {
                return false;
            };
            // `PAD` is a pad of a part that this row is for; `REF.PAD` is one of the whole group.
            let whole = anchor
                .pad
                .strip_prefix(member.part.designator.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|number| number == pad.number);
            whole || (member.row.line == row.line && anchor.pad == pad.number)
        };
        let mut matching = pads.iter().enumerate().filter(|(_, pad)| named(pad));
        match (matching.next(), matching.next()) {
            (Some((pad, _)), None) => found.push((pad, anchor.position)),
            (None, _) => {
                return Err(format!(
                    "the anchor on line {} of the module map names no pad here",
                    row.line
                ))
            }
            _ => {
                return Err(format!(
                    "the anchor on line {} of the module map names more than one pad here",
                    row.line
                ))
            }
        }
    }
    Ok(found)
}

/// The position of each pad; or why there is none.
fn places(
    group: &Group<'_>,
    pads: &[Pad<'_>],
    interface: &Interface,
    side: Side,
    steps: &mut usize,
) -> Result<Vec<usize>, String> {
    let name = &interface.name;
    let anchors = anchors(group, pads)?;
    if pads.len() > interface.at.len() {
        return Err(format!(
            "{} has {} positions, fewer than the pads here",
            name,
            interface.at.len()
        ));
    }
    let turn = if mirrored(group.kind, side) {
        -1.0
    } else {
        1.0
    };
    let seen: Vec<[f64; 2]> = pads.iter().map(|p| [p.at.x * turn, p.at.y]).collect();
    let unfinished = || format!("matching the pads to the positions of {name} takes too long");
    match fit(&seen, &interface.at, &anchors, steps) {
        Fit::One(found) => Ok(found),
        Fit::Unfinished => Err(unfinished()),
        Fit::Many if anchors.is_empty() => Err(format!(
            "the pads fit the positions of {name} in more than one way, and the module map gives \
             no anchor"
        )),
        Fit::Many => Err(format!(
            "the pads fit the positions of {name} in more than one way, and the anchor in the \
             module map does not settle it"
        )),
        Fit::None => {
            // Say whether the anchor alone is wrong.
            let free = if anchors.is_empty() {
                Fit::None
            } else {
                fit(&seen, &interface.at, &[], steps)
            };
            Err(match free {
                Fit::One(_) | Fit::Many => format!(
                    "the pads fit the positions of {name}, but not with the anchor in the module \
                     map"
                ),
                Fit::Unfinished => unfinished(),
                Fit::None => format!(
                    "the pads do not all lie on positions of {name}, seen from the side that the \
                     socket is seen from"
                ),
            })
        }
    }
}

/// The one text printed for the parts that is neither a reference, a value, nor a number.
fn label(request: &Request<'_>, texts: &Texts<'_>, group: &Group<'_>) -> Option<String> {
    let mut found = BTreeSet::new();
    for member in &group.members {
        for text in texts.get(&member.index).into_iter().flatten() {
            let layer = request.board.layers.get(text.layer);
            let content = text.content.trim();
            let same = |other: &str| content.eq_ignore_ascii_case(other.trim());
            let known = group
                .members
                .iter()
                .any(|m| same(&m.part.designator) || same(&m.part.comment));
            if layer.is_some_and(|l| l.kind == LayerKind::Silkscreen)
                && content.chars().any(char::is_alphabetic)
                && content.len() <= MAX_FACT_BYTES
                && !content.contains("${")
                && !content.starts_with('>')
                && !known
                && !same(&member.part.footprint)
            {
                found.insert(content);
            }
        }
    }
    let first = found.first().map(|t| (*t).to_string());
    first.filter(|_| found.len() == 1)
}

type Texts<'a> = BTreeMap<usize, Vec<&'a Text>>;

/// The texts of the parts in the groups, by the part's index.
fn texts<'a>(request: &Request<'a>, groups: &[Group<'_>], lines: &mut Vec<String>) -> Texts<'a> {
    let wanted: BTreeSet<usize> = groups
        .iter()
        .filter(|g| g.kind == Kind::Socket)
        .flat_map(|g| g.members.iter().map(|m| m.index))
        .collect();
    if wanted.is_empty() {
        return Texts::new();
    }
    #[cfg(feature = "kicad")]
    let owners = if request.format == "kicad_pcb" {
        let mut trouble = Vec::new();
        let owners = super::kicad::text_owners(request.board, request.bytes, &mut trouble);
        if !trouble.is_empty() {
            lines.push("Board data: we could not check the labels of the sockets".into());
        }
        owners
    } else {
        Vec::new()
    };
    #[cfg(not(feature = "kicad"))]
    let owners: Vec<Option<usize>> = {
        let _ = lines;
        Vec::new()
    };
    let mut found = Texts::new();
    for (i, text) in request.board.texts.iter().enumerate() {
        let owner = text.component.or_else(|| owners.get(i).copied().flatten());
        if let Some(part) = owner.filter(|part| wanted.contains(part)) {
            found.entry(part).or_default().push(text);
        }
    }
    found
}

/// What a board calls a pin, as in `connectors`, and the file that says it.
fn named<'a>(
    facts: &'a Facts,
    reference: &str,
    number: &str,
    notes: &mut Notes,
) -> Option<(&'a str, Source)> {
    let layout = pin_name(facts.layout.parts.get(reference), number);
    let schematic = pin_name(facts.schematic.parts.get(reference), number);
    let found = match (layout, schematic) {
        (Some(a), Some(b)) if a != b => {
            notes.add("names of a socket's or plug's pins disagree", reference);
            None
        }
        (Some(name), _) => Some((name, Source::Layout)),
        (_, Some(name)) => Some((name, Source::Schematic)),
        _ => None,
    };
    found.filter(|(name, _)| name.len() <= MAX_FACT_BYTES)
}

/// Notes the positions of the interface that no pad is on.
fn note_bare(group: &Group<'_>, interface: &Interface, placed: &[usize], notes: &mut Notes) {
    let taken: BTreeSet<usize> = placed.iter().copied().collect();
    let bare: Vec<&str> = interface
        .names
        .iter()
        .enumerate()
        .filter(|(i, _)| !taken.contains(i))
        .map(|(_, name)| name.as_str())
        .collect();
    if bare.is_empty() {
        return;
    }
    let mut shown: Vec<String> = bare
        .iter()
        .take(MAX_NAMED)
        .map(|n| (*n).to_string())
        .collect();
    let more = bare.len().saturating_sub(MAX_NAMED);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    group.note(
        notes,
        &format!(
            "{} position(s) of {} have no pad here ({})",
            bare.len(),
            interface.name,
            english_list(&shown, Conjunction::And)
        ),
    );
}

/// The board, and what is known about all of its sockets and plugs.
struct Known<'a> {
    request: &'a Request<'a>,
    facts: &'a Facts,
    texts: Texts<'a>,
    /// The top of the board solid.
    top: Option<f64>,
}

impl Known<'_> {
    /// The height that the bodies in the file prove: a socket's upper face, or how far a plug's
    /// plastic stands off.
    fn height(&self, group: &Group<'_>, side: Side) -> Option<f64> {
        let (planes, top) = (self.request.planes?, self.top?);
        heights::agreed(group.members.iter().map(|m| match group.kind {
            Kind::Socket => heights::seat(m.part, self.request.embedded, side, planes),
            Kind::Plug => heights::shoulder(m.part, self.request.embedded, side, (planes, top)),
        }))
    }

    fn entry(
        &self,
        group: &Group<'_>,
        (pads, placed): (&[Pad<'_>], &[usize]),
        interface: &Interface,
        notes: &mut Notes,
    ) -> Option<Value> {
        let (side, side_stated) = side(group.members.first()?);
        let z = match side {
            Side::Top => self.top,
            Side::Bottom => Some(0.0),
        };
        if z.is_none() {
            group.note(
                notes,
                "the heights of a socket's or plug's pins are unknown",
            );
        }
        let mut order: Vec<(usize, &Pad<'_>)> = placed.iter().copied().zip(pads).collect();
        order.sort_by_key(|(position, _)| *position);
        let layout = |known: bool| known.then_some(Source::Layout.name());
        let mut name_from: Option<Source> = None;
        let mut pins = Vec::with_capacity(order.len());
        for (position, pad) in order {
            let reference = group.members.get(pad.member)?.part.designator.as_str();
            let name = named(self.facts, reference, pad.number, notes);
            // The schematic is named when any of the names needed it.
            name_from = match (name_from, name.map(|n| n.1)) {
                (Some(Source::Schematic), _) | (_, None) => name_from,
                (_, found) => found,
            };
            pins.push(json!({
                "position": interface.names.get(position)?,
                "name": name.map(|n| n.0),
                "net": pad.net,
                "at": z.map(|z| [pad.at.x, pad.at.y, z].map(number)),
                "pad": {"ref": reference, "number": pad.number},
            }));
        }
        let height = self.height(group, side);
        let mut from = json!({
            "interface": "map",
            "side": if side_stated { "map" } else { "layout" },
            "position": "map",
            "name": name_from.map(Source::name),
            "net": layout(pads.iter().any(|p| p.net.is_some())),
            "at": layout(z.is_some()),
        });
        let mut entry = json!({
            "interface": interface.name,
            "side": match side { Side::Top => "top", Side::Bottom => "bottom" },
            "pins": pins,
        });
        let (fields, sources) = (entry.as_object_mut()?, from.as_object_mut()?);
        match group.kind {
            Kind::Socket => {
                let label = label(self.request, &self.texts, group);
                sources.insert("label".into(), json!(layout(label.is_some())));
                sources.insert("seat_z".into(), json!(layout(height.is_some())));
                fields.insert("ref".into(), json!(group.reference()));
                fields.insert("label".into(), json!(label));
                fields.insert("seat_z".into(), json!(height.map(number)));
            }
            Kind::Plug => {
                sources.insert("shoulder".into(), json!(layout(height.is_some())));
                fields.insert("shoulder".into(), json!(height.map(number)));
            }
        }
        fields.insert("from".into(), from);
        Some(entry)
    }
}

/// The pads of a whole group; or why it is no socket or plug.
fn group_pads<'a>(
    group: &Group<'_>,
    parts: &PartPads<'a>,
    shared: &BTreeSet<&str>,
    notes: &mut Notes,
) -> Result<Vec<Pad<'a>>, String> {
    let references = group.references();
    if references.iter().any(|r| r.trim().is_empty()) {
        return Err("a part without a reference has no pads that we can tell are its own".into());
    }
    if references.iter().any(|r| shared.contains(r)) {
        return Err("several parts have this reference, so its pads are not told apart".into());
    }
    let mut sides = group.members.iter().map(|m| side(m).0);
    let first = sides.next();
    if sides.any(|s| Some(s) != first) {
        return Err("the parts of one group are on different sides".into());
    }
    let mut pads = Vec::new();
    for (i, member) in group.members.iter().enumerate() {
        let reference = member.part.designator.as_str();
        let own = parts.get(reference).map_or(&[][..], Vec::as_slice);
        if own.is_empty() {
            return Err("a part has no numbered pads".into());
        }
        if pads.len().saturating_add(own.len()) > MAX_PADS {
            return Err(format!("it has more than {MAX_PADS} pads"));
        }
        pads.extend(distinct(own, i, reference, notes));
    }
    Ok(pads)
}

/// Finds the sockets and plugs that the user's table names. `lines` gets what is true of the
/// whole table, `notes` what is true of a part. `own` has the pads of the parts, each pad once.
pub(super) fn collect(
    request: &Request<'_>,
    own: &[&CopperItem],
    map: &ModuleMap,
    facts: &Facts,
    shared: &BTreeSet<&str>,
    (lines, notes): (&mut Vec<String>, &mut Notes),
) -> Modules {
    let board = request.board;
    let stated = facts.layout.thickness_stated;
    let mut out = Modules {
        thickness: board.thickness.filter(|t| stated && *t > 0.0),
        ..Modules::default()
    };
    let rows = map.rows_for(&crate::model_map::file_name(request.path));
    let (groups, used) = groups(request, &rows, notes);
    let left = map.leftovers(&rows, &used);
    lines.extend(left.into_iter().map(|line| format!("Board data: {line}")));
    let wanted: BTreeSet<&str> = groups.iter().flat_map(|g| g.references()).collect();
    let parts = pads_of(own, &wanted, notes);
    let known = Known {
        request,
        facts,
        texts: texts(request, &groups, lines),
        top: board.stack.as_ref().map(|s| s.body_top).or(board.thickness),
    };
    let mut steps = MAX_STEPS;
    for group in &groups {
        let (Some(interface), Some(first)) =
            (map.interfaces.get(group.interface), group.members.first())
        else {
            continue;
        };
        let placed = group_pads(group, &parts, shared, notes).and_then(|pads| {
            let placed = places(group, &pads, interface, side(first).0, &mut steps)?;
            Ok((pads, placed))
        });
        let (what, list) = match group.kind {
            Kind::Socket => ("socket", &mut out.sockets),
            Kind::Plug => ("plug", &mut out.plugs),
        };
        match placed {
            Ok((pads, placed)) => {
                note_bare(group, interface, &placed, notes);
                list.extend(known.entry(
                    group,
                    (pads.as_slice(), placed.as_slice()),
                    interface,
                    notes,
                ));
            }
            Err(why) => group.note(notes, &format!("no {what} is written, since {why}")),
        }
    }
    out
}

/// An upright block for tests, square, between two heights.
#[cfg(test)]
pub(crate) fn block_for_tests([low, high]: [f64; 2], from: f64, to: f64) -> board_step::Solid {
    let corners = [(low, low), (high, low), (high, high), (low, high)];
    let ends = corners.into_iter().zip(corners.into_iter().cycle().skip(1));
    let point = |(x, y): (f64, f64)| Point { x, y };
    board_step::Solid {
        outline: board_model::Contour {
            segments: ends
                .map(|(a, b)| board_model::Segment::Line {
                    from: point(a),
                    to: point(b),
                })
                .collect(),
        },
        openings: Vec::new(),
        axis: board_step::Axis::Z,
        from,
        to,
    }
}
