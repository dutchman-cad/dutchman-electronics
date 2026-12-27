//! The KiCad project file (`.kicad_pro`) beside a board.
//!
//! We write only the keys our own test files show: `meta`, `text_variables`, the net classes and
//! exact class assignments in `net_settings`, and the board minimums in
//! `board.design_settings.rules`. Everything else gets an encode note.
//!
//! KiCad checks a board against minimums of its own where the project file states none. When the
//! board has something smaller, the file states the smallest size or distance we wrote, with a note
//! that says that it was measured. No minimum is ever larger than what is on the board.
use crate::distances;
use crate::net_rules::{self, Planned};
use crate::sizes::{self, millimeters, steps, Sizes};
use crate::{escaped, meaningful, refuse, write_board, Encoded, Growth, ModelFile};
use dutchman_board_core::{
    Budget, Note, NoteMeter, Refusal, RefusalKind, Severity, Stage, WorkMeter,
};
use dutchman_board_model::{
    check, name_net_classes, name_nets, Board, BoardMinimum, Constraint, Document, NetClass,
    Selector,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The `meta` version of all our test files.
const META_VERSION: u32 = 3;

/// The class KiCad gives every net, beneath any other class.
const DEFAULT_CLASS: &str = "Default";

/// The clearance KiCad 10.0.9 gives that class when the project file does not have it.
const DEFAULT_CLASS_CLEARANCE: f64 = 0.2;

/// KiCad 10.0.9 keeps a class value of 2000 mm, and turns 3000 mm into a negative number.
const MAX_CLASS_VALUE: f64 = 2000.0;

/// KiCad 10.0.9 keeps a board minimum of 25 mm, and replaces 25.1 mm with its own default.
const MAX_BOARD_MINIMUM: f64 = 25.0;

/// The document extension that holds what a KiCad project says about its design rule check:
/// `minimums`, by KiCad's own key, `severities`, by KiCad's name of each check, and
/// [`EXTERNAL_FILLETS`]. They go into the project file as they are.
pub const DESIGN_RULES: &str = "kicad.design_rules";

/// The part of [`DESIGN_RULES`], and KiCad's own key, that says whether a zone's fillets may add
/// copper outside its outline. It changes the copper KiCad fills (`k10-external-fillets`).
pub const EXTERNAL_FILLETS: &str = "zones_allow_external_fillets";

/// The net class attribute that holds KiCad's priority of the class: of two classes of one net,
/// the one with the lower number wins each value it states.
pub const CLASS_PRIORITY: &str = "kicad_priority";

/// The board minimums we write from [`DESIGN_RULES`]: all are in the file KiCad saved.
const SAVED_MINIMUMS: [&str; 17] = [
    "min_clearance",
    "min_connection",
    "min_copper_edge_clearance",
    "min_groove_width",
    "min_hole_clearance",
    "min_hole_to_hole",
    "min_microvia_diameter",
    "min_microvia_drill",
    "min_resolved_spokes",
    "min_silk_clearance",
    "min_text_height",
    "min_text_thickness",
    "min_through_hole_diameter",
    "min_track_width",
    "min_via_annular_width",
    "min_via_diameter",
    "solder_mask_to_copper_clearance",
];

/// The minimums of a KiCad project that the document carries, by key.
type Saved<'a> = BTreeMap<&'a str, &'a Value>;

/// What KiCad can report a check as.
const SEVERITIES: [&str; 3] = ["error", "warning", "ignore"];

/// The most check severities we write, and the longest name of a check. KiCad 10.0.9 saves 66.
const MAX_CHECKS: usize = 256;
const MAX_CHECK_NAME: usize = 64;

/// Board collections the project notes name object by object.
const COLLECTIONS: [&str; 3] = ["netclasses", "rules", "differential_pairs"];

fn dropped(notes: &mut Vec<Note>, path: String, message: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

fn derived(notes: &mut Vec<Note>, path: String, message: String) {
    notes.push(Note::new("target.setting_derived", Stage::Encode, message).with_path(path));
}

/// Whether KiCad 10.0.9 takes the two nets as a pair with these sides. It was run as a program on
/// tracks of nets named in many ways, with a rule for `A.inDiffPair('*')`: `USB_P` and `USB_N`,
/// `CLK+` and `CLK-`, `DQ_P7` and `DQ_N7`, and `L_P_0` and `L_N_0` are pairs; `u_p` and `u_n`,
/// `D_P.1` and `D_N.1`, and `MIX+` and `MIX_N` are not.
fn pairs_by_name(positive: &str, negative: &str) -> bool {
    // What stands before the sign, the sign, and the digits and underscores after it.
    fn parts(name: &str) -> Option<(&str, char, &str)> {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
        let tail = name.get(stem.len()..)?;
        let mut before = stem.chars();
        let sign = before.next_back()?;
        Some((before.as_str(), sign, tail))
    }
    match (parts(positive), parts(negative)) {
        (Some((base, up, tail)), Some((other, down, end))) => {
            base == other && tail == end && matches!((up, down), ('P', 'N') | ('+', '-'))
        }
        _ => false,
    }
}

/// A plain file name with a stem, never a path.
fn is_project_file_name(name: &str) -> bool {
    name.strip_suffix(".kicad_pro")
        .is_some_and(|stem| !stem.is_empty())
        && !name.contains(|c: char| c == '/' || c == '\\' || c.is_control())
}

/// Whether a text can name the variable as `${NAME}`. A colon asks for a footprint's field.
fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(|c: char| matches!(c, '$' | '{' | '}' | ':') || c.is_control())
}

/// Project attributes become text variables; the rest of the project is noted.
fn text_variables(
    document: &Document,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<Map<String, Value>, Refusal> {
    let project = &document.project;
    // The ID of the project, like those of classes and rules, is the document's own handle.
    if project.name.is_some() {
        dropped(
            notes,
            "/project/name".into(),
            "We do not know where a KiCad project file holds the project's name, so it is left \
             out",
        );
    }
    let mut variables = Map::new();
    for (name, value) in &project.attributes {
        growth.report(notes)?;
        if is_variable_name(name) {
            variables.insert(name.clone(), Value::String(value.clone()));
        } else {
            dropped(
                notes,
                format!("/project/attributes/{}", escaped(name)),
                "A KiCad text cannot name this attribute as a text variable",
            );
        }
    }
    Ok(variables)
}

/// Notes every field of a written object that has a value and is not in `written`.
fn leftover(
    object: serde_json::Result<Value>,
    written: &[&str],
    path: &str,
    notes: &mut Vec<Note>,
) -> Result<(), Refusal> {
    let value = object.map_err(|_| refuse("Cannot inspect project data"))?;
    for (key, value) in value.as_object().into_iter().flatten() {
        if !written.contains(&key.as_str()) && meaningful(value) {
            dropped(
                notes,
                format!("{path}/{key}"),
                "We do not know where a KiCad project file holds this value, so it is left out",
            );
        }
    }
    Ok(())
}

/// The entry of one class. A value the document does not state is left out.
fn class_entry(
    class: &NetClass,
    name: &str,
    path: &str,
    notes: &mut Vec<Note>,
) -> Result<Value, Refusal> {
    let values = [
        ("clearance", class.clearance),
        ("track_width", class.track_width),
        ("via_diameter", class.via_diameter),
        ("via_drill", class.via_drill),
        ("diff_pair_width", class.diff_pair_width),
        ("diff_pair_gap", class.diff_pair_gap),
    ];
    let mut entry = Map::new();
    entry.insert("name".into(), json!(name));
    let mut accounted = vec!["name"];
    for (key, value) in values {
        accounted.push(key);
        match value {
            Some(value) if value <= MAX_CLASS_VALUE => {
                // Adding zero turns a negative zero into zero.
                entry.insert(key.into(), json!(value + 0.0));
            }
            Some(_) => dropped(
                notes,
                format!("{path}/{key}"),
                "KiCad cannot hold a net class value above 2000 mm",
            ),
            None => {}
        }
    }
    let priority = class.attributes.get(CLASS_PRIORITY);
    if let Some(priority) = priority.and_then(|p| p.parse::<i32>().ok()) {
        entry.insert("priority".into(), json!(priority));
        if class.attributes.len() == 1 {
            accounted.push("attributes");
        }
    }
    leftover(serde_json::to_value(class), &accounted, path, notes)?;
    Ok(Value::Object(entry))
}

/// Gives the class `Default` a clearance when the board states none for it. KiCad 10.0.9 checks no
/// clearance at all between nets of a `Default` class without one, so copper of two nets that
/// touches would pass. The number is the one KiCad uses without that class, or the clearance of
/// the board's own rule when that is smaller.
fn complete_default(entry: &mut Value, clearance: Option<f64>, path: &str, notes: &mut Vec<Note>) {
    let Some(entry) = entry
        .as_object_mut()
        .filter(|e| !e.contains_key("clearance"))
    else {
        return;
    };
    let own = clearance.filter(|c| *c < DEFAULT_CLASS_CLEARANCE);
    let value = own.unwrap_or(DEFAULT_CLASS_CLEARANCE);
    entry.insert("clearance".into(), json!(value));
    let from = if own.is_some() {
        "the clearance of the board's own rule"
    } else {
        "KiCad's own clearance"
    };
    derived(
        notes,
        format!("{path}/clearance"),
        format!(
            "The net class Default states no clearance, and KiCad would then check none. We write \
             {from}, {value} mm"
        ),
    );
}

/// Notes that a class named `Default` without values, which only groups its nets, no longer does:
/// KiCad gives every net that class.
fn shared_default(
    board: &Board,
    (id, class): (&str, &NetClass),
    path: &str,
    notes: &mut Vec<Note>,
) {
    let states = [
        class.clearance,
        class.track_width,
        class.via_diameter,
        class.via_drill,
        class.diff_pair_width,
        class.diff_pair_gap,
    ];
    let outside = board.nets.values().any(|net| !net.classes.contains(id));
    if states.iter().all(Option::is_none) && outside {
        let message = "KiCad gives every net the class Default, so the nets of this class can no \
                       longer be told from the others";
        notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    }
}

/// The class entries, and the KiCad name of each class that has one, by neutral ID. `clearance` is
/// the one the board's rules state for the whole board.
fn classes<'a>(
    board: &'a Board,
    clearance: Option<f64>,
    base: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<(Vec<Value>, BTreeMap<&'a str, &'a str>), Refusal> {
    let mut entries = Vec::new();
    let mut names = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for (id, class) in &board.netclasses {
        growth.report(notes)?;
        let path = format!("{base}/netclasses/{}", escaped(id));
        let name = class.name.as_deref().unwrap_or(id);
        if name.is_empty() {
            dropped(notes, path, "KiCad needs a name for a net class");
        } else {
            taken.insert(name);
            let mut entry = class_entry(class, name, &path, notes)?;
            if name == DEFAULT_CLASS {
                complete_default(&mut entry, clearance, &path, notes);
                shared_default(board, (id, class), &path, notes);
            }
            entries.push(entry);
            names.insert(id.as_str(), name);
        }
    }
    if !taken.contains(DEFAULT_CLASS) {
        // A board minimum cannot lower the clearance of a class, so the class has to state it.
        match clearance.filter(|c| *c < DEFAULT_CLASS_CLEARANCE) {
            Some(clearance) => {
                entries.insert(0, json!({ "name": DEFAULT_CLASS, "clearance": clearance }));
                derived(
                    notes,
                    format!("{base}/netclasses"),
                    format!(
                        "The board has no net class named Default, and KiCad would give it a \
                         clearance of {DEFAULT_CLASS_CLEARANCE} mm. We write that class with the \
                         clearance of the board's own rule, and leave its other values unset"
                    ),
                );
            }
            None => dropped(
                notes,
                format!("{base}/netclasses"),
                "The board has no net class named Default, and KiCad cannot leave it unknown. \
                 KiCad 10 fills in its own: clearance 0.2, track width 0.2, via diameter 0.6, via \
                 drill 0.3, pair width 0.2, and pair gap 0.25 mm",
            ),
        }
    }
    Ok((entries, names))
}

/// Whether every class of a net but `Default` has a priority, so that KiCad has nothing to choose.
fn ordered(board: &Board, net: &str, names: &BTreeMap<&str, &str>) -> bool {
    let classes = board.nets.get(net).into_iter().flat_map(|n| &n.classes);
    classes
        .filter(|id| names.get(id.as_str()) != Some(&DEFAULT_CLASS))
        .all(|id| {
            board
                .netclasses
                .get(id)
                .and_then(|class| class.attributes.get(CLASS_PRIORITY))
                .is_some_and(|p| p.parse::<i32>().is_ok())
        })
}

/// The class names of each net, by exact net name. Each net with a class has a name of its own.
fn assignments(
    board: &Board,
    names: &BTreeMap<&str, &str>,
    base: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<Map<String, Value>, Refusal> {
    let path = |id: &str| format!("{base}/nets/{}/classes", escaped(id));
    let mut joined: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut members = Vec::new();
    let mut bytes: usize = 0;
    for (id, net) in &board.nets {
        growth.report(notes)?;
        if net.net_name.is_empty() {
            if !net.classes.is_empty() {
                dropped(
                    notes,
                    path(id),
                    "KiCad cannot give a net without a name a class",
                );
            }
            continue;
        }
        let own: BTreeSet<&str> = net
            .classes
            .iter()
            .filter_map(|class| names.get(class.as_str()).copied())
            .collect();
        if own.len() < net.classes.len() {
            dropped(
                notes,
                path(id),
                "The net class of this net is missing from the new file, so the net follows the \
                 default rules",
            );
        }
        if !own.is_empty() {
            // The file repeats the name of a class for each of its nets.
            for name in own.iter().chain([&net.net_name.as_str()]) {
                bytes = bytes.saturating_add(name.len());
            }
            growth.room(bytes)?;
            joined.insert(&net.net_name, own.clone());
        }
        members.push((id, own));
    }
    for (id, own) in members {
        growth.report(notes)?;
        if own.len() > 1 && !ordered(board, id, names) {
            dropped(
                notes,
                path(id),
                "The board gives this net's classes no order, and KiCad chooses which one's values \
                 apply. We leave out Default, which KiCad gives every net",
            );
        }
    }
    let assigned = joined.into_iter().map(|(name, mut classes)| {
        // Named beside another class, Default would win over it.
        if classes.len() > 1 {
            classes.remove(DEFAULT_CLASS);
        }
        (name.to_string(), json!(classes))
    });
    Ok(assigned.collect())
}

/// The board file the project belongs to.
struct Written<'a> {
    text: &'a str,
    sizes: Sizes,
}

/// The minimums in [`DESIGN_RULES`], or `None` when the document has no such extension. A key we
/// do not write, or a value KiCad would not keep, is noted.
fn saved_minimums<'a>(
    document: &'a Document,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<Option<Saved<'a>>, Refusal> {
    let Some(extension) = document.extensions.get(DESIGN_RULES) else {
        return Ok(None);
    };
    let base = format!("/extensions/{DESIGN_RULES}");
    let mut saved = Saved::new();
    for (part, value) in extension.value.as_object().into_iter().flatten() {
        // [`saved_severities`] takes the first, and [`encode_project`] the second.
        if part == "severities" || (part == EXTERNAL_FILLETS && value.is_boolean()) {
            continue;
        }
        if part != "minimums" {
            dropped(
                notes,
                format!("{base}/{}", escaped(part)),
                "We do not know where a KiCad project file holds this setting, so it is left \
                 out. Set it in KiCad",
            );
            growth.report(notes)?;
            continue;
        }
        for (key, value) in value.as_object().into_iter().flatten() {
            let kept = value
                .as_f64()
                .is_some_and(|v| (0.0..=MAX_BOARD_MINIMUM).contains(&v));
            if kept && SAVED_MINIMUMS.contains(&key.as_str()) {
                saved.insert(key.as_str(), value);
            } else {
                dropped(
                    notes,
                    format!("{base}/minimums/{}", escaped(key)),
                    "KiCad cannot keep this board-wide minimum, so it is left out. Check the \
                     design rules there",
                );
                growth.report(notes)?;
            }
        }
    }
    Ok(Some(saved))
}

/// The check severities in [`DESIGN_RULES`]. One that names no check or no severity is noted.
fn saved_severities(
    document: &Document,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<Map<String, Value>, Refusal> {
    let stated = document
        .extensions
        .get(DESIGN_RULES)
        .and_then(|extension| extension.value.get("severities"))
        .and_then(Value::as_object);
    let mut severities = Map::new();
    for (check, severity) in stated.into_iter().flatten() {
        let named = !check.is_empty()
            && check.len() <= MAX_CHECK_NAME
            && check.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
        let known = severity.as_str().is_some_and(|s| SEVERITIES.contains(&s));
        if named && known && severities.len() < MAX_CHECKS {
            severities.insert(check.clone(), severity.clone());
        } else {
            dropped(
                notes,
                format!("/extensions/{DESIGN_RULES}/severities/{}", escaped(check)),
                "We cannot set how strongly KiCad reports this check, so KiCad uses its own \
                 setting",
            );
            growth.report(notes)?;
        }
    }
    Ok(severities)
}

/// A value of a board-wide rule, on its way to one of KiCad's board minimums.
struct Minimum<'a> {
    rule: &'a str,
    field: &'static str,
    value: f64,
}

/// The board minimums. Only a rule for the whole board is one; the others are noted. A minimum that
/// no rule states, or that a rule states larger than the smallest object, comes from that object.
/// The neutral format has no rule for the distance from copper to a hole.
///
/// With the minimums of a KiCad project in `saved`, those are the source's own: they go in as they
/// are, a rule that states the same value changes nothing, and we measure no other minimum, because
/// KiCad used its own number for a key the source does not state.
fn minimums(
    board: &Board,
    written: &Written,
    saved: Option<&Saved>,
    base: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<Map<String, Value>, Refusal> {
    let mut stated: BTreeMap<&str, Vec<Minimum>> = BTreeMap::new();
    let own: BTreeMap<&str, Planned> = net_rules::plan(board, growth.budget)?.into_iter().collect();
    for (id, rule) in &board.rules {
        growth.report(notes)?;
        let path = format!("{base}/rules/{}", escaped(id));
        match own.get(id.as_str()) {
            Some(Planned::Written(_)) => {
                derived(
                    notes,
                    path.clone(),
                    "A rule for one net or net class goes into the custom rules file \
                     (.kicad_dru) beside the board. Keep that file there under the board's name"
                        .into(),
                );
                leftover(
                    serde_json::to_value(rule),
                    &["scope", "constraint", "priority", "name"],
                    &path,
                    notes,
                )?;
                continue;
            }
            Some(Planned::Left(why)) => {
                dropped(notes, path, why);
                continue;
            }
            None => {}
        }
        let whole_board = rule.scope.iter().all(|s| matches!(s, Selector::All));
        let mut state = |key, field: &'static str, value: Option<f64>| {
            if let Some(value) = value {
                stated.entry(key).or_default().push(Minimum {
                    rule: id,
                    field,
                    value,
                });
            }
        };
        let smallest_size = rule.constraint.as_board_minimum();
        match &rule.constraint {
            Constraint::Opaque { .. } if smallest_size.is_none() => {
                dropped(
                    notes,
                    path,
                    "A rule written in another program's own rule language is left out. Set it \
                     again in KiCad",
                );
                continue;
            }
            _ if !whole_board => {
                dropped(
                    notes,
                    path,
                    "KiCad's board minimums hold for the whole board, and this rule has a scope",
                );
                continue;
            }
            // The guard above left only the smallest sizes that KiCad has a key for.
            Constraint::Opaque { .. } => {
                if let Some((minimum, min)) = smallest_size {
                    let key = match minimum {
                        BoardMinimum::HoleToHole => sizes::HOLE_TO_HOLE.key,
                        BoardMinimum::AnnularRing => sizes::RING.key,
                    };
                    state(key, "expression", Some(min));
                }
            }
            Constraint::Clearance { min } => state("min_clearance", "min", Some(*min)),
            Constraint::EdgeClearance { min } => {
                state(sizes::EDGE_CLEARANCE.key, "min", Some(*min));
            }
            Constraint::TrackWidth {
                min,
                preferred,
                max,
            } => {
                state(sizes::TRACK_WIDTH.key, "min", *min);
                for (field, value) in [("preferred", preferred), ("max", max)] {
                    if value.is_some() {
                        dropped(
                            notes,
                            format!("{path}/constraint/{field}"),
                            "KiCad's board settings hold only the smallest track width",
                        );
                    }
                }
            }
            Constraint::HoleSize { min, max } => {
                state(sizes::HOLE_SIZE.key, "min", *min);
                if max.is_some() {
                    dropped(
                        notes,
                        format!("{path}/constraint/max"),
                        "KiCad's board settings hold only the smallest hole",
                    );
                }
            }
            Constraint::Via { .. } => {
                dropped(
                    notes,
                    path,
                    "The rule states a via size, and KiCad's board settings hold only the smallest one",
                );
                continue;
            }
            Constraint::DifferentialPair { .. } | Constraint::Length { .. } => {
                dropped(
                    notes,
                    path,
                    "We know no board-wide minimum in KiCad for this kind of rule, so it is \
                     left out. Set it in KiCad",
                );
                continue;
            }
        }
        // A rule that is named after KiCad's setting, as one read from a KiCad project is, keeps
        // its name in that setting.
        let kicads = rule
            .name
            .as_deref()
            .is_some_and(|name| SAVED_MINIMUMS.contains(&name));
        let held: &[&str] = if kicads {
            &["scope", "constraint", "name"]
        } else {
            &["scope", "constraint"]
        };
        leftover(serde_json::to_value(rule), held, &path, notes)?;
    }
    let mut meter = WorkMeter::new(growth.budget);
    let mut smallest = written.sizes.smallest(&mut meter)?.to_vec();
    let distances = distances::measure(written.text, &mut meter)?;
    smallest.push((&sizes::HOLE_CLEARANCE, distances.hole_to_copper));
    smallest.push((&sizes::EDGE_CLEARANCE, distances.copper_to_edge));
    let mut rules = Map::new();
    for (key, minimums) in stated {
        let Some(value) = minimums.first().map(|m| m.value) else {
            continue;
        };
        let own = saved.and_then(|s| s.get(key)).and_then(|v| v.as_f64());
        if own.is_some_and(|own| minimums.iter().all(|m| m.value == own)) {
            continue;
        }
        let refused = if minimums.iter().any(|m| m.value != value) {
            Some("The board's rules state different values, and KiCad holds only one")
        } else if value > MAX_BOARD_MINIMUM {
            Some("KiCad replaces a board minimum above 25 mm with its own default")
        } else {
            let found = smallest.iter().find(|(minimum, _)| minimum.key == key);
            match found.and_then(|(minimum, size)| Some((minimum, (*size)?))) {
                Some((minimum, size)) if size < steps(value) => {
                    let size = millimeters(size);
                    rules.insert(key.into(), json!(size));
                    let message = format!(
                        "The rule asks for at least {value} mm, and the smallest {} on the board \
                         is {size} mm. KiCad has one minimum for the whole board and no \
                         exceptions, so it gets the size measured on the board",
                        minimum.what
                    );
                    for stating in &minimums {
                        let rule = escaped(stating.rule);
                        notes.push(
                            Note::new("target.intent_flattened", Stage::Encode, message.clone())
                                .with_path(format!(
                                    "{base}/rules/{rule}/constraint/{}",
                                    stating.field
                                )),
                        );
                        growth.report(notes)?;
                    }
                }
                _ => {
                    rules.insert(key.into(), json!(value + 0.0));
                }
            }
            None
        };
        if let Some(message) = refused {
            for minimum in minimums {
                let rule = escaped(minimum.rule);
                let path = format!("{base}/rules/{rule}/constraint/{}", minimum.field);
                dropped(notes, path, message);
                growth.report(notes)?;
            }
        }
    }
    if let Some(saved) = saved {
        for (key, value) in saved {
            rules
                .entry((*key).to_string())
                .or_insert_with(|| (*value).clone());
        }
        return Ok(rules);
    }
    for (minimum, size) in smallest {
        let Some(size) = size.filter(|size| *size < steps(minimum.default)) else {
            continue;
        };
        if rules.contains_key(minimum.key) {
            continue;
        }
        let size = millimeters(size);
        rules.insert(minimum.key.into(), json!(size));
        derived(
            notes,
            format!("{base}/rules"),
            format!(
                "The document states no smallest {} for the whole board that KiCad can hold, and \
                 KiCad would ask for {} mm. The project file has {size} mm, the smallest one \
                 measured on the board. It is not a rule of the board's designer",
                minimum.what, minimum.default
            ),
        );
    }
    Ok(rules)
}

/// Adds one board's net classes, their nets, and the board minimums, and notes the rest.
fn electrical(
    id: &str,
    board: &Board,
    written: &Written,
    saved: Option<&Saved>,
    root: &mut Map<String, Value>,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<(), Refusal> {
    let base = format!("/boards/{}", escaped(id));
    let rules = minimums(board, written, saved, &base, growth, notes)?;
    // A project of the source without a class named Default had KiCad's own, not one with its
    // smallest clearance.
    let clearance = match saved {
        Some(_) => None,
        None => rules.get("min_clearance").and_then(Value::as_f64),
    };
    let (entries, names) = classes(board, clearance, &base, growth, notes)?;
    let assignments = assignments(board, &names, &base, growth, notes)?;
    let mut meter = WorkMeter::new(growth.budget);
    for (pair_id, pair) in &board.differential_pairs {
        let name = |net| board.nets.get(net).map(|n| n.net_name.as_str());
        let names = name(&pair.positive).zip(name(&pair.negative));
        // Any number of pairs may name the same two nets.
        let bytes = names.map_or(0, |(p, n)| p.len().saturating_add(n.len()));
        meter.spend((bytes / 64) as u64)?;
        if names.is_some_and(|(positive, negative)| pairs_by_name(positive, negative)) {
            continue;
        }
        dropped(
            notes,
            format!("{base}/differential_pairs/{}", escaped(pair_id)),
            "KiCad will not recognize this differential pair: it pairs nets by name only, where \
             the names differ by P for the positive and N for the negative net, or by + and -, \
             before any digits and underscores at the end; a project file has no other place \
             for a pair",
        );
        growth.report(notes)?;
    }
    if !entries.is_empty() {
        let mut settings = Map::new();
        settings.insert("classes".into(), Value::Array(entries));
        if !assignments.is_empty() {
            settings.insert("netclass_assignments".into(), Value::Object(assignments));
        }
        root.insert("net_settings".into(), Value::Object(settings));
    }
    if !rules.is_empty() {
        root.insert(
            "board".into(),
            json!({ "design_settings": { "rules": rules } }),
        );
    }
    Ok(())
}

/// Puts one of the source's settings beside the minimums, in `board.design_settings`.
fn add_setting(root: &mut Map<String, Value>, key: &str, value: Value) {
    let mut object = root;
    for key in ["board", "design_settings"] {
        let inner = object
            .entry(key.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(inner) = inner.as_object_mut() else {
            return;
        };
        object = inner;
    }
    object.insert(key.into(), value);
}

/// Validates and stages the project file of one board. `file_name` is the name the file will
/// have, such as `controller.kicad_pro`; KiCad takes a board's project from the same stem.
///
/// The notes cover only what belongs in a project file; [`crate::encode`] accounts for the
/// board. Strict mode refuses any inherited or additional loss. Nothing is written to disk.
///
/// The smallest sizes are those of the board as we write it, so this writes the board too. Use
/// [`encode_with_project`] to get both.
pub fn encode_project(
    document: &Document,
    file_name: &str,
    budget: &Budget,
    strict: bool,
) -> Result<Encoded, Refusal> {
    check_request(document, file_name, budget)?;
    let (board, sizes, _) = write_board(document, budget, false, false)?;
    project(document, file_name, budget, strict, &board, sizes)
}

/// The board of [`crate::encode`] and the project file of [`encode_project`], in this order.
pub fn encode_with_project(
    document: &Document,
    file_name: &str,
    budget: &Budget,
    strict: bool,
) -> Result<(Encoded, Encoded), Refusal> {
    let (board, sizes, _) = write_board(document, budget, strict, false)?;
    check_request(document, file_name, budget)?;
    let project = project(document, file_name, budget, strict, &board, sizes)?;
    Ok((board, project))
}

/// The board and the model files of [`crate::encode_with_models`], with the project file of
/// [`encode_project`] between them.
pub fn encode_with_project_and_models(
    document: &Document,
    file_name: &str,
    budget: &Budget,
    strict: bool,
) -> Result<(Encoded, Encoded, Vec<ModelFile>), Refusal> {
    let (board, sizes, files) = write_board(document, budget, strict, true)?;
    check_request(document, file_name, budget)?;
    let project = project(document, file_name, budget, strict, &board, sizes)?;
    Ok((board, project, files))
}

fn check_request(document: &Document, file_name: &str, budget: &Budget) -> Result<(), Refusal> {
    if !is_project_file_name(file_name) {
        return Err(Refusal::new(
            RefusalKind::Usage,
            "kicad.project_name",
            "the project needs a plain file name that ends in .kicad_pro",
        ));
    }
    if !check(document, budget)?.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            "Invalid neutral document",
        ));
    }
    if document.boards.len() != 1 {
        return Err(refuse("Select exactly one board"));
    }
    Ok(())
}

/// The project file of the written `board`, whose smallest objects are `sizes`.
fn project(
    document: &Document,
    file_name: &str,
    budget: &Budget,
    strict: bool,
    board: &Encoded,
    sizes: Sizes,
) -> Result<Encoded, Refusal> {
    let written = Written {
        text: std::str::from_utf8(&board.bytes).map_err(|_| {
            Refusal::new(
                RefusalKind::Internal,
                "kicad.board_text",
                "The written board is not text",
            )
        })?,
        sizes,
    };
    let mut notes = Vec::new();
    let mut growth = Growth {
        budget,
        notes: NoteMeter::default(),
        sizes: Sizes::default(),
        held: Vec::new(),
    };
    // The same new names as in the board, and one of its own for each net class.
    let (nets_named, _) = name_nets(document);
    let (named, renamed) = name_net_classes(&nets_named);
    notes.extend(renamed);
    let variables = text_variables(document, &mut growth, &mut notes)?;
    let mut root = Map::new();
    let saved = saved_minimums(document, &mut growth, &mut notes)?;
    for (id, board) in &named.boards {
        electrical(
            id,
            board,
            &written,
            saved.as_ref(),
            &mut root,
            &mut growth,
            &mut notes,
        )?;
    }
    let severities = saved_severities(document, &mut growth, &mut notes)?;
    if !severities.is_empty() {
        add_setting(&mut root, "rule_severities", Value::Object(severities));
    }
    let fillets = document
        .extensions
        .get(DESIGN_RULES)
        .and_then(|extension| extension.value.get(EXTERNAL_FILLETS));
    if let Some(Value::Bool(allowed)) = fillets {
        add_setting(&mut root, EXTERNAL_FILLETS, Value::Bool(*allowed));
    }
    growth.report(&notes)?;
    if strict
        && notes
            .iter()
            .chain(&document.notes)
            .any(|n| n.severity != Severity::Info)
    {
        return Err(refuse("Strict mode refuses encode or inherited losses"));
    }
    root.insert(
        "meta".into(),
        json!({ "filename": file_name, "version": META_VERSION }),
    );
    if !variables.is_empty() {
        root.insert("text_variables".into(), Value::Object(variables));
    }
    let mut bytes = serde_json::to_vec_pretty(&root).map_err(|_| {
        Refusal::new(
            RefusalKind::Internal,
            "kicad.project_json",
            "Cannot build the project file",
        )
    })?;
    bytes.push(b'\n');
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        bytes.len() as u64,
    )?;
    let notes = dutchman_board_core::gather(notes);
    Ok(Encoded { bytes, notes })
}

