//! tscircuit Circuit JSON reader: a tscircuit board's compiled output into the neutral board
//! model.
//!
//! Circuit JSON is one JSON array of typed elements (`{"type": "pcb_board", ...}`), lengths in
//! millimeters, angles in degrees, Y up, usually centered on the board. Its public description is
//! the README of the `circuit-json` package (ISC license); this reader was written from that
//! description and from boards we generated ourselves (see `tests/boards/README.txt`), tested
//! against circuit-json 0.0.560 as written by tscircuit 0.0.3288. Model references and
//! board colors also follow the public README/type reference cached with circuit-json 0.0.564.
//!
//! What is read: the board outline (rectangle or polygon) and thickness, holes and cutouts, keepouts,
//! plated holes, vias, SMT pads, traces, copper pours, silkscreen text, and component
//! placements. A layer mapping also reads part courtyards. We map the exact names returned by `layers`, after board selection, using
//! the shared layer roles and validation. Empty mappings preserve the original output.
//! Everything else is counted in a [`Note`]; nothing is dropped silently.

use std::collections::BTreeMap;

use board_model::{
    Appearance, Board, Contour, CopperItem, DesignRule, Detection, Graphic, Hole, InputFormat,
    Layer, LayerKind, MaskOpening, Note, Outline, PadShape, Placement, Point, ReadError,
    ReadOutcome, RuleConstraint, Segment, Severity, Side, SurfaceFinish, MAX_INPUT_BYTES,
    PREFERRED_WIDTH_RULE,
};

mod alphabet;
mod courtyard;
mod design;
mod json;
mod keepout;
mod layer_list;
mod layered;
mod loss;
mod mapping;
mod nets;
mod via_span;

use json::Value;

/// The most elements one file may hold before it is refused as hostile.
const MAX_ELEMENTS: usize = 2_000_000;
/// The most points one outline, route or polygon may hold.
const MAX_POINTS: usize = 1_000_000;
/// The most copper layers a board may claim.
const MAX_LAYERS: u64 = 64;
/// The most tscircuit errors copied into notes one by one; the rest are counted.
const MAX_LISTED_ERRORS: usize = 20;
/// The longest value text of a part that we keep.
const MAX_VALUE_BYTES: usize = 256;
/// The fields of a `cad_component` that link a model file, best first.
const MODEL_LINKS: [&str; 6] = [
    "model_obj_url",
    "model_step_url",
    "model_glb_url",
    "model_gltf_url",
    "model_stl_url",
    "model_wrl_url",
];
/// The most 3D models of one part.
const MAX_PART_MODELS: usize = 64;
/// The field of a `source_component`, and of a part, that holds its manufacturer part number.
const PART_NUMBER: &str = "manufacturer_part_number";
/// The most pen strokes all silkscreen texts of a board are drawn with; the rest are counted.
const MAX_TEXT_STROKES: usize = 2_000_000;
/// The most bytes of names that a read copies onto the items that carry them. A file states a
/// part's or a net's name once, and every stroke, pad, and track of it repeats the name.
const MAX_COPIED_NAME_BYTES: usize = 128 << 20;
/// The most characters one silkscreen text may hold.
const MAX_TEXT_CHARS: usize = 100_000;
/// The most bytes of all texts of a board that we draw. A text is drawn before its strokes can be
/// counted, so texts past the stroke budget would still take their time.
const MAX_TEXT_BYTES: usize = 4_000_000;
/// The most element types that notes name; the rest are counted together.
const MAX_KINDS: usize = 1000;
/// The most characters of a name, and of an error's text, that a note repeats.
const MAX_NOTE_NAME: usize = 200;
const MAX_NOTE_TEXT: usize = 2000;
/// The note that counts the characters of silkscreen texts that we cannot draw.
const NO_GLYPH: &str = "text characters tscircuit's alphabet has no glyph for (left blank)";
/// Lengths larger than this (mm) are refused as not a real board.
const MAX_LENGTH: f64 = 100_000.0;

/// The solder mask of tscircuit's own 3D view (`#0f4f30`), opaque over the board.
const VIEW_MASK: board_model::Color = board_model::Color {
    r: 0x0f,
    g: 0x4f,
    b: 0x30,
    opacity: Some(1.0),
};
/// The solder mask over copper (masked traces and pours) in tscircuit's own 3D view: a lighter
/// green (`#17613b`).
const VIEW_MASK_OVER_COPPER: board_model::Color = board_model::Color {
    r: 0x17,
    g: 0x61,
    b: 0x3b,
    opacity: Some(1.0),
};
/// The copper of tscircuit's view (`#ffe066`), which shows through the mask over a pour.
const VIEW_COPPER: board_model::Color = board_model::Color {
    r: 0xff,
    g: 0xe0,
    b: 0x66,
    opacity: None,
};
/// The silkscreen tscircuit's view prints on a light mask: near-black.
const VIEW_SILKSCREEN_ON_LIGHT: board_model::Color = board_model::Color {
    r: 0x11,
    g: 0x18,
    b: 0x27,
    opacity: None,
};
/// The silkscreen of tscircuit's own 3D view: white.
const VIEW_SILKSCREEN: board_model::Color = board_model::Color {
    r: 0xff,
    g: 0xff,
    b: 0xff,
    opacity: None,
};
/// The surface finish name that gives the pads of tscircuit's own 3D view (`#ffe066`); the
/// package builder knows it.
pub const VIEW_FINISH: &str = "tscircuit view";

/// The tscircuit Circuit JSON format.
#[derive(Clone, Copy, Debug, Default)]
pub struct CircuitJson;

impl InputFormat for CircuitJson {
    fn id(&self) -> &'static str {
        "tscircuit_circuit_json"
    }

    fn name(&self) -> &'static str {
        "tscircuit Circuit JSON (.circuit.json)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        // `.tsx` is a tscircuit source; the command compiles it to Circuit JSON first.
        &["circuit.json", "tsx"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = extension.is_some_and(|e| {
            e.eq_ignore_ascii_case("circuit.json") || e.eq_ignore_ascii_case("tsx")
        });
        let text = String::from_utf8_lossy(head);
        let looks = text.trim_start().starts_with('[')
            && (text.contains("\"type\":\"source_")
                || text.contains("\"type\": \"source_")
                || text.contains("\"type\":\"pcb_")
                || text.contains("\"type\": \"pcb_"));
        match (looks, named) {
            (true, _) => Detection::Yes,
            (false, true) => Detection::MaybeByName,
            (false, false) => Detection::No,
        }
    }

    fn lists_layers(&self) -> bool {
        true
    }

    fn layers(&self, bytes: &[u8]) -> Result<Vec<board_model::LayerListing>, ReadError> {
        layer_list::list(bytes, None)
    }

    fn read_mapped(
        &self,
        bytes: &[u8],
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        self.read_board_mapped(bytes, None, mapping)
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        self.read_board(bytes, None)
    }
}

impl CircuitJson {
    /// Reads one board, selected by its one-based index in file order.
    pub fn read_board(&self, bytes: &[u8], board: Option<&str>) -> Result<ReadOutcome, ReadError> {
        let (elements, notes) = board_elements(parse(bytes)?, board)?;
        let mut result = Reader::default().read(&elements)?;
        result.notes.extend(notes);
        Ok(result)
    }

    /// [`Self::read_board`] for a design file: it also keeps what a finished board does not show.
    /// Courtyards, fabrication and other notes, solder paste openings, and copper text go on
    /// layers of their own, and a round or slotted hole stays a drilled hole.
    pub fn read_design(&self, bytes: &[u8], board: Option<&str>) -> Result<ReadOutcome, ReadError> {
        let (elements, notes) = board_elements(parse(bytes)?, board)?;
        let reader = Reader {
            design: true,
            ..Reader::default()
        };
        let mut result = reader.read(&elements)?;
        result.notes.extend(notes);
        Ok(result)
    }

    /// [`Self::read_design`] with explicit roles for the names returned by [`Self::layers_of_board`].
    /// All that is not on a mapped layer is as without the mapping ([`board_model::map_design`]).
    pub fn read_design_mapped(
        &self,
        bytes: &[u8],
        board: Option<&str>,
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        let mut result = self.read_design(bytes, board)?;
        if !mapping.0.is_empty() {
            if mapping.names_by_name("outline") {
                return Err(mapping::outline_keeps_its_role());
            }
            let listed = self.layers_of_board(bytes, board)?;
            let names = mapping::SILKSCREEN.map(|(read, listed)| (read.into(), listed.into()));
            let how = board_model::DesignMapping {
                listed_names: names.into_iter().collect(),
                paste_moves: false,
            };
            board_model::map_design(&mut result, &listed, mapping, how)?;
        }
        Ok(result)
    }

    /// Reads the selected board with explicit roles for the names returned by `layers`.
    pub fn read_board_mapped(
        &self,
        bytes: &[u8],
        board: Option<&str>,
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        let (elements, notes) = board_elements(parse(bytes)?, board)?;
        let mut result = Reader::default().read(&elements)?;
        result.notes.extend(notes);
        if !mapping.0.is_empty() {
            let listed = layer_list::rows(&elements, &result.board);
            let (courtyards, total) = courtyard::read(&elements);
            courtyard::add(
                &mut result.board.layers,
                &mut result.board.graphics,
                &courtyards,
                &mut NameCopies::default(),
            )?;
            mapping::apply(&mut result, &listed, mapping)?;
            courtyard::recount(&mut result, &courtyards, total);
        }
        Ok(result)
    }

    /// Lists the layers of one board, selected as [`Self::read_board`] selects it.
    pub fn layers_of_board(
        &self,
        bytes: &[u8],
        board: Option<&str>,
    ) -> Result<Vec<board_model::LayerListing>, ReadError> {
        layer_list::list(bytes, board)
    }
}

/// The file's elements, within the input limits.
fn parse(bytes: &[u8]) -> Result<Vec<Value>, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    board_model::input_limits::check_json(bytes)?;
    let elements =
        json::elements(bytes).map_err(|e| ReadError::Invalid(format!("not JSON: {e}")))?;
    let Some(elements) = elements else {
        return Err(ReadError::Invalid(
            "Circuit JSON is a list of elements".into(),
        ));
    };
    if elements.len() > MAX_ELEMENTS {
        return Err(ReadError::Invalid(format!(
            "more than {MAX_ELEMENTS} elements"
        )));
    }
    Ok(elements)
}

/// The place of each board by its ID, so that an element finds its board without a search
/// through all of them. The first board of an ID has it.
fn board_ids<'a>(boards: &[&'a Value]) -> BTreeMap<&'a str, usize> {
    let mut ids = BTreeMap::new();
    for (i, board) in boards.iter().enumerate() {
        if let Some(id) = text(board, "pcb_board_id") {
            ids.entry(id).or_insert(i);
        }
    }
    ids
}

// Membership comes from our CC0 panel export: board and hole subcircuit_id values match.
// Nested subcircuits follow source_group.parent_subcircuit_id. Linked geometry may inherit
// membership from its pcb_component_id.
//
// The elements of the other boards are let go, so that nothing is held twice.
fn board_elements(
    mut elements: Vec<Value>,
    selection: Option<&str>,
) -> Result<(Vec<Value>, Vec<Note>), ReadError> {
    let boards: Vec<_> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("pcb_board"))
        .collect();
    let choices = (1..=boards.len())
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let index = match selection {
        None => 0,
        Some(name) => name
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .filter(|i| *i < boards.len())
            .ok_or_else(|| {
                ReadError::Invalid(format!(
                    "unknown board {name}; choices: {choices} (one-based indices)"
                ))
            })?,
    };
    let chosen = boards
        .get(index)
        .ok_or_else(|| ReadError::Invalid("no pcb_board element".into()))?;
    if boards.len() == 1 {
        return Ok((elements, Vec::new()));
    }
    let roots: BTreeMap<_, _> = boards
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((text(e, "subcircuit_id")?, i)))
        .collect();
    let parents: BTreeMap<_, _> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("source_group"))
        .filter_map(|e| Some((text(e, "subcircuit_id")?, text(e, "parent_subcircuit_id")?)))
        .collect();
    let components: BTreeMap<_, _> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("pcb_component"))
        .filter_map(|e| Some((text(e, "pcb_component_id")?, text(e, "subcircuit_id")?)))
        .collect();
    let ids = board_ids(&boards);
    let owner = |e: &Value| {
        if let Some(id) = text(e, "pcb_board_id") {
            return ids.get(id).copied();
        }
        let mut sub = text(e, "subcircuit_id")
            .or_else(|| text(e, "pcb_component_id").and_then(|id| components.get(id).copied()));
        // Bound malformed cycles and hostile hierarchy depth.
        for _ in 0..64 {
            let id = sub?;
            if let Some(i) = roots.get(id) {
                return Some(*i);
            }
            sub = parents.get(id).copied();
        }
        None
    };
    let mut unowned = 0usize;
    let mut excluded = 0usize;
    let kept: Vec<bool> = elements
        .iter()
        .map(|e| {
            let kind = text(e, "type").unwrap_or("");
            if kind == "pcb_board" {
                return std::ptr::eq(e, *chosen);
            }
            if kind == "pcb_panel" {
                return false;
            }
            match owner(e) {
                Some(i) if i == index => true,
                Some(_) => {
                    excluded = excluded.saturating_add(1);
                    false
                }
                None if kind.starts_with("pcb_") || kind.starts_with("cad_") => {
                    unowned = unowned.saturating_add(1);
                    false
                }
                None => true,
            }
        })
        .collect();
    let notes = vec![
        Note {
            severity: Severity::Info,
            message: format!(
                "Circuit JSON panel boards: {choices}; read board {} ({}); use --board INDEX to choose another. Coordinates retain their panel positions.",
                index.saturating_add(1),
                text(chosen, "pcb_board_id").unwrap_or("no id")
            ),
        },
        Note {
            severity: Severity::Dropped,
            message: format!(
                "We omitted pcb_panel records (no panel substrate), {excluded} elements of other boards, and {unowned} unassigned PCB/CAD elements; shared source metadata is retained."
            ),
        },
    ];
    let mut kept = kept.into_iter();
    elements.retain(|_| kept.next().unwrap_or(false));
    elements.shrink_to_fit();
    Ok((elements, notes))
}

// ---------------------------------------------------------------------------------------------
// Small readers for JSON values
// ---------------------------------------------------------------------------------------------

/// The model file that a `cad_component` links, if any.
fn model_link(cad: &Value) -> Option<&str> {
    MODEL_LINKS
        .iter()
        .find_map(|key| text(cad, key).filter(|url| !url.trim().is_empty()))
}

/// The start of a text, for a note: a file may hold very long ones, and repeat them.
fn brief(text: &str, most: usize) -> &str {
    let end = text.char_indices().nth(most).map(|(at, _)| at);
    end.and_then(|at| text.get(..at)).unwrap_or(text)
}

fn text<'a>(e: &'a Value, key: &str) -> Option<&'a str> {
    e.get(key).and_then(Value::as_str)
}

/// A length in mm: a number, or a string with a unit ("2mm", "100mil", "0.1in").
fn length_of(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let s = s.trim();
            let (num, factor) = if let Some(n) = s.strip_suffix("mm") {
                (n, 1.0)
            } else if let Some(n) = s.strip_suffix("cm") {
                (n, 10.0)
            } else if let Some(n) = s.strip_suffix("um").or_else(|| s.strip_suffix("\u{b5}m")) {
                (n, 0.001)
            } else if let Some(n) = s.strip_suffix("mil") {
                (n, 0.0254)
            } else if let Some(n) = s.strip_suffix("in") {
                (n, 25.4)
            } else {
                (s, 1.0)
            };
            num.trim().parse::<f64>().ok()? * factor
        }
        _ => return None,
    };
    (n.is_finite() && n.abs() <= MAX_LENGTH).then_some(n)
}

fn length(e: &Value, key: &str) -> Option<f64> {
    e.get(key).and_then(length_of)
}

/// The length of a side or a diameter: above zero.
fn size(e: &Value, key: &str) -> Option<f64> {
    length(e, key).filter(|v| *v > 0.0)
}

/// `default_nominal_trace_width` of a `pcb_board` as the board's design rule.
fn preferred_width(board: &Value) -> Option<DesignRule> {
    let width = size(board, "default_nominal_trace_width")?;
    Some(DesignRule {
        name: "default_nominal_trace_width".into(),
        kind: PREFERRED_WIDTH_RULE.into(),
        board_wide: true,
        enabled: true,
        constraint: Some(RuleConstraint::TrackWidth {
            min: None,
            preferred: Some(width),
            max: None,
        }),
        ..DesignRule::default()
    })
}

/// An angle in degrees: a number, or a string like "90deg" or "1.5rad" (`rotation` of the
/// definitions' units).
fn angle(e: &Value, key: &str) -> Option<f64> {
    let v = e.get(key)?;
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let s = s.trim();
            match s.strip_suffix("rad") {
                Some(radians) => radians.trim().parse::<f64>().ok()?.to_degrees(),
                None => s.trim_end_matches("deg").trim().parse::<f64>().ok()?,
            }
        }
        _ => return None,
    };
    (n.is_finite() && n.abs() <= 3600.0).then_some(n)
}

fn point_of(v: &Value) -> Option<Point> {
    Some(Point {
        x: length(v, "x")?,
        y: length(v, "y")?,
    })
}

fn point(e: &Value, key: &str) -> Option<Point> {
    e.get(key).and_then(point_of)
}

/// `x`/`y` fields of the element itself.
fn xy(e: &Value) -> Option<Point> {
    point_of(e)
}

fn points(e: &Value, key: &str) -> Option<Vec<Point>> {
    let list = e.get(key)?.as_array()?;
    if list.len() > MAX_POINTS {
        return None;
    }
    list.iter().map(point_of).collect()
}

// ---------------------------------------------------------------------------------------------
// Plane shapes
// ---------------------------------------------------------------------------------------------

fn rotate(p: Point, about: Point, deg: f64) -> Point {
    let (s, c) = deg.to_radians().sin_cos();
    let (dx, dy) = (p.x - about.x, p.y - about.y);
    Point {
        x: about.x + dx * c - dy * s,
        y: about.y + dx * s + dy * c,
    }
}

fn polygon(points: &[Point]) -> Contour {
    let segments = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| Segment::Line { from: *a, to: *b })
        .collect();
    Contour { segments }
}