/// The notes of a board written together with its project file. The board's own notes on the
/// project, net classes, rules, differential pairs, and the classes of a net give way to the
/// project's notes, which name what is still lost object by object.
pub fn combine_notes(document: &Document, board: Vec<Note>, project: Vec<Note>) -> Vec<Note> {
    let mut covered = vec![
        "/project".to_string(),
        format!("/extensions/{DESIGN_RULES}"),
    ];
    let mut nets = Vec::new();
    for id in document.boards.keys() {
        covered.extend(COLLECTIONS.iter().map(|c| format!("/boards/{id}/{c}")));
        nets.push(format!("/boards/{id}/nets/"));
    }
    let within = |path: &String| {
        let below = |prefix: &String| {
            path.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let classes = |prefix: &String| {
            path.strip_prefix(prefix.as_str())
                .and_then(|rest| rest.strip_suffix("/classes"))
                .is_some_and(|net| !net.contains('/'))
        };
        covered.iter().any(below) || nets.iter().any(classes)
    };
    let mut notes: Vec<Note> = board
        .into_iter()
        .filter_map(|mut note| {
            if note.code != "target.feature_dropped" || note.field_paths.is_empty() {
                return Some(note);
            }
            // One note can tell of several objects. It keeps those the project says nothing of.
            let before = note.field_paths.len();
            note.field_paths.retain(|path| !within(path));
            let gone = before.saturating_sub(note.field_paths.len());
            note.count = note.count.saturating_sub(gone as u64);
            (!note.field_paths.is_empty()).then_some(note)
        })
        .collect();
    notes.extend(project);
    notes
}