fn circle(center: Point, radius: f64) -> Contour {
    Contour {
        segments: vec![Segment::Arc {
            center,
            radius,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    }
}

/// A rectangle centered on `center`, turned by `rotation` degrees, with rounded corners when
/// `corner` is above zero.
fn rect(center: Point, width: f64, height: f64, rotation: f64, corner: f64) -> Contour {
    let (hw, hh) = (width / 2.0, height / 2.0);
    let r = corner.min(hw.min(hh)).max(0.0);
    let at = |x: f64, y: f64| {
        rotate(
            Point {
                x: center.x + x,
                y: center.y + y,
            },
            center,
            rotation,
        )
    };
    if r <= 1e-9 {
        return polygon(&[at(-hw, -hh), at(hw, -hh), at(hw, hh), at(-hw, hh)]);
    }
    let mut segments = Vec::new();
    // Counter-clockwise from the bottom edge; each corner is a quarter arc.
    let corners = [
        ((hw - r, -hh + r), -90.0),
        ((hw - r, hh - r), 0.0),
        ((-hw + r, hh - r), 90.0),
        ((-hw + r, -hh + r), 180.0),
    ];
    let mut previous: Option<Point> = None;
    for ((cx, cy), start) in corners {
        let c = at(cx, cy);
        let a0 = start + rotation;
        let from = Point {
            x: c.x + r * a0.to_radians().cos(),
            y: c.y + r * a0.to_radians().sin(),
        };
        if let Some(p) = previous {
            segments.push(Segment::Line { from: p, to: from });
        }
        segments.push(Segment::Arc {
            center: c,
            radius: r,
            start_deg: a0,
            end_deg: a0 + 90.0,
            clockwise: false,
        });
        let a1 = (a0 + 90.0).to_radians();
        previous = Some(Point {
            x: c.x + r * a1.cos(),
            y: c.y + r * a1.sin(),
        });
    }
    if let (
        Some(p),
        Some(Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        }),
    ) = (previous, segments.first())
    {
        let to = Point {
            x: center.x + radius * start_deg.to_radians().cos(),
            y: center.y + radius * start_deg.to_radians().sin(),
        };
        segments.push(Segment::Line { from: p, to });
    }
    Contour { segments }
}

/// A pill (a rectangle with fully round ends) of the given width and height.
fn pill(center: Point, width: f64, height: f64, rotation: f64) -> Contour {
    rect(center, width, height, rotation, width.min(height) / 2.0)
}

// ---------------------------------------------------------------------------------------------
// The reader
// ---------------------------------------------------------------------------------------------

/// Counts the bytes of the names that a read copies (see [`MAX_COPIED_NAME_BYTES`]).
#[derive(Default)]
struct NameCopies(usize);

impl NameCopies {
    fn add(&mut self, name: &str, copies: usize) -> Result<(), ReadError> {
        self.0 = self.0.saturating_add(name.len().saturating_mul(copies));
        if self.0 > MAX_COPIED_NAME_BYTES {
            return Err(ReadError::Invalid(
                "names are too long for the number of items that carry them".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Reader {
    /// Whether to keep what only a design file shows (see [`CircuitJson::read_design`]).
    design: bool,
    notes: Vec<Note>,
    /// Counted things not read, by description.
    skipped: BTreeMap<String, usize>,
    /// Elements with a missing or unusable field, by type.
    unusable: BTreeMap<String, usize>,
    /// Counted things read that may not be as the source means them, by description.
    assumed: BTreeMap<String, usize>,
    copied: NameCopies,
    /// The bytes of the texts drawn so far (see [`MAX_TEXT_BYTES`]).
    text_bytes: usize,
}

impl Reader {
    fn skip(&mut self, what: &str) {
        self.skip_many(what, 1);
    }

    fn skip_many(&mut self, what: &str, count: usize) {
        if count > 0 {
            let n = self.skipped.entry(what.to_string()).or_default();
            *n = n.saturating_add(count);
        }
    }

    /// Skips an element of a type we do not know, whose name comes from the file.
    fn skip_kind(&mut self, kind: &str, what: &str) {
        let what = format!("{} {what}", brief(kind, MAX_NOTE_NAME));
        if self.skipped.len() < MAX_KINDS || self.skipped.contains_key(&what) {
            self.skip(&what);
        } else {
            self.skip("elements of other types omitted");
        }
    }

    /// Whether the text of this element may still be drawn; its bytes are counted.
    fn text_fits(&mut self, e: &Value) -> bool {
        let bytes = text(e, "text").map_or(0, str::len);
        self.text_bytes = self.text_bytes.saturating_add(bytes);
        self.text_bytes <= MAX_TEXT_BYTES
    }

    fn assume(&mut self, what: &str) {
        let n = self.assumed.entry(what.to_string()).or_default();
        *n = n.saturating_add(1);
    }

    fn bad(&mut self, kind: &str) {
        let mut kind = brief(kind, MAX_NOTE_NAME);
        if self.unusable.len() >= MAX_KINDS && !self.unusable.contains_key(kind) {
            kind = "other";
        }
        let n = self.unusable.entry(kind.to_string()).or_default();
        *n = n.saturating_add(1);
    }

    fn read(mut self, elements: &[Value]) -> Result<ReadOutcome, ReadError> {
        let of = |t: &str| {
            elements
                .iter()
                .filter(move |e| text(e, "type") == Some(t))
                .collect::<Vec<_>>()
        };

        self.notes.extend(loss::notes(elements));

        // The board.
        let boards = of("pcb_board");
        let board = boards
            .first()
            .ok_or_else(|| ReadError::Invalid("no pcb_board element".into()))?;
        if boards.len() > 1 {
            self.notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} more board(s) in this file (a panel?) were omitted; only the first",
                    boards.len().saturating_sub(1)
                ),
            });
        }
        let outer = match points(board, "outline") {
            Some(p) if p.len() >= 3 => polygon(&p),
            _ => {
                let center = point(board, "center").unwrap_or_default();
                let width = length(board, "width");
                let height = length(board, "height");
                match (width, height) {
                    (Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                        if given(board, "outline")
                            .is_some_and(|v| v.as_array().is_none_or(|list| !list.is_empty()))
                        {
                            self.assume("board outline(s) omitted, with fewer than three points or a point that cannot be read: the board is drawn as the rectangle of its width and height");
                        }
                        rect(center, w, h, 0.0, 0.0)
                    }
                    _ => {
                        return Err(ReadError::Invalid(
                            "the board has neither an outline nor a width and height".into(),
                        ));
                    }
                }
            }
        };
        let thickness = length(board, "thickness").filter(|t| *t > 0.0);
        let stated_count = board.get("num_layers").and_then(Value::as_u64);
        // The definitions give a board 4 layers when it says nothing. We take that only when an
        // element names an inner layer.
        let inner_named = || {
            elements.iter().any(|e| {
                let named = |v: &Value| layer_name(v).is_some_and(|n| n.starts_with("inner"));
                named(e)
                    || e.get("route")
                        .and_then(Value::as_array)
                        .is_some_and(|route| route.iter().any(named))
            })
        };
        let copper_count = stated_count
            .unwrap_or_else(|| {
                let count = if inner_named() { 4 } else { 2 };
                self.assume(if count == 4 {
                    "board(s) without num_layers that name an inner layer: read with 4 copper layers"
                } else {
                    "board(s) without num_layers: read with 2 copper layers, not the definitions' default of 4"
                });
                count
            })
            .clamp(1, MAX_LAYERS);

        // Layers: copper top, inner1.., bottom; then the two silkscreens.
        let mut layers = Vec::new();
        let mut layer_index: BTreeMap<String, usize> = BTreeMap::new();
        let mut add_layer = |name: String, kind: LayerKind, side: Option<Side>| {
            layer_index.insert(name.clone(), layers.len());
            layers.push(Layer {
                name,
                kind,
                side,
                // tscircuit gives no stack-up (copper thickness, layer depth) in Circuit JSON.
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            });
        };
        add_layer("top".into(), LayerKind::Copper, Some(Side::Top));
        for i in 1..copper_count.saturating_sub(1) {
            add_layer(format!("inner{i}"), LayerKind::Copper, None);
        }
        if copper_count > 1 {
            add_layer("bottom".into(), LayerKind::Copper, Some(Side::Bottom));
        }
        let silk_top = layers.len();
        layers.push(Layer {
            name: "top silkscreen".into(),
            kind: LayerKind::Silkscreen,
            side: Some(Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        let silk_bottom = layers.len();
        layers.push(Layer {
            name: "bottom silkscreen".into(),
            kind: LayerKind::Silkscreen,
            side: Some(Side::Bottom),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        let multi = layers.len();
        layers.push(Layer {
            name: "all copper layers".into(),
            kind: LayerKind::Copper,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        let copper_thickness = 0.035;
        if board.get("copper_weight").is_some() {
            self.skip("copper_weight (no unit or field definition in the public Circuit JSON PcbBoard type)");
        }
        let stack_height = thickness.unwrap_or(1.6);
        for (i, layer) in layers
            .iter_mut()
            .take(usize::try_from(copper_count).unwrap_or(64))
            .enumerate()
        {
            layer.position = Some(board_model::StackPosition {
                depth: (stack_height - copper_thickness).max(0.0) * i as f64
                    / copper_count.saturating_sub(1).max(1) as f64,
                thickness: copper_thickness,
            });
        }
        self.notes.push(Note { severity: Severity::Info, message: "Circuit JSON stack: copper depths spread evenly through the board; unspecified copper weight uses 0.035 mm copper".into() });
        self.notes.push(Note { severity: Severity::Info, message: "Circuit JSON unspecified or unrecognized appearance uses the look of tscircuit's own 3D view: solder mask #0f4f30 (opaque, #17613b over copper), pads #ffe066, bare board #c9a26e, silkscreen #ffffff, board edge #386f50; silkscreen text in tscircuit's own stroke alphabet".into() });
        if let Some(material) = text(board, "material") {
            // The definitions give a board without a material "fr4" (pcb_board.ts), so only
            // another material is lost.
            let (severity, kept) = if material.eq_ignore_ascii_case("fr4") {
                (
                    Severity::Info,
                    "the name is not kept: a file without a material means fr4",
                )
            } else {
                (
                    Severity::Dropped,
                    "the material is not kept: we hold a material only on a sheet of the stack, \
                     and this file lists no sheets",
                )
            };
            self.notes.push(Note {
                severity,
                message: format!(
                    "Circuit JSON board material: {}; substrate uses the default FR4 appearance, \
                     and {kept}",
                    brief(material, MAX_NOTE_NAME)
                ),
            });
        }
        let copper_layer = |name: Option<&str>| name.and_then(|n| layer_index.get(n).copied());

        let mut cutouts = Vec::new();
        let mut copper = Vec::new();
        // Mask openings that are not a pad grown evenly: uneven SMT pad margins and the bare
        // ring tscircuit's view draws round a covered hole with a margin.
        let mut mask_openings = Vec::new();
        // The knockout silkscreen texts of a design read, and the `pcb_component` each names.
        let mut texts = Vec::new();
        let mut text_parts: Vec<Option<&str>> = Vec::new();
        // Pen strokes drawn for silkscreen texts so far (see [`MAX_TEXT_STROKES`]).
        let mut text_strokes = 0usize;
        // The errors of tscircuit that have a note of their own.
        let mut listed_errors = 0usize;
        let mut graphics = Vec::new();
        let mut components = Vec::new();
        // The source component and `pcb_component` of each of those, for their CAD components.
        let mut cad_owners = Vec::new();

        // Names of components, by source id.
        let names: BTreeMap<&str, &str> = of("source_component")
            .iter()
            .filter_map(|e| Some((text(e, "source_component_id")?, text(e, "name")?)))
            .collect();
        // The kind of each source component (`simple_led`, `simple_resistor`, ...).
        let kinds: BTreeMap<&str, &str> = of("source_component")
            .iter()
            .filter_map(|e| Some((text(e, "source_component_id")?, text(e, "ftype")?)))
            .collect();
        // The value of each part, as the file displays it: `display_value`, or else what a
        // resistor or capacitor displays.
        let values: BTreeMap<&str, &str> = of("source_component")
            .iter()
            .filter_map(|e| {
                let typed = match text(e, "ftype") {
                    Some("simple_resistor") => text(e, "display_resistance"),
                    Some("simple_capacitor") => text(e, "display_capacitance"),
                    Some("simple_inductor") => text(e, "display_inductance"),
                    _ => None,
                };
                let value = text(e, "display_value").or(typed)?;
                Some((text(e, "source_component_id")?, value))
            })
            .collect();
        // The manufacturer part number of each source component.
        let part_numbers: BTreeMap<&str, &str> = of("source_component")
            .iter()
            .filter_map(|e| {
                let number = text(e, "manufacturer_part_number").filter(|n| !n.is_empty())?;
                Some((text(e, "source_component_id")?, number))
            })
            .collect();
        let footprints: BTreeMap<&str, &str> = of("cad_component")
            .iter()
            .filter_map(|e| Some((text(e, "pcb_component_id")?, text(e, "footprinter_string")?)))
            .collect();

        let key = |p: Point| {
            (
                if p.x == 0.0 { 0 } else { p.x.to_bits() },
                if p.y == 0.0 { 0 } else { p.y.to_bits() },
            )
        };
        let explicit_vias: std::collections::BTreeSet<_> = of("pcb_via")
            .into_iter()
            .filter(|e| via_sizes(e).is_some())
            .filter_map(|e| xy(e).map(key))
            .collect();
        // The nets of route vias that stand for an explicit `pcb_via`, by place.
        let mut route_via_nets = BTreeMap::new();
        let plugged = board.get("default_via_plugged").and_then(Value::as_bool) == Some(true);
        let protection = board_model::ViaProtection {
            plugged: [plugged.then_some(true); 2],
            ..Default::default()
        };
        // The SMT pads by their element's ID, for the solder paste of a design read.
        let mut smt_pads: Vec<(Option<&str>, usize)> = Vec::new();
        // The pads that a design read may join into one (see [`layered`]).
        let mut stacked: Vec<layered::Drawn> = Vec::new();
        let mut keepouts = Vec::new();
        let mut pours = 0usize;
        let copper_nets = nets::CopperNets::new(elements);
        let mut reused_vias = 0usize;
        let pin_names = nets::PinNames::new(elements);
        // A pad's part, by the pad's own element: two pads may share a place, and a polygon pad
        // gives none.
        let owners: BTreeMap<_, _> = of("pcb_component")
            .into_iter()
            .filter_map(|e| {
                Some((
                    text(e, "pcb_component_id")?,
                    text(e, "source_component_id").and_then(|id| names.get(id).copied())?,
                ))
            })
            .collect();
        let ports: BTreeMap<_, _> = of("pcb_port")
            .into_iter()
            .filter_map(|e| Some((text(e, "pcb_port_id")?, text(e, "pcb_component_id")?)))
            .collect();
        let owner_of = |e: &Value| {
            text(e, "pcb_component_id")
                .or_else(|| text(e, "pcb_port_id").and_then(|id| ports.get(id).copied()))
                .and_then(|id| owners.get(id).copied())
        };
        let component_ids: std::collections::BTreeSet<_> = of("pcb_component")
            .into_iter()
            .filter_map(|e| text(e, "pcb_component_id"))
            .collect();
        // The part of a silkscreen drawing or text, or why it has none although it names one.
        // An empty name means no part.
        let silk_part = |e: &Value| {
            let part = owner_of(e);
            let why = match given(e, "pcb_component_id") {
                Some(id) if part.is_none() && id.as_str() != Some("") => Some(
                    if id.as_str().is_some_and(|id| component_ids.contains(id)) {
                        "silkscreen element(s) of a pcb_component without a named source component: drawn without an owner"
                    } else {
                        "silkscreen element(s) whose pcb_component_id names no pcb_component: drawn without an owner"
                    },
                ),
                _ => None,
            };
            (part, why)
        };
        for e in elements {
            let Some(kind) = text(e, "type") else {
                self.bad("element without a type");
                continue;
            };
            let copper_start = copper.len();
            if matches!(
                kind,
                "pcb_smtpad"
                    | "pcb_plated_hole"
                    | "pcb_hole"
                    | "pcb_cutout"
                    | "pcb_copper_pour"
                    | "pcb_component"
            ) && [
                "ccw_rotation",
                "rotation",
                "rect_ccw_rotation",
                "hole_ccw_rotation",
            ]
            .iter()
            .any(|k| given(e, k).is_some() && angle(e, k).is_none())
            {
                self.assume(
                    "element(s) with a rotation that is not a usable angle: read as not turned",
                );
            }
            match kind {
                "pcb_board" => {}
                "pcb_port" => {}
                "pcb_hole" => match hole_contour(e, 0.0) {
                    Some(c) => {
                        // A design read drills a round or slotted hole instead.
                        if !self.design || design::drill(e).is_none() {
                            cutouts.push(c);
                        }
                        // tscircuit's view leaves a ring of bare board `soldermask_margin`
                        // wide round a hole that is covered with mask, on both faces.
                        if let Some(ring) = covered_margin(e)
                            .filter(|m| *m > 0.0)
                            .and_then(|m| hole_contour(e, m))
                        {
                            for side in [Side::Top, Side::Bottom] {
                                mask_openings.push(MaskOpening {
                                    side,
                                    contour: ring.clone(),
                                    holes: Vec::new(),
                                });
                            }
                        }
                    }
                    None => self.bad(kind),
                },
                "pcb_cutout" => match cutout_contour(e) {
                    Some(c) => cutouts.push(c),
                    None if text(e, "shape") == Some("path") => self.skip(
                        "path cutout(s) omitted: the definitions do not say how the ends and joints of a slot along a path look",
                    ),
                    None => self.bad(kind),
                },
                "pcb_plated_hole" => match plated_hole(e, multi) {
                    Some(pad) => {
                        let listed = e.get("layers").and_then(Value::as_array);
                        let lists = |name: &str| {
                            listed.is_some_and(|l| {
                                l.iter().any(|v| {
                                    v.as_str().or_else(|| text(v, "name")) == Some(name)
                                })
                            })
                        };
                        if listed.is_some_and(|l| !l.is_empty())
                            && copper_count > 1
                            && !(lists("top") && lists("bottom"))
                        {
                            self.assume("plated hole(s) whose layers leave out an outer layer: drawn on every copper layer");
                        }
                        stacked.push(layered::Drawn {
                            element: e,
                            index: copper.len(),
                            surface: false,
                        });
                        copper.push(pad);
                    }
                    None => self.bad(kind),
                },
                "pcb_via" => match (xy(e), via_sizes(e)) {
                    (Some(at), Some((diameter, drill))) => copper.push(CopperItem::Via {
                        protection,
                        net: None,
                        at,
                        diameter,
                        drill,
                        // Open (drill visible) unless the via or the board tents it, as in
                        // tscircuit's view; an open via's opening is the via itself.
                        tented: via_tenting(e, board),
                        mask_expansion: [Some(0.0), Some(0.0)],
                        layers: via_span::read(e, &copper_layer).unwrap_or_else(|| {
                            self.skip(via_span::UNUSABLE);
                            None
                        }),
                    }),
                    _ => self.bad(kind),
                },
                "pcb_smtpad" => match smt_pad(e, copper_layer(layer_name(e))) {
                    Some((pad, opening)) => {
                        smt_pads.push((text(e, "pcb_smtpad_id"), copper.len()));
                        stacked.push(layered::Drawn {
                            element: e,
                            index: copper.len(),
                            surface: true,
                        });
                        copper.push(pad);
                        let side = match layer_name(e) {
                            Some("top") => Some(Side::Top),
                            Some("bottom") => Some(Side::Bottom),
                            _ => None,
                        };
                        if let (Some(contour), Some(side)) = (opening, side) {
                            mask_openings.push(MaskOpening {
                                side,
                                contour,
                                holes: Vec::new(),
                            });
                        }
                    }
                    None => self.bad(kind),
                },
                "pcb_trace" => match traces(e, board, &copper_layer) {
                    Some(Route {
                        tracks,
                        vias,
                        partial,
                        lost,
                    }) => {
                        for what in lost {
                            self.assume(what);
                        }
                        copper.extend(tracks);
                        // The trace's net, looked up once for all vias of its route.
                        let mut trace_net: Option<Option<String>> = None;
                        for (i, mut via) in vias.into_iter().enumerate() {
                            match &mut via {
                                CopperItem::Via { at, .. } if explicit_vias.contains(&key(*at)) => {
                                    reused_vias = reused_vias.saturating_add(1);
                                    let net = trace_net
                                        .get_or_insert_with(|| copper_nets.resolve(e).0);
                                    if let Some(net) = net.clone() {
                                        self.copied.add(&net, 1)?;
                                        route_via_nets.insert(key(*at), net);
                                    }
                                }
                                CopperItem::Via {
                                    protection: stated, ..
                                } => {
                                    *stated = protection;
                                    copper.push(via);
                                    if partial.contains(&i) {
                                        self.assume("trace route via(s) that join an inner layer: read as through, since a route does not say how deep the hole goes");
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    None => self.bad(kind),
                },
                "pcb_copper_pour" => {
                    match (pour_contour(e), copper_layer(layer_name(e))) {
                        (Some((contour, holes)), Some(layer)) => {
                            pours = pours.saturating_add(1);
                            // A pour not covered with mask is bare copper, as in tscircuit's view.
                            let side = match layer_name(e) {
                                Some("top") => Some(Side::Top),
                                Some("bottom") => Some(Side::Bottom),
                                _ => None,
                            };
                            if let (Some(side), Some(false)) = (
                                side,
                                e.get("covered_with_solder_mask").and_then(Value::as_bool),
                            ) {
                                mask_openings.push(MaskOpening {
                                    side,
                                    contour: contour.clone(),
                                    holes: holes.clone(),
                                });
                            }
                            copper.push(CopperItem::Region {
                                layer,
                                contour,
                                holes,
                                net: None,
                            })
                        }
                        _ => self.bad(kind),
                    }
                }
                "pcb_silkscreen_text" => {
                    let name = layer_name(e);
                    if text_strokes > MAX_TEXT_STROKES || !self.text_fits(e) {
                        self.skip("silkscreen texts past the stroke budget");
                        continue;
                    }
                    let bottom = name == Some("bottom");
                    let layer = if bottom { silk_bottom } else { silk_top };
                    match silk_text(e, layer, bottom) {
                        Some((mut silk, missing)) => {
                            if !matches!(name, Some("top" | "bottom")) {
                                self.assume("silkscreen element(s) that name neither the top nor the bottom layer: drawn on the top");
                            }
                            let (part, why) = silk_part(e);
                            if let Some(why) = why {
                                self.assume(why);
                            }
                            for what in std::mem::take(&mut silk.assumed) {
                                self.assume(what);
                            }
                            if e.get("is_knockout").and_then(Value::as_bool) == Some(true) {
                                if self.design {
                                    texts.push(design::knockout(e, layer, bottom));
                                    text_parts.push(text(e, "pcb_component_id"));
                                    self.skip(design::KNOCKOUT);
                                    continue;
                                }
                                self.skip("knockout silkscreen texts (drawn as plain ink)");
                            }
                            set_owner(&mut self.copied, &mut silk.graphics, part)?;
                            self.skip_many(NO_GLYPH, missing);
                            text_strokes = text_strokes.saturating_add(silk.graphics.len());
                            if text_strokes > MAX_TEXT_STROKES {
                                self.skip("silkscreen texts past the stroke budget");
                            } else {
                                graphics.extend(silk.graphics);
                            }
                        }
                        None => self.bad(kind),
                    }
                }
                "pcb_silkscreen_line"
                | "pcb_silkscreen_path"
                | "pcb_silkscreen_rect"
                | "pcb_silkscreen_circle"
                | "pcb_silkscreen_oval"
                | "pcb_silkscreen_pill" => {
                    let name = layer_name(e);
                    let layer = if name == Some("bottom") {
                        silk_bottom
                    } else {
                        silk_top
                    };
                    match silk_graphics(e, kind, layer) {
                        Some(mut silk) => {
                            if !matches!(name, Some("top" | "bottom")) {
                                self.assume("silkscreen element(s) that name neither the top nor the bottom layer: drawn on the top");
                            }
                            let (part, why) = silk_part(e);
                            if let Some(why) = why {
                                self.assume(why);
                            }
                            set_owner(&mut self.copied, &mut silk.graphics, part)?;
                            for what in silk.dropped {
                                self.skip(what);
                            }
                            for what in silk.assumed {
                                self.assume(what);
                            }
                            graphics.extend(silk.graphics);
                        }
                        None => self.bad(kind),
                    }
                }
                "pcb_silkscreen_graphic" => {
                    self.skip("pcb_silkscreen_graphic elements (their shape is not documented)")
                }
                "pcb_component" => {
                    let designator =
                        text(e, "source_component_id").and_then(|s| names.get(s).copied());
                    let Some(designator) = designator else {
                        self.skip("pcb_component elements without a named source component");
                        // Vias and other placed items carry a pcb_component without a name.
                        continue;
                    };
                    let mut value = text(e, "source_component_id")
                        .and_then(|s| values.get(s).copied())
                        .unwrap_or_default();
                    // Many parts may name one source component, so we bound what each copies.
                    if value.len() > MAX_VALUE_BYTES {
                        self.skip("part value texts longer than 256 bytes omitted");
                        value = "";
                    }
                    // A file that generates no body for the part may still name its footprint,
                    // in `pcb_component.ts` metadata.
                    let footprint = text(e, "pcb_component_id")
                        .and_then(|id| footprints.get(id).copied())
                        .or_else(|| {
                            e.get("metadata")?
                                .get("kicad_footprint")?
                                .get("footprintName")?
                                .as_str()
                        })
                        .unwrap_or_default();
                    let source_kind = text(e, "source_component_id")
                        .and_then(|s| kinds.get(s).copied())
                        .unwrap_or_default();
                    for name in [designator, footprint, source_kind] {
                        self.copied.add(name, 1)?;
                    }
                    let mut properties = BTreeMap::new();
                    if let Some(number) = text(e, "source_component_id")
                        .and_then(|s| part_numbers.get(s).copied())
                    {
                        if number.len() > MAX_VALUE_BYTES {
                            self.skip("part number texts longer than 256 bytes omitted");
                        } else {
                            self.copied.add(number, 1)?;
                            properties.insert(PART_NUMBER.to_string(), number.to_string());
                        }
                    }
                    let at = point(e, "center");
                    if at.is_some() {
                        cad_owners.push((
                            text(e, "source_component_id").unwrap_or_default(),
                            text(e, "pcb_component_id"),
                        ));
                    }
                    match at {
                        Some(at) => components.push(Placement {
                            designator: designator.to_string(),
                            footprint: footprint.to_string(),
                            at,
                            rotation_deg: angle(e, "rotation").unwrap_or(0.0),
                            side: if layer_name(e) == Some("bottom") {
                                Side::Bottom
                            } else {
                                Side::Top
                            },
                            models: Vec::new(),
                            models_hidden: false,
                            footprint_library: None,
                            hidden_models: Vec::new(),
                            source_kind: source_kind.to_string(),
                            // Named by `pcb_component.ts` of the definitions; absent is placed.
                            fitted: e.get("do_not_place").and_then(Value::as_bool) != Some(true),
                            height: None,
                            comment: value.to_string(),
                            properties,
                        }),
                        None => self.bad(kind),
                    }
                }
                "pcb_keepout" => match keepout::read(e, &copper_layer) {
                    Some(mut read) => {
                        for what in read.lost {
                            self.skip(what);
                        }
                        let part = owner_of(e);
                        if part.is_none()
                            && given(e, "pcb_component_id").is_some_and(|id| id.as_str() != Some(""))
                        {
                            self.assume("keepout(s) whose pcb_component_id names no part with a name: read without a part");
                        }
                        self.copied.add(part.unwrap_or_default(), 1)?;
                        read.keepout.owner = part.map(str::to_owned);
                        keepouts.push(read.keepout);
                    }
                    None => self.skip("pcb_keepout element(s) of a shape or layers we cannot read, omitted"),
                },
                k if self.design && design::takes(k) => {}
                "pcb_solder_paste" => {
                    self.skip("solder paste openings (not part of the board model)")
                }
                "pcb_courtyard_rect"
                | "pcb_courtyard_outline"
                | "pcb_courtyard_circle"
                | "pcb_courtyard_polygon"
                | "pcb_courtyard_pill" => self.skip(courtyard::LEFT_OUT),
                k if k.starts_with("pcb_fabrication_note") => {
                    self.skip("fabrication notes (not part of the board model)")
                }
                k if k.ends_with("_error") => {
                    if listed_errors < MAX_LISTED_ERRORS {
                        listed_errors = listed_errors.saturating_add(1);
                        let message = brief(text(e, "message").unwrap_or(k), MAX_NOTE_TEXT);
                        self.notes.push(Note {
                            severity: Severity::Warning,
                            message: format!("tscircuit reported: {message}"),
                        });
                    } else {
                        self.skip("more errors tscircuit reported");
                    }
                }
                k if k.starts_with("pcb_") => {
                    self.skip_kind(k, "elements omitted (not supported yet)");
                }
                k if k == "cad_component"
                    || k.starts_with("source_")
                    || k.starts_with("schematic_") => {}
                _ => self.skip_kind(kind, "elements (not part of the board model)"),
            }
            if copper.len() > copper_start {
                let (name, unresolved) = copper_nets.resolve(e);
                if unresolved {
                    self.skip("copper item(s) whose net link could not be resolved to one named source net: the net is omitted");
                }
                let pin = pin_names.of(e);
                let part = owner_of(e);
                let items = copper.len().saturating_sub(copper_start);
                for name in [name.as_deref(), pin.as_deref(), part]
                    .into_iter()
                    .flatten()
                {
                    self.copied.add(name, items)?;
                }
                for item in copper.iter_mut().skip(copper_start) {
                    if let CopperItem::Pad { number, owner, .. }
                    | CopperItem::PolygonPad { number, owner, .. } = item
                    {
                        number.clone_from(&pin);
                        *owner = part.map(str::to_owned);
                    }
                    match item {
                        CopperItem::Track { net, .. }
                        | CopperItem::TrackArc { net, .. }
                        | CopperItem::Pad { net, .. }
                        | CopperItem::PolygonPad { net, .. }
                        | CopperItem::Via { net, .. }
                        | CopperItem::Region { net, .. } => *net = name.clone(),
                    }
                }
            }
        }

        // A via that a route and an explicit element both give takes the route's net when the
        // element links none.
        for item in &mut copper {
            if let CopperItem::Via { at, net, .. } = item {
                if net.is_none() {
                    *net = route_via_nets.get(&key(*at)).cloned();
                    self.copied.add(net.as_deref().unwrap_or_default(), 1)?;
                }
            }
        }
        if pours > 0 {
            self.notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{pours} copper pour(s) are fixed copper: Circuit JSON gives no fill settings"
                ),
            });
        }
        if !texts.is_empty() {
            let parts = cad_owners.iter().enumerate();
            let parts: BTreeMap<&str, usize> = parts
                .filter_map(|(index, (_, pcb))| Some(((*pcb)?, index)))
                .collect();
            for (text, part) in texts.iter_mut().zip(&text_parts) {
                text.component = part.and_then(|id| parts.get(id).copied());
            }
        }
        let mut pad_paste = BTreeMap::new();
        if self.design {
            let count = usize::try_from(copper_count).unwrap_or(0);
            layered::merge(
                &mut self,
                elements,
                (&stacked, count),
                &mut copper,
                &mut smt_pads,
            );
            design::add(
                &mut self,
                elements,
                design::Parts {
                    owners: &owners,
                    smt_pads: &smt_pads,
                    multi,
                    layers: &mut layers,
                    copper: &mut copper,
                    graphics: &mut graphics,
                    pad_paste: &mut pad_paste,
                },
            )?;
        }

        // A part may have several CAD components, one for each of its models. Each goes to one
        // part only: the one it names, or else the first of its source component. A CAD
        // component without a model link has no model to give away.
        let placed: std::collections::BTreeSet<&str> =
            cad_owners.iter().filter_map(|(_, pcb)| *pcb).collect();
        let mut by_part: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
        let mut by_source: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
        for cad in of("cad_component") {
            if model_link(cad).is_none() {
                continue;
            }
            let source = text(cad, "source_component_id").unwrap_or_default();
            match text(cad, "pcb_component_id").filter(|id| placed.contains(id)) {
                Some(pcb) => by_part.entry(pcb).or_default().push(cad),
                None if !source.is_empty() => by_source.entry(source).or_default().push(cad),
                None => self.skip("3D models that belong to no placed part omitted"),
            }
        }
        for (part, (source, pcb)) in components.iter_mut().zip(cad_owners) {
            let mut own = pcb.and_then(|id| by_part.remove(id)).unwrap_or_default();
            // Only parts and CAD components that name a source component meet by it.
            own.extend(by_source.remove(source).unwrap_or_default());
            for _ in MAX_PART_MODELS..own.len() {
                self.skip("3D models past the first 64 of a part omitted");
            }
            own.truncate(MAX_PART_MODELS);
            for cad in own {
                // Preserve OBJ then STEP preference; new mesh formats follow.
                // Empty optional fields must not hide a later usable mesh URL.
                if let Some(file) = model_link(cad) {
                    self.copied.add(file, 2)?;
                    // CAD placement can differ from the pad envelope's center and angle.
                    // Express its frame relative to the neutral component frame.
                    let position = point(cad, "position").unwrap_or(part.at);
                    let rotation = cad.get("rotation");
                    let gltf_frame = ["model_glb_url", "model_gltf_url"]
                        .into_iter()
                        .any(|k| text(cad, k) == Some(file));
                    let rz = rotation
                        .and_then(|r| angle(r, "z"))
                        .unwrap_or(part.rotation_deg);
                    let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
                    let dx = position.x - part.at.x;
                    let dy = position.y - part.at.y;
                    let side = if part.side == Side::Bottom { -1.0 } else { 1.0 };
                    let origin = cad.get("model_origin_position");
                    let ox = origin.and_then(|p| length(p, "x")).unwrap_or(0.0);
                    let oy = origin.and_then(|p| length(p, "y")).unwrap_or(0.0)
                        * if text(cad, "model_stl_url") == Some(file) {
                            -1.0
                        } else {
                            1.0
                        };
                    let oz = origin.and_then(|p| length(p, "z")).unwrap_or(0.0);
                    // Without angles, the converter turns a glTF model on the bottom half
                    // round about Y, and any other about X.
                    let flip = rotation.is_none() && part.side == Side::Bottom;
                    let half_turn = |yes: bool| if yes { 180.0 } else { 0.0 };
                    let rx = rotation
                        .and_then(|r| angle(r, "x"))
                        .unwrap_or_else(|| half_turn(flip && !gltf_frame));
                    let ry = rotation
                        .and_then(|r| angle(r, "y"))
                        .unwrap_or_else(|| half_turn(flip && gltf_frame));
                    // circuit-json-to-gltf 0.0.169 and tscircuit's 3D viewer turn a model
                    // about Z first, then Y, then X: Rx Ry Rz in board coordinates.
                    let mut columns = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
                    let turns = [(2, rz), (1, ry), (0, rx), (2, -part.rotation_deg)];
                    for column in &mut columns {
                        for (axis, degrees) in turns {
                            let (s, c) = degrees.to_radians().sin_cos();
                            let [x, y, z] = *column;
                            *column = match axis {
                                0 => [x, c * y - s * z, s * y + c * z],
                                1 => [c * x + s * z, y, -s * x + c * z],
                                _ => [c * x - s * y, s * x + c * y, z],
                            };
                        }
                        column[1] *= side;
                        column[2] *= side;
                    }
                    let [x, y, z] = columns;
                    let horizontal = x[0].hypot(x[1]);
                    let local_rotation = if horizontal > 1e-10 {
                        [
                            y[2].atan2(z[2]).to_degrees(),
                            (-x[2]).atan2(horizontal).to_degrees(),
                            x[1].atan2(x[0]).to_degrees(),
                        ]
                    } else {
                        [
                            0.0,
                            (-x[2]).atan2(horizontal).to_degrees(),
                            (-y[0]).atan2(y[1]).to_degrees(),
                        ]
                    };
                    let mut origin = [ox, oy, oz];
                    for (axis, degrees) in local_rotation.into_iter().enumerate() {
                        let (s, c) = degrees.to_radians().sin_cos();
                        let [x, y, z] = origin;
                        origin = match axis {
                            0 => [x, c * y - s * z, s * y + c * z],
                            1 => [c * x + s * z, y, -s * x + c * z],
                            _ => [c * x - s * y, s * x + c * y, z],
                        };
                    }
                    let face = side * thickness.unwrap_or(1.6) / 2.0;
                    let elevation = cad
                        .get("position")
                        .and_then(|p| length(p, "z"))
                        .map_or(0.0, |z| side * (z - face));
                    part.models.push(board_model::ModelRef {
                        name: file.into(),
                        source: board_model::ModelSource::External {
                            file: file.strip_prefix("file://").unwrap_or(file).into(),
                            checksum: None,
                        },
                        offset: [
                            cos * dx + sin * dy - origin[0],
                            side * (-sin * dx + cos * dy) - origin[1],
                            elevation - origin[2],
                        ],
                        rotation_deg: local_rotation,
                        scale: [length(cad, "model_unit_to_mm_scale_factor")
                            .filter(|s| *s > 0.0)
                            .unwrap_or(1.0); 3],
                        color: None,
                        opacity: None,
                    });
                }
            }
        }
        for _ in by_part
            .into_values()
            .chain(by_source.into_values())
            .flatten()
        {
            self.skip("3D models that belong to no placed part omitted");
        }
        if reused_vias > 0 {
            self.notes.push(Note {
                severity: Severity::Info,
                message: format!("{reused_vias} trace-route via reference(s) reuse an explicit pcb_via and its drill dimensions"),
            });
        }
        let ovals = elements
            .iter()
            .filter(|e| {
                matches!(
                    text(e, "type"),
                    Some("pcb_plated_hole" | "pcb_hole" | "pcb_silkscreen_oval")
                ) && (text(e, "shape") == Some("oval")
                    || text(e, "hole_shape") == Some("oval")
                    || text(e, "type") == Some("pcb_silkscreen_oval"))
            })
            .count();
        if ovals > 0 {
            self.notes.push(Note {
                severity: Severity::Warning,
                message: format!("{ovals} oval element(s) approximated by pill contours; elliptical walls and copper differ from tscircuit's view"),
            });
        }
        let open_vias = copper
            .iter()
            .filter(|item| matches!(item, CopperItem::Via { tented, .. } if tented.contains(&Some(false))))
            .count();
        if open_vias > 0 {
            self.notes.push(Note {
                severity: Severity::Info,
                message: format!("{open_vias} Circuit JSON via(s) drawn with exposed drills on a face that neither the via nor the board tents, as tscircuit's view draws them"),
            });
        }
        let modelled = components.iter().filter(|p| p.models.is_empty()).count();
        if modelled > 0 {
            self.notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{modelled} component(s) have no 3D model in the Circuit JSON (tscircuit \
                     builds them only when it exports); placed without models"
                ),
            });
        }
        for (what, count) in std::mem::take(&mut self.skipped) {
            self.notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} {what}"),
            });
        }
        for (what, count) in std::mem::take(&mut self.assumed) {
            self.notes.push(Note {
                severity: Severity::Warning,
                message: format!("{count} {what}"),
            });
        }
        for (kind, count) in std::mem::take(&mut self.unusable) {
            self.notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{count} {kind} element(s) with a missing or unusable field were omitted"
                ),
            });
        }

        // These lists grew item by item, which leaves room for up to as many items again.
        copper.shrink_to_fit();
        mask_openings.shrink_to_fit();
        graphics.shrink_to_fit();
        Ok(ReadOutcome {
            board: Board {
                name: text(board, "name").unwrap_or_default().into(),
                thickness,
                layers,
                outline: Outline { outer, cutouts },
                copper,
                mask_openings,
                graphics,
                texts,
                components,
                keepouts,
                pad_paste,
                appearance: {
                    // tscircuit's own 3D view: a dark green mask (opaque, over the board),
                    // white silkscreen and yellow-gold pads, unless the board names its own.
                    let look = view_look(board);
                    let (mask, over_copper, over_pour) =
                        (look.mask, look.over_copper, look.over_pour);
                    let silk = look.silkscreen;
                    let finish = SurfaceFinish {
                        process: VIEW_FINISH.into(),
                        material: String::new(),
                        color: None,
                        thickness: None,
                    };
                    Appearance {
                        // Only what the board names is its own; the rest is the view's.
                        color_words: color_words(board),
                        top_solder_mask: Some(mask),
                        bottom_solder_mask: Some(mask),
                        top_silkscreen: Some(silk),
                        bottom_silkscreen: Some(silk),
                        finish_names: Default::default(),
                        top_finish: Some(finish.clone()),
                        bottom_finish: Some(finish),
                        top_mask_over_copper: Some(over_copper),
                        bottom_mask_over_copper: Some(over_copper),
                        top_mask_over_pour: Some(over_pour),
                        bottom_mask_over_pour: Some(over_pour),
                        board_edge: look.edge,
                        line_styles: Default::default(),
                        default_colors: true,
                        view_colors: false,
                        matte_mask: false,
                    }
                },
                // tscircuit's view opens the mask exactly over an uncovered pad or via.
                solder_mask_expansion: Some(0.0),
                design_rules: preferred_width(board).into_iter().collect(),
                ..Board::default()
            },
            notes: self.notes,
            models: Vec::new(),
            fonts: Vec::new(),
        })
    }
}

/// A hole's outline, grown by `by` mm on every side (0 for the hole itself).
fn hole_contour(e: &Value, by: f64) -> Option<Contour> {
    let at = xy(e)?;
    let grow = 2.0 * by;
    match text(e, "hole_shape").unwrap_or("circle") {
        "circle" => Some(circle(at, size(e, "hole_diameter")? / 2.0 + by)),
        "square" => {
            let d = size(e, "hole_diameter")? + grow;
            Some(rect(at, d, d, 0.0, by))
        }
        "rect" => Some(rect(
            at,
            size(e, "hole_width")? + grow,
            size(e, "hole_height")? + grow,
            angle(e, "ccw_rotation").unwrap_or(0.0),
            by,
        )),
        "oval" | "pill" | "rotated_pill" => Some(pill(
            at,
            size(e, "hole_width")? + grow,
            size(e, "hole_height")? + grow,
            angle(e, "ccw_rotation").unwrap_or(0.0),
        )),
        _ => None,
    }
}

/// The largest solder mask margin used, in mm; a larger one is taken as a mistake.
const MAX_MASK_MARGIN: f64 = 2.0;

/// `soldermask_margin` of an element covered with solder mask (`is_covered_with_solder_mask`),
/// which is what tscircuit's own view reads it for; `None` for an uncovered element.
fn covered_margin(e: &Value) -> Option<f64> {
    covered(e).then(|| margin(e, "soldermask_margin").unwrap_or(0.0))
}

fn covered(e: &Value) -> bool {
    e.get("is_covered_with_solder_mask")
        .and_then(Value::as_bool)
        == Some(true)
}

/// A mask margin field, within the usable range.
fn margin(e: &Value, key: &str) -> Option<f64> {
    length(e, key).filter(|m| m.abs() <= MAX_MASK_MARGIN)
}

/// Whether each face (top, bottom) of a via is tented: the via's own `tented_on_top` /
/// `tented_on_bottom`, else its `is_tented`, else the board's `default_via_tented_on_top` /
/// `default_via_tented_on_bottom`, else open, as tscircuit's view decides.
fn via_tenting(e: &Value, board: &Value) -> [Option<bool>; 2] {
    let flag = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool);
    ["top", "bottom"].map(|side| {
        Some(
            flag(e, &format!("tented_on_{side}"))
                .or_else(|| flag(e, "is_tented"))
                .or_else(|| flag(board, &format!("default_via_tented_on_{side}")))
                .unwrap_or(false),
        )
    })
}

fn cutout_contour(e: &Value) -> Option<Contour> {
    match text(e, "shape")? {
        "rect" => Some(rect(
            point(e, "center")?,
            size(e, "width")?,
            size(e, "height")?,
            angle(e, "rotation").unwrap_or(0.0),
            length(e, "corner_radius").unwrap_or(0.0),
        )),
        "circle" => Some(circle(point(e, "center")?, size(e, "radius")?)),
        "polygon" => {
            let p = points(e, "points")?;
            (p.len() >= 3).then(|| polygon(&p))
        }
        _ => None,
    }
}

/// A glyph's pen paths in its unit box (X right, Y down); `None` for a character the alphabet
/// does not have.
fn glyph(c: char) -> Option<Vec<Vec<Point>>> {
    let (_, path) = alphabet::GLYPHS.iter().find(|(g, _)| *g == c)?;
    Some(
        path.split('M')
            .filter_map(|run| {
                let points: Option<Vec<Point>> = run
                    .split('L')
                    .map(|pair| {
                        let mut n = pair.split_whitespace().map(str::parse::<f64>);
                        Some(Point {
                            x: n.next()?.ok()?,
                            y: n.next()?.ok()?,
                        })
                    })
                    .collect();
                points.filter(|p| !p.is_empty())
            })
            .collect(),
    )
}

/// Where the letters of the one-line text `line` lie when its `anchor_alignment` is
/// `bottom_left`, as [`silk_text`] draws them, both as shares of the font size: how far right of
/// the anchor the pen line of the first letter's left end is, and how far above the anchor the
/// pen line is that the letters stand on ([`alphabet::BASELINE`]). A letter that reaches below
/// that line lifts it.
///
/// `None` for a text that starts with a space, has a line break, has a character without a
/// glyph, or draws nothing.
pub fn bottom_left_letters(line: &str) -> Option<(f64, f64)> {
    if line.starts_with(char::is_whitespace)
        || line.contains(['\n', '\r'])
        || line.contains("\\n")
        || line.chars().count() > MAX_TEXT_CHARS
    {
        return None;
    }
    let mut lowest: Option<f64> = None;
    for c in line.chars() {
        match glyph(c) {
            Some(runs) => {
                for p in runs.iter().flatten() {
                    lowest = Some(lowest.map_or(p.y, |low| low.max(p.y)));
                }
            }
            None if c.is_whitespace() => {}
            None => return None,
        }
    }
    let half_pen = alphabet::STROKE_WIDTH_RATIO / 2.0;
    Some((half_pen, lowest? - alphabet::BASELINE + half_pen))
}

/// The height of the capitals that [`silk_text`] draws, pen line to pen line, as a share of the
/// font size.
pub const SILK_CAPITAL: f64 = alphabet::BASELINE - alphabet::CAP_TOP;
/// Its pen width, as a share of the font size.
pub const SILK_PEN: f64 = alphabet::STROKE_WIDTH_RATIO;
/// Its distance between lines, as a share of the font size.
pub const SILK_LINE: f64 = alphabet::LINE_HEIGHT_RATIO;

/// The length of the pen lines of the longest line of `content` as [`silk_text`] draws it, as a
/// share of the font size. `None` for a text with a character without a glyph, one that draws
/// nothing along its lines, and one that is too long.
pub fn silk_length(content: &str) -> Option<f64> {
    if content.chars().count() > MAX_TEXT_CHARS {
        return None;
    }
    let mut longest = 0.0f64;
    for line in content.split('\n') {
        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        for (i, c) in line.chars().filter(|&c| c != '\r').enumerate() {
            match glyph(c) {
                Some(runs) => {
                    for p in runs.iter().flatten() {
                        let x = i as f64 * alphabet::ADVANCE_RATIO + p.x;
                        left = left.min(x);
                        right = right.max(x);
                    }
                }
                None if c.is_whitespace() => {}
                None => return None,
            }
        }
        longest = longest.max(right - left);
    }
    (longest > 0.0).then_some(longest)
}

/// Gives every drawing of one silkscreen element its part.
fn set_owner(
    copied: &mut NameCopies,
    graphics: &mut [Graphic],
    part: Option<&str>,
) -> Result<(), ReadError> {
    copied.add(part.unwrap_or_default(), graphics.len())?;
    for graphic in graphics {
        let (Graphic::Area { owner, .. }
        | Graphic::Line { owner, .. }
        | Graphic::Arc { owner, .. }
        | Graphic::Path { owner, .. }) = graphic;
        *owner = part.map(str::to_owned);
    }
    Ok(())
}

/// The anchors of `NinePointAnchor.ts` of the definitions.
const ANCHORS: [&str; 9] = [
    "top_left",
    "top_center",
    "top_right",
    "center_left",
    "center",
    "center_right",
    "bottom_left",
    "bottom_center",
    "bottom_right",
];

/// Silkscreen text as tscircuit's view draws it: the pen strokes of [`alphabet`], the pen
/// [`alphabet::STROKE_WIDTH_RATIO`] of `font_size` wide, every character
/// [`alphabet::ADVANCE_RATIO`] of it apart, lines [`alphabet::LINE_HEIGHT_RATIO`] of it apart
/// (each line placed by `anchor_alignment` within the widest), the ink's bounds placed on the
/// anchor by `anchor_alignment`, turned `ccw_rotation` about it and mirrored when `is_mirrored`
/// says so, or else on the bottom. `font_size` is 0.2 mm when absent, as in
/// `pcb_silkscreen_text.ts` of the definitions. Returns the strokes with what the element says
/// that we do not draw as given, and the number of characters with no glyph (left blank).
fn silk_text(e: &Value, layer: usize, bottom: bool) -> Option<(Silk, usize)> {
    let at = point(e, "anchor_position")?;
    stroke_text(e, at, 0.2, layer, bottom)
}

/// [`silk_text`] anchored at `at`, `default_size` high when the element gives no `font_size`.
fn stroke_text(
    e: &Value,
    at: Point,
    default_size: f64,
    layer: usize,
    bottom: bool,
) -> Option<(Silk, usize)> {
    let mut silk = Silk::default();
    // A line break is a bare LF, a CR LF pair (a file written on Windows) or the two characters
    // backslash and n; none of them leaves a carriage return in a line.
    let content = text(e, "text")?.replace("\\n", "\n").replace("\r\n", "\n");
    if content.chars().count() > MAX_TEXT_CHARS {
        return None;
    }
    if given(e, "font").is_some_and(|v| v.as_str() != Some("tscircuit2024")) {
        silk.assumed.push(
            "silkscreen text(s) that name a font other than tscircuit2024: drawn in tscircuit2024",
        );
    }
    if given(e, "is_knockout").is_some_and(|v| !v.is_boolean()) {
        silk.assumed.push(
            "silkscreen text(s) with an is_knockout that is not true or false: drawn as plain ink",
        );
    }
    let stated_size = given(e, "font_size");
    let size = stated_size.and_then(length_of).unwrap_or(default_size);
    if stated_size.is_some_and(|v| length_of(v).is_none()) {
        silk.assumed
            .push("silkscreen text(s) with a font_size that is not a length: drawn 0.2 mm high");
    }
    if size <= 0.0 {
        return None;
    }
    let pen = size * alphabet::STROKE_WIDTH_RATIO;
    let advance = size * alphabet::ADVANCE_RATIO;
    let line_pitch = size * alphabet::LINE_HEIGHT_RATIO;
    let stated_align = given(e, "anchor_alignment");
    let known = stated_align
        .and_then(Value::as_str)
        .filter(|a| ANCHORS.contains(a));
    if stated_align.is_some() && known.is_none() {
        silk.assumed.push("silkscreen text(s) with an anchor_alignment that is not one of the nine anchors: drawn centered on the anchor");
    }
    let align = known.unwrap_or("center");
    let lines: Vec<Vec<char>> = content.split('\n').map(|l| l.chars().collect()).collect();
    let width = |l: &Vec<char>| l.len() as f64 * advance;
    let widest = lines.iter().map(width).fold(0.0, f64::max);
    // Strokes in the text's own frame: X right, Y down from the first line's top.
    let mut strokes: Vec<(Point, Point)> = Vec::new();
    let mut missing = 0usize;
    for (row, line) in lines.iter().enumerate() {
        let start = if align.ends_with("left") {
            0.0
        } else if align.ends_with("right") {
            widest - width(line)
        } else {
            (widest - width(line)) / 2.0
        };
        let top = row as f64 * line_pitch;
        for (i, c) in line.iter().enumerate() {
            let left = start + pen / 2.0 + i as f64 * advance;
            match glyph(*c) {
                Some(runs) => {
                    for run in runs {
                        let at = |p: &Point| Point {
                            x: left + p.x * size,
                            y: top + p.y * size,
                        };
                        match run.as_slice() {
                            [only] => strokes.push((at(only), at(only))),
                            _ => strokes.extend(run.windows(2).filter_map(|w| match w {
                                [a, b] => Some((at(a), at(b))),
                                _ => None,
                            })),
                        }
                    }
                }
                None if c.is_whitespace() => {}
                None => missing = missing.saturating_add(1),
            }
        }
    }
    // The ink's bounds (the pen included), or the text box when there is no ink.
    let (x0, y0, x1, y1) = if strokes.is_empty() {
        let height = size + lines.len().saturating_sub(1) as f64 * line_pitch;
        (0.0, 0.0, widest + pen, height + pen)
    } else {
        strokes.iter().flat_map(|(a, b)| [a, b]).fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(x0, y0, x1, y1), p| {
                (
                    x0.min(p.x - pen / 2.0),
                    y0.min(p.y - pen / 2.0),
                    x1.max(p.x + pen / 2.0),
                    y1.max(p.y + pen / 2.0),
                )
            },
        )
    };
    let dx = if align.ends_with("left") {
        -x0
    } else if align.ends_with("right") {
        -x1
    } else {
        -(x0 + x1) / 2.0
    };
    let dy = if align.starts_with("top") {
        -y0
    } else if align.starts_with("bottom") {
        -y1
    } else {
        -(y0 + y1) / 2.0
    };
    let turn = angle(e, "ccw_rotation");
    if turn.is_none() && given(e, "ccw_rotation").is_some() {
        silk.assumed.push(
            "silkscreen element(s) with a rotation that is not a usable angle: drawn upright",
        );
    }
    let turn = turn.unwrap_or(0.0);
    let stated_mirror = given(e, "is_mirrored");
    let mirrored = stated_mirror.and_then(Value::as_bool);
    if stated_mirror.is_some() && mirrored.is_none() {
        silk.assumed.push("silkscreen text(s) with an is_mirrored that is not true or false: mirrored on the bottom only");
    }
    let mirrored = mirrored.unwrap_or(bottom);
    let place = |p: Point| {
        let x = p.x + dx;
        rotate(
            Point {
                x: at.x + if mirrored { -x } else { x },
                y: at.y - (p.y + dy),
            },
            at,
            turn,
        )
    };
    silk.graphics = strokes
        .into_iter()
        .map(|(a, b)| Graphic::Line {
            layer,
            from: place(a),
            to: place(b),
            width: pen,
            owner: None,
        })
        .collect();
    Some((silk, missing))
}

/// A closed contour as silkscreen lines and arcs.
fn contour_graphics(c: &Contour, layer: usize, width: f64) -> Vec<Graphic> {
    c.segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => Graphic::Line {
                layer,
                from,
                to,
                width,
                owner: None,
            },
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner: None,
            },
        })
        .collect()
}

/// What one Circuit JSON silkscreen element draws, and what it says that we do not draw as given.
#[derive(Default)]
struct Silk {
    graphics: Vec<Graphic>,
    /// Ink the element asks for and we leave out, by description.
    dropped: Vec<&'static str>,
    /// What we draw but may not be as the source means it, by description.
    assumed: Vec<&'static str>,
}

/// The layer an element names: a string, or an object with a `name` (`layer_ref` of the
/// definitions).
fn layer_name(e: &Value) -> Option<&str> {
    let layer = e.get("layer")?;
    layer
        .as_str()
        .or_else(|| layer.get("name").and_then(Value::as_str))
}

/// A field that is given: present and not `null`.
fn given<'a>(e: &'a Value, key: &str) -> Option<&'a Value> {
    e.get(key).filter(|v| !v.is_null())
}

/// A field that is true, false, or absent; anything else is noted and read as absent.
fn flag(e: &Value, key: &str, silk: &mut Silk) -> Option<bool> {
    let value = given(e, key)?;
    let flag = value.as_bool();
    if flag.is_none() {
        silk.assumed.push("silkscreen field(s) is_filled, has_stroke, or is_stroke_dashed that are not true or false: read as absent");
    }
    flag
}

/// The turn of a silkscreen shape, `ccw_rotation` or `rotation`, in degrees.
fn silk_turn(e: &Value, silk: &mut Silk) -> f64 {
    let turn = angle(e, "ccw_rotation").or_else(|| angle(e, "rotation"));
    if turn.is_none() && (given(e, "ccw_rotation").is_some() || given(e, "rotation").is_some()) {
        silk.assumed.push(
            "silkscreen element(s) with a rotation that is not a usable angle: drawn upright",
        );
    }
    turn.unwrap_or(0.0)
}

/// The corner radius of a silkscreen rectangle of this size.
fn silk_corner(e: &Value, width: f64, height: f64, silk: &mut Silk) -> f64 {
    let Some(value) = given(e, "corner_radius") else {
        return 0.0;
    };
    match length_of(value) {
        Some(r) if r >= 0.0 => {
            if r > width.min(height) / 2.0 {
                silk.assumed.push("silkscreen rectangle(s) with a corner_radius above half the short side: capped there");
            }
            r
        }
        _ => {
            silk.assumed.push("silkscreen rectangle(s) with a corner_radius below zero or not a length: drawn with square corners");
            0.0
        }
    }
}

/// Two sizes of a silkscreen shape, each times `by`; both must be above zero.
fn silk_size(e: &Value, width: &str, height: &str, by: f64) -> Option<(f64, f64)> {
    let (w, h) = (length(e, width)? * by, length(e, height)? * by);
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// The silkscreen one Circuit JSON element draws: the area of a filled rectangle or circle, and
/// the lines and arcs of its stroke, centered on the edge. `None` when the element cannot be
/// drawn.
///
/// The definitions in `third_party/circuit-json` give `is_filled` of a rectangle the default
/// true, and `stroke_width` the default 1 mm for a rectangle and a circle and 0.1 mm for a line.
/// Only a rectangle has `has_stroke` and `is_stroke_dashed`.
fn silk_graphics(e: &Value, kind: &str, layer: usize) -> Option<Silk> {
    let mut silk = Silk::default();
    let is_filled = flag(e, "is_filled", &mut silk);
    let has_stroke = flag(e, "has_stroke", &mut silk);
    let dashed = flag(e, "is_stroke_dashed", &mut silk) == Some(true);
    let rectangle = kind == "pcb_silkscreen_rect";
    let fills = rectangle || kind == "pcb_silkscreen_circle";
    let filled = fills && is_filled.unwrap_or(rectangle);
    let contour = match kind {
        "pcb_silkscreen_rect" => {
            let center = point(e, "center")?;
            let (w, h) = silk_size(e, "width", "height", 1.0)?;
            let turn = silk_turn(e, &mut silk);
            let corner = silk_corner(e, w, h, &mut silk);
            Some(rect(center, w, h, turn, corner))
        }
        "pcb_silkscreen_circle" => {
            let center = point(e, "center")?;
            let radius = length(e, "radius").filter(|r| *r > 0.0)?;
            Some(circle(center, radius))
        }
        // An oval gives its two radii; a pill its width and height.
        "pcb_silkscreen_oval" => {
            let center = point(e, "center")?;
            let (w, h) = silk_size(e, "radius_x", "radius_y", 2.0)?;
            Some(pill(center, w, h, silk_turn(e, &mut silk)))
        }
        "pcb_silkscreen_pill" => {
            let center = point(e, "center")?;
            let (w, h) = silk_size(e, "width", "height", 1.0)?;
            Some(pill(center, w, h, silk_turn(e, &mut silk)))
        }
        "pcb_silkscreen_line" | "pcb_silkscreen_path" => None,
        _ => return None,
    };
    let stated = given(e, "stroke_width");
    // `None` for a width that is below zero or not a length.
    let width = match stated {
        Some(value) => length_of(value).filter(|w| *w >= 0.0),
        None if fills => Some(1.0),
        None => Some(0.1),
    };
    // A filled rectangle that does not say `has_stroke` gets none: tscircuit writes a
    // `stroke_width` for a rectangle asked for without a stroke (our `feature-sweep` board).
    let stroked = !rectangle || has_stroke.unwrap_or(!filled);
    if filled && rectangle && has_stroke.is_none() && stated.is_some() && width != Some(0.0) {
        silk.dropped.push(
            "filled silkscreen rectangle(s) that do not say has_stroke: their stroke_width is omitted",
        );
    }
    let pen = match width {
        _ if !stroked => None,
        Some(w) if w > 0.0 => Some(w),
        // Nothing is left of an element that is only its stroke.
        _ if !filled => return None,
        // A width of zero draws nothing beside the fill.
        Some(_) => None,
        None => {
            silk.dropped.push("omitted silkscreen stroke(s) of a filled shape whose stroke_width is below zero or not a length");
            None
        }
    };
    if !fills && is_filled == Some(true) {
        silk.dropped.push(
            "silkscreen element(s) that say is_filled where we read no fill: the fill is omitted",
        );
    }
    if !filled && !stroked {
        silk.assumed
            .push("silkscreen element(s) with neither a fill nor a stroke: nothing is drawn");
    }
    if pen.is_some() {
        if filled {
            silk.assumed.push("filled silkscreen element(s) with a stroke: we center it on the edge of the fill, and the definitions do not say where it lies");
        }
        if dashed {
            silk.assumed
                .push("dashed silkscreen stroke(s): drawn solid");
        }
        if stated.is_none() && !fills && kind != "pcb_silkscreen_line" {
            silk.assumed.push("silkscreen element(s) without a stroke_width and with no default we know of: drawn 0.1 mm wide");
        }
    }
    let line = |from: Point, to: Point, width: f64| Graphic::Line {
        layer,
        from,
        to,
        width,
        owner: None,
    };
    if let Some(contour) = contour {
        let stroke = pen.map(|width| contour_graphics(&contour, layer, width));
        if filled {
            silk.graphics.push(Graphic::Area {
                layer,
                contour,
                holes: Vec::new(),
                owner: None,
            });
        }
        silk.graphics.extend(stroke.into_iter().flatten());
    } else if let Some(width) = pen {
        if kind == "pcb_silkscreen_line" {
            silk.graphics.push(line(
                Point {
                    x: length(e, "x1")?,
                    y: length(e, "y1")?,
                },
                Point {
                    x: length(e, "x2")?,
                    y: length(e, "y2")?,
                },
                width,
            ));
        } else {
            let route = points(e, "route").filter(|r| r.len() >= 2)?;
            silk.graphics.extend(
                route
                    .iter()
                    .zip(route.iter().skip(1))
                    .map(|(a, b)| line(*a, *b, width)),
            );
        }
    }
    Some(silk)
}

/// A copper pour's outline and the holes cut from it: a rectangle, a polygon, or a boundary
/// representation (`brep_shape`: an outer ring and inner rings of vertices, an edge bulging
/// into an arc where its start vertex gives a `bulge`).
fn pour_contour(e: &Value) -> Option<(Contour, Vec<Contour>)> {
    match text(e, "shape")? {
        "rect" => Some((
            rect(
                point(e, "center")?,
                size(e, "width")?,
                size(e, "height")?,
                angle(e, "rotation").unwrap_or(0.0),
                0.0,
            ),
            Vec::new(),
        )),
        "polygon" => {
            let p = points(e, "points")?;
            (p.len() >= 3).then(|| (polygon(&p), Vec::new()))
        }
        "brep" => {
            let shape = e.get("brep_shape")?;
            let outer = ring(shape.get("outer_ring")?)?;
            let inner = match shape.get("inner_rings") {
                Some(list) => {
                    let list = list.as_array()?;
                    if list.len() > MAX_POINTS {
                        return None;
                    }
                    list.iter().map(ring).collect::<Option<Vec<_>>>()?
                }
                None => Vec::new(),
            };
            Some((outer, inner))
        }
        _ => None,
    }
}

/// A closed ring of `vertices`, each edge a line, or an arc where its start vertex gives a
/// `bulge` (the tangent of a quarter of the arc's sweep, counter-clockwise when positive).
fn ring(r: &Value) -> Option<Contour> {
    let vertices = r.get("vertices")?.as_array()?;
    if vertices.len() < 3 || vertices.len() > MAX_POINTS {
        return None;
    }
    let points: Vec<(Point, f64)> = vertices
        .iter()
        .map(|v| {
            Some((
                point_of(v)?,
                v.get("bulge").and_then(Value::as_f64).unwrap_or(0.0),
            ))
        })
        .collect::<Option<_>>()?;
    let segments = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&(from, bulge), &(to, _))| bulged(from, to, bulge))
        .collect();
    Some(Contour { segments })
}

/// The edge from `from` to `to`: a line, or the arc of the given bulge.
fn bulged(from: Point, to: Point, bulge: f64) -> Segment {
    let chord = (to.x - from.x).hypot(to.y - from.y);
    if !bulge.is_finite() || bulge.abs() < 1e-10 || chord < 1e-12 {
        return Segment::Line { from, to };
    }
    let sweep = 4.0 * bulge.atan();
    let radius = chord / (2.0 * (sweep / 2.0).sin().abs());
    // From the chord's middle to the center, along the chord's left normal.
    let along = chord / 2.0 * (1.0 - bulge * bulge) / (2.0 * bulge);
    let (ux, uy) = ((to.x - from.x) / chord, (to.y - from.y) / chord);
    let center = Point {
        x: (from.x + to.x) / 2.0 - uy * along,
        y: (from.y + to.y) / 2.0 + ux * along,
    };
    let start_deg = (from.y - center.y).atan2(from.x - center.x).to_degrees();
    Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg: start_deg + sweep.to_degrees(),
        clockwise: sweep < 0.0,
    }
}

/// A plated hole as a pad on every copper layer. The hole belongs to the pad (a round hole, or a
/// slot turned with the pad's own `ccw_rotation`), so the board is cut, the barrel plated and
/// the copper drawn from the one element. A drill that is off the pad's center keeps the
/// copper where it is and moves the pad's center to the drill (the board model's pad hole is
/// at its pad's center), drawn as a polygon pad.
fn plated_hole(e: &Value, multi: usize) -> Option<CopperItem> {
    let at = xy(e)?;
    let shape = text(e, "shape")?;
    let offset = (
        length(e, "hole_offset_x").unwrap_or(0.0),
        length(e, "hole_offset_y").unwrap_or(0.0),
    );
    // tscircuit's view always opens the mask over a plated hole's pad: by the pad itself, or,
    // when the hole is covered with mask, by the pad grown by `soldermask_margin` (bare board in
    // the ring; a negative margin leaves mask over the pad's rim).
    let tented = [Some(false), Some(false)];
    let by = covered_margin(e).unwrap_or(0.0);
    if shape == "hole_with_polygon_pad" {
        // The generated pad_outline is local to x/y; the hole offset is in board axes.
        let outline = points(e, "pad_outline")?;
        if outline.len() < 3 {
            return None;
        }
        let turn = angle(e, "ccw_rotation").unwrap_or(0.0);
        let outline: Vec<Point> = outline
            .into_iter()
            .map(|p| {
                rotate(
                    Point {
                        x: at.x + p.x,
                        y: at.y + p.y,
                    },
                    at,
                    turn,
                )
            })
            .collect();
        let hole = match text(e, "hole_shape")? {
            "circle" => {
                let diameter = length(e, "hole_diameter")?;
                if diameter <= 0.0 {
                    return None;
                }
                Hole::Round { diameter }
            }
            "oval" | "pill" | "rotated_pill" => {
                let (w, h) = (length(e, "hole_width")?, length(e, "hole_height")?);
                if w <= 0.0 || h <= 0.0 {
                    return None;
                }
                Hole::slot(h, w, angle(e, "hole_ccw_rotation").unwrap_or(turn)).0
            }
            _ => return None,
        };
        return Some(CopperItem::PolygonPad {
            number: None,
            net: None,
            layer: multi,
            at: Point {
                x: at.x + offset.0,
                y: at.y + offset.1,
            },
            shapes: vec![polygon(&outline)],
            hole: Some(hole),
            bottom: None,
            inner: Vec::new(),
            tented,
            mask_expansion: [Some(by), Some(by)],
            plated: true,
            owner: None,
        });
    }
    // The pad, its turn and its hole (the hole's own turn is relative to the pad's).
    let (pad_shape, size_x, size_y, rotation, hole, contour) = match shape {
        "circle" => {
            let d = length(e, "outer_diameter")?;
            (
                PadShape::Round,
                d,
                d,
                0.0,
                Hole::Round {
                    diameter: length(e, "hole_diameter")?,
                },
                circle(at, d / 2.0),
            )
        }
        "oval" | "pill" => {
            let (w, h) = (size(e, "outer_width")?, size(e, "outer_height")?);
            let turn = angle(e, "ccw_rotation").unwrap_or(0.0);
            let (hole, _) = Hole::slot(length(e, "hole_height")?, length(e, "hole_width")?, 0.0);
            (PadShape::Oval, w, h, turn, hole, pill(at, w, h, turn))
        }
        "circular_hole_with_rect_pad" => {
            let (w, h) = (size(e, "rect_pad_width")?, size(e, "rect_pad_height")?);
            let turn = angle(e, "rect_ccw_rotation").unwrap_or(0.0);
            let diameter = length(e, "hole_diameter")?;
            let corner = length(e, "rect_border_radius").unwrap_or(0.0);
            (
                rect_shape(e, w, h),
                w,
                h,
                turn,
                Hole::Round { diameter },
                rect(at, w, h, turn, corner),
            )
        }
        "pill_hole_with_rect_pad" | "rotated_pill_hole_with_rect_pad" => {
            let (w, h) = (size(e, "rect_pad_width")?, size(e, "rect_pad_height")?);
            let turn = angle(e, "rect_ccw_rotation").unwrap_or(0.0);
            let hole_turn = angle(e, "hole_ccw_rotation").unwrap_or(turn);
            let (hole, _) = Hole::slot(
                length(e, "hole_height")?,
                length(e, "hole_width")?,
                hole_turn - turn,
            );
            let corner = length(e, "rect_border_radius").unwrap_or(0.0);
            (
                rect_shape(e, w, h),
                w,
                h,
                turn,
                hole,
                rect(at, w, h, turn, corner),
            )
        }
        _ => return None,
    };
    if offset.0.abs() < 1e-9 && offset.1.abs() < 1e-9 {
        return Some(CopperItem::Pad {
            number: None,
            net: None,
            layer: multi,
            at,
            shape: pad_shape,
            size_x,
            size_y,
            rotation_deg: rotation,
            hole: Some(hole),
            bottom: None,
            inner: Vec::new(),
            tented,
            mask_expansion: [Some(by), Some(by)],
            plated: true,
            owner: None,
        });
    }
    let drill_at = Point {
        x: at.x + offset.0,
        y: at.y + offset.1,
    };
    Some(CopperItem::PolygonPad {
        number: None,
        net: None,
        layer: multi,
        at: drill_at,
        shapes: vec![contour],
        // A polygon pad's hole is turned in board coordinates.
        hole: Some(hole.turned(rotation)),
        bottom: None,
        inner: Vec::new(),
        tented,
        mask_expansion: [Some(by), Some(by)],
        plated: true,
        owner: None,
    })
}

/// A rectangular pad's shape: plain, or with rounded corners when the element gives a corner
/// radius (`rect_border_radius`, or `corner_radius`).
fn rect_shape(e: &Value, width: f64, height: f64) -> PadShape {
    let radius = length(e, "rect_border_radius")
        .or_else(|| length(e, "corner_radius"))
        .unwrap_or(0.0);
    let shorter = width.min(height);
    if radius > 0.0 && shorter > 0.0 {
        PadShape::RoundedRectangle {
            radius_ratio: (radius / shorter).clamp(0.0, 0.5),
        }
    } else {
        PadShape::Rectangle
    }
}

/// How tscircuit's own view opens the solder mask over an SMT pad, as the board model's
/// tenting and mask expansion of the pad, or as a mask opening of its own.
struct PadMask {
    tented: Option<bool>,
    expansion: Option<f64>,
    /// An opening that is not the pad grown evenly (a rectangle with uneven margins); the pad
    /// itself is then tented and this opening is cut from the mask.
    opening: Option<Contour>,
}

/// An uncovered pad is opened by itself. A covered pad with no margin stays under the mask; one
/// with a margin is opened by the pad grown by it (bare board in the ring; a negative margin
/// leaves mask over the pad's rim). A rectangle may give each side its own margin
/// (`soldermask_margin_left` and so on, each defaulting to `soldermask_margin`).
fn pad_mask(e: &Value, at: Point, size: (f64, f64), rotation: f64, corner: f64) -> PadMask {
    let Some(m) = covered_margin(e) else {
        return PadMask {
            tented: Some(false),
            expansion: Some(0.0),
            opening: None,
        };
    };
    let rectangular = matches!(text(e, "shape"), Some("rect" | "rotated_rect"));
    let side = |key: &str| {
        if rectangular {
            margin(e, key).unwrap_or(m)
        } else {
            m
        }
    };
    let (left, right, top, bottom) = (
        side("soldermask_margin_left"),
        side("soldermask_margin_right"),
        side("soldermask_margin_top"),
        side("soldermask_margin_bottom"),
    );
    let even = [right, top, bottom].iter().all(|v| (v - left).abs() < 1e-9);
    if even && left.abs() < 1e-9 {
        return PadMask {
            tented: Some(true),
            expansion: None,
            opening: None,
        };
    }
    if even {
        return PadMask {
            tented: Some(false),
            expansion: Some(left),
            opening: None,
        };
    }
    // The opening's center moves toward the wider margins, in the pad's own turn.
    let (w, h) = (size.0 + left + right, size.1 + top + bottom);
    let shift = rotate(
        Point {
            x: (right - left) / 2.0,
            y: (top - bottom) / 2.0,
        },
        Point::default(),
        rotation,
    );
    let center = Point {
        x: at.x + shift.x,
        y: at.y + shift.y,
    };
    // A rounded corner grows by `soldermask_margin`, as in tscircuit's view.
    let radius = if corner > 0.0 {
        (corner + m).max(0.0)
    } else {
        0.0
    };
    PadMask {
        tented: Some(true),
        expansion: None,
        opening: (w > 0.0 && h > 0.0).then(|| rect(center, w, h, rotation, radius)),
    }
}

/// An SMT pad, and the mask opening of its own it needs (see [`PadMask`]).
fn smt_pad(e: &Value, layer: Option<usize>) -> Option<(CopperItem, Option<Contour>)> {
    let layer = layer?;
    if text(e, "shape") == Some("polygon") {
        let p = points(e, "points")?;
        if p.len() < 3 {
            return None;
        }
        // The pad's center when the element gives none: the middle of its bounding box.
        let xs = p.iter().map(|q| q.x);
        let ys = p.iter().map(|q| q.y);
        let middle = Point {
            x: (xs.clone().fold(f64::MAX, f64::min) + xs.fold(f64::MIN, f64::max)) / 2.0,
            y: (ys.clone().fold(f64::MAX, f64::min) + ys.fold(f64::MIN, f64::max)) / 2.0,
        };
        let at = xy(e).unwrap_or(middle);
        let mask = pad_mask(e, at, (0.0, 0.0), 0.0, 0.0);
        return Some((
            CopperItem::PolygonPad {
                number: None,
                net: None,
                layer,
                at,
                shapes: vec![polygon(&p)],
                hole: None,
                bottom: None,
                inner: Vec::new(),
                tented: [mask.tented; 2],
                mask_expansion: [mask.expansion; 2],
                plated: false,
                owner: None,
            },
            mask.opening,
        ));
    }
    let at = xy(e)?;
    let (shape, size_x, size_y, rotation) = match text(e, "shape")? {
        "rect" | "rotated_rect" => {
            let (w, h) = (length(e, "width")?, length(e, "height")?);
            (
                rect_shape(e, w, h),
                w,
                h,
                angle(e, "ccw_rotation").unwrap_or(0.0),
            )
        }
        "circle" => {
            let d = length(e, "radius")? * 2.0;
            (PadShape::Round, d, d, 0.0)
        }
        "pill" | "rotated_pill" => {
            let (w, h) = (length(e, "width")?, length(e, "height")?);
            let shorter = w.min(h);
            // A pill is a rounded rectangle; a `radius` below half the short side keeps the
            // ends from being round.
            let shape = match length(e, "radius") {
                Some(r) if r > 0.0 && r < shorter / 2.0 - 1e-6 => PadShape::RoundedRectangle {
                    radius_ratio: r / shorter,
                },
                _ => PadShape::Oval,
            };
            (shape, w, h, angle(e, "ccw_rotation").unwrap_or(0.0))
        }
        _ => return None,
    };
    let corner = length(e, "corner_radius")
        .or_else(|| length(e, "rect_border_radius"))
        .unwrap_or(0.0);
    let mask = pad_mask(e, at, (size_x, size_y), rotation, corner);
    Some((
        CopperItem::Pad {
            number: None,
            net: None,
            layer,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg: rotation,
            hole: None,
            bottom: None,
            inner: Vec::new(),
            tented: [mask.tented; 2],
            mask_expansion: [mask.expansion; 2],
            plated: false,
            owner: None,
        },
        mask.opening,
    ))
}

/// A via's ring and drill diameters. `pcb_via` of the definitions gives each a default.
fn via_sizes(e: &Value) -> Option<(f64, f64)> {
    let size = |key: &str, default: f64| match given(e, key) {
        Some(v) => length_of(v),
        None => Some(default),
    };
    Some((size("outer_diameter", 0.6)?, size("hole_diameter", 0.25)?))
}

/// What one trace's route gives.
struct Route {
    tracks: Vec<CopperItem>,
    vias: Vec<CopperItem>,
    /// The places in `vias` of those that the route takes to or from an inner layer. Its
    /// `from_layer` and `to_layer` are where the trace goes, not where the hole ends.
    partial: std::collections::BTreeSet<usize>,
    /// What the route says that the tracks do not, by description.
    lost: Vec<&'static str>,
}

/// What a route loses at a point whose layer the board does not have.
const NO_LAYER: &str =
    "trace route point(s) on no layer of the board: the tracks to and from them are omitted";
/// What a route loses between points on two layers with no via between them.
const NO_VIA: &str = "trace segment(s) that change layer without a via: omitted";

/// A trace's route: wire points on one layer become tracks between them; via points become
/// vias (tscircuit's default via size when the point gives none), and the route goes on from a
/// via on its `to_layer`. A `through_pad` point runs from its `start` to its `end` through a
/// pad.
fn traces(
    e: &Value,
    board: &Value,
    layer_of: &dyn Fn(Option<&str>) -> Option<usize>,
) -> Option<Route> {
    let route = e.get("route")?.as_array()?;
    if route.len() > MAX_POINTS {
        return None;
    }
    let mut tracks = Vec::new();
    let mut vias = Vec::new();
    let mut partial = std::collections::BTreeSet::new();
    let mut lost = Vec::new();
    let mut previous: Option<(Point, Option<usize>, Option<f64>)> = None;
    let mut unstated = 0usize;
    let mut still = false;
    let mut run = |from: Point, to: Point, layer: usize, width: Option<f64>| {
        if from == to {
            still = true;
        } else {
            // The definitions require a width and give no default.
            let width = width.unwrap_or_else(|| {
                unstated = unstated.saturating_add(1);
                0.15
            });
            tracks.push(CopperItem::Track {
                layer,
                from,
                to,
                width,
                net: None,
            });
        }
    };
    let named = |p: &Value, key: &str| {
        p.get(key)
            .and_then(|v| v.as_str().or_else(|| text(v, "name")))
            .and_then(|n| layer_of(Some(n)))
    };
    for (i, p) in route.iter().enumerate() {
        match text(p, "route_type") {
            Some("via") => {
                let at = xy(p)?;
                let mut width = None;
                if let Some((from, layer, prev_width)) = previous {
                    width = prev_width;
                    if let Some(l) = layer {
                        run(from, at, l, prev_width);
                    }
                }
                let outer = [layer_of(Some("top")), layer_of(Some("bottom"))];
                if ["from_layer", "to_layer"]
                    .iter()
                    .filter_map(|key| named(p, key))
                    .any(|layer| !outer.contains(&Some(layer)))
                {
                    partial.insert(vias.len());
                }
                vias.push(CopperItem::Via {
                    protection: Default::default(),
                    net: None,
                    at,
                    diameter: length(p, "outer_diameter")
                        .or_else(|| length(p, "via_diameter"))
                        .unwrap_or(0.6),
                    drill: length(p, "via_hole_diameter")
                        .or_else(|| length(p, "hole_diameter"))
                        .unwrap_or(0.3),
                    tented: via_tenting(p, board),
                    mask_expansion: [None, None],
                    layers: None,
                });
                let to = named(p, "to_layer");
                // The track after the via, unless the route ends or stays there.
                let next = route
                    .get(i.saturating_add(1))
                    .and_then(|n| point(n, "start").or_else(|| xy(n)));
                if to.is_none() && next.is_some_and(|n| n != at) {
                    lost.push("trace route via(s) that go on to no layer of the board: the track after them is omitted");
                }
                previous = to.map(|l| (at, Some(l), width));
            }
            Some("through_pad") => {
                let (start, end) = (point(p, "start")?, point(p, "end")?);
                let (first, last) = (named(p, "start_layer"), named(p, "end_layer"));
                let width = length(p, "width");
                if first.is_none() || last.is_none() {
                    lost.push(NO_LAYER);
                }
                if let Some((from, layer, prev_width)) = previous {
                    if let (Some(l), true) = (layer, layer == first) {
                        run(from, start, l, prev_width);
                    } else if layer.is_some() && first.is_some() && from != start {
                        lost.push(NO_VIA);
                    }
                }
                if let (Some(l), true) = (first, first == last) {
                    run(start, end, l, width);
                }
                previous = Some((end, last, width));
            }
            _ => {
                let at = xy(p)?;
                let layer = named(p, "layer");
                if layer.is_none() {
                    lost.push(NO_LAYER);
                }
                let width = length(p, "width");
                if width
                    .zip(length(p, "end_width"))
                    .is_some_and(|(start, end)| (end - start).abs() > 1e-9)
                {
                    lost.push("tapered trace segment(s): drawn at their start width");
                }
                if let Some((from, prev_layer, prev_width)) = previous {
                    if let (Some(l), true) = (layer, prev_layer == layer) {
                        run(from, at, l, prev_width);
                    } else if layer.is_some() && prev_layer.is_some() && from != at {
                        lost.push(NO_VIA);
                    }
                }
                previous = Some((at, layer, width));
            }
        }
    }
    lost.resize(
        lost.len().saturating_add(unstated),
        "trace segment(s) without a width that can be read: drawn 0.15 mm wide",
    );
    // A point that is listed twice in a longer trace changes nothing. Alone it is a dot of copper.
    if still && tracks.is_empty() && vias.is_empty() {
        lost.push("trace(s) that stay at one place: their dot of copper is omitted");
    }
    Some(Route {
        tracks,
        vias,
        partial,
        lost,
    })
}

#[cfg(test)]
mod tests;

/// The look of tscircuit's own 3D view for one board: the colors its board textures are painted
/// with.
struct ViewLook {
    mask: board_model::Color,
    over_copper: board_model::Color,
    over_pour: board_model::Color,
    silkscreen: board_model::Color,
    /// The board's edge; `None` for the view's default green edge.
    edge: Option<board_model::Color>,
}

/// The words the board itself gives its solder mask and silkscreen, one for both sides. A hex or
/// `rgb(...)` word states its color; a name is colored by the view.
fn color_words(board: &Value) -> board_model::ColorWords {
    let given = |key: &str| {
        text(board, key)
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("not_specified"))
    };
    let mask = given("solder_mask_color").or_else(|| given("soldermask_color"));
    let silk = given("silkscreen_color");
    let name_only = |word: Option<&str>| {
        word.is_some_and(|w| {
            let w = w.to_ascii_lowercase();
            !((w.starts_with('#') || w.starts_with("rgb")) && view_color(&w).is_some())
        })
    };
    board_model::ColorWords {
        top_solder_mask: mask.map(str::to_string),
        bottom_solder_mask: mask.map(str::to_string),
        top_silkscreen: silk.map(str::to_string),
        bottom_silkscreen: silk.map(str::to_string),
        names_only: [
            name_only(mask),
            name_only(mask),
            name_only(silk),
            name_only(silk),
        ],
    }
}

/// The view's colors for the board's `solder_mask_color` (or `soldermask_color`),
/// `silkscreen_color` and `material`. No mask color is the view's green; a named or given one
/// is used as the view reads it, with the mask over copper mixed toward white (a dark mask, by
/// 0.32) or black (a light one, luminance 0.6 or more, by 0.28), the edge toward black (by 0.24,
/// or 0.14 for a light mask) and a default silkscreen of white, or near-black on a light mask. A
/// flex board with no mask color is amber. A pour under the mask shows its copper at half
/// opacity under the mask over copper at 0.9.
fn view_look(board: &Value) -> ViewLook {
    let given = |key: &str| {
        text(board, key)
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("not_specified"))
    };
    let opaque = |c: board_model::Color| board_model::Color {
        opacity: Some(1.0),
        ..c
    };
    let mask_given = given("solder_mask_color")
        .or_else(|| given("soldermask_color"))
        .and_then(view_color);
    let flex = text(board, "material") == Some("flex");
    let mask = mask_given.or_else(|| flex.then(|| view_color("#cc9c33")).flatten());
    let (mask, over_copper, edge, light) = match mask {
        Some(m) if (m.r, m.g, m.b) != (VIEW_MASK.r, VIEW_MASK.g, VIEW_MASK.b) => {
            let luminance =
                (f64::from(m.r) * 0.299 + f64::from(m.g) * 0.587 + f64::from(m.b) * 0.114) / 255.0;
            let light = luminance >= 0.6;
            let mix = |toward: f64, by: f64| {
                let channel = |c: u8| {
                    let c = f64::from(c);
                    (c + (toward - c) * by).round().clamp(0.0, 255.0) as u8
                };
                board_model::Color {
                    r: channel(m.r),
                    g: channel(m.g),
                    b: channel(m.b),
                    opacity: Some(1.0),
                }
            };
            let over = if light {
                mix(0.0, 0.28)
            } else {
                mix(255.0, 0.32)
            };
            let edge = if flex && mask_given.is_none() {
                m
            } else {
                mix(0.0, if light { 0.14 } else { 0.24 })
            };
            (opaque(m), over, Some(edge), light)
        }
        _ => (VIEW_MASK, VIEW_MASK_OVER_COPPER, None, false),
    };
    let silkscreen = given("silkscreen_color")
        .and_then(view_color)
        .unwrap_or(if light {
            VIEW_SILKSCREEN_ON_LIGHT
        } else {
            VIEW_SILKSCREEN
        });
    // Copper at half opacity over the mask, then the mask over copper at 0.9 over that.
    let pour = |m: u8, c: u8, o: u8| {
        let under = 0.5 * f64::from(c) + 0.5 * f64::from(m);
        (0.9 * f64::from(o) + 0.1 * under).round().clamp(0.0, 255.0) as u8
    };
    let over_pour = board_model::Color {
        r: pour(mask.r, VIEW_COPPER.r, over_copper.r),
        g: pour(mask.g, VIEW_COPPER.g, over_copper.g),
        b: pour(mask.b, VIEW_COPPER.b, over_copper.b),
        opacity: Some(1.0),
    };
    ViewLook {
        mask,
        over_copper,
        over_pour,
        silkscreen,
        edge,
    }
}

/// A color as tscircuit's view reads one: its own names (`green` is its mask green), `#rgb`,
/// `#rgba`, `#rrggbb`, `#rrggbbaa`, or `rgb(...)` / `rgba(...)` with numbers or percentages.
fn view_color(name: &str) -> Option<board_model::Color> {
    let name = name.trim().to_ascii_lowercase();
    let named = match name.as_str() {
        "green" => "#0f4f30",
        "red" => "#8b1e1e",
        "blue" => "#173f68",
        "purple" => "#562b7c",
        "black" => "#111111",
        "white" => "#ffffff",
        "yellow" => "#d1a800",
        "gray" | "grey" => "#808080",
        other => other,
    };
    let rgb = |r: u8, g: u8, b: u8| board_model::Color {
        r,
        g,
        b,
        opacity: None,
    };
    if let Some(hex) = named.strip_prefix('#') {
        let digit = |i: usize| {
            hex.get(i..i + 1)
                .and_then(|d| u8::from_str_radix(d, 16).ok())
        };
        let pair = |i: usize| {
            hex.get(i..i + 2)
                .and_then(|d| u8::from_str_radix(d, 16).ok())
        };
        return match hex.len() {
            3 | 4 => Some(rgb(digit(0)? * 17, digit(1)? * 17, digit(2)? * 17)),
            6 | 8 => Some(rgb(pair(0)?, pair(2)?, pair(4)?)),
            _ => None,
        };
    }
    let inner = named
        .strip_prefix("rgba(")
        .or_else(|| named.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(|p| {
        let p = p.trim();
        let v = match p.strip_suffix('%') {
            Some(pct) => pct.trim().parse::<f64>().ok()? / 100.0 * 255.0,
            None => p.parse::<f64>().ok()?,
        };
        v.is_finite().then(|| v.round().clamp(0.0, 255.0) as u8)
    });
    Some(rgb(parts.next()??, parts.next()??, parts.next()??))
}
