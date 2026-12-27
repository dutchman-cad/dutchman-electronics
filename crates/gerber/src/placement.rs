//! The placement file beside a Gerber set (`.pos` or `.csv`, for a pick-and-place machine): one
//! line for each part, with its place, turn, and side. A set without component layers has its
//! parts only there.
//!
//! What the lines hold comes from files KiCad 10.0.9 wrote for our own CC0 board
//! (docs/gerber-sources.md, "Placement files"). A file is known by its header line. A unit it
//! does not state is never guessed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use board_model::{Board, CopperItem, Placement, Point, Severity, Side};

use crate::assemble::Notes;
use crate::component::{decimal, listed, normalized};
use crate::netlist::Lines;
use crate::shape::{self, Bounds};

/// The most parts one file may give; the rest are counted.
const MAX_PARTS: usize = 200_000;
/// The most fields one line may have.
const MAX_FIELDS: usize = 256;
/// How many of the first lines may hold the header.
const MAX_HEAD_LINES: usize = 32;
/// The farthest a part may lie from the origin, in mm.
const FARTHEST: f64 = 1e6;
/// How far (mm) a part's place may lie outside the box of the board and still be on it: the place
/// of a plug at the edge may be off the board.
const EDGE: f64 = 1.0;
/// How far (mm) a part's place may lie outside the box of its pads, beside half that box's size.
const NEAR_PADS: f64 = 2.0;
/// One part of this many may lie outside before the file is taken to measure from elsewhere.
const ONE_OF: usize = 4;
/// Places this close (mm) are one: a file in inches rounds to 0.0001 inch.
const SAME_PLACE: f64 = 0.01;
/// Turns this close (degrees) are one.
const SAME_TURN: f64 = 0.01;
/// The most comparisons that telling parts of one designator apart by their places gets. Past it
/// they are paired in their order.
const MAX_PAIR_CHECKS: usize = 10_000_000;
/// The width that a designator has after a test netlist cut it.
const CUT_WIDTH: usize = 6;

/// The columns this reader knows, by the names KiCad gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Ref,
    Val,
    Package,
    PosX,
    PosY,
    Rot,
    Side,
}

const COLUMNS: [(&str, Column); 7] = [
    ("Ref", Column::Ref),
    ("Val", Column::Val),
    ("Package", Column::Package),
    ("PosX", Column::PosX),
    ("PosY", Column::PosY),
    ("Rot", Column::Rot),
    ("Side", Column::Side),
];
/// Without one of these a line places nothing.
const NEEDED: [Column; 5] = [
    Column::Ref,
    Column::PosX,
    Column::PosY,
    Column::Rot,
    Column::Side,
];

impl Column {
    fn of(name: &str) -> Option<Column> {
        let found = COLUMNS
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()));
        found.map(|(_, c)| *c)
    }

    fn name(self) -> &'static str {
        COLUMNS
            .iter()
            .find(|(_, c)| *c == self)
            .map_or("", |(n, _)| n)
    }
}

/// The header line of a file: how its lines are split, and what each column is.
struct Header {
    /// `None` for the text form, whose columns are set apart by spaces.
    separator: Option<char>,
    columns: Vec<Option<Column>>,
    /// Where each column's name starts in the text form, in characters.
    starts: Vec<usize>,
    /// The names of the columns this reader does not know.
    others: Vec<String>,
}

/// The fields of one line. A field may stand in quotes, with a quote inside it doubled. `None`
/// when a quote does not close, or there are too many fields.
fn split(line: &str, separator: char) -> Option<Vec<String>> {
    let mut fields = Vec::new();
    let mut rest = line.chars().peekable();
    loop {
        let mut field = String::new();
        while rest.next_if(|c| *c == ' ').is_some() {}
        if rest.next_if_eq(&'"').is_some() {
            loop {
                match rest.next()? {
                    '"' if rest.next_if_eq(&'"').is_some() => field.push('"'),
                    '"' => break,
                    c => field.push(c),
                }
            }
            while rest.next_if(|c| *c == ' ').is_some() {}
        } else {
            while let Some(c) = rest.next_if(|c| *c != separator) {
                field.push(c);
            }
            field.truncate(field.trim_end().len());
        }
        fields.push(field);
        if fields.len() > MAX_FIELDS {
            return None;
        }
        match rest.next() {
            None => return Some(fields),
            Some(c) if c == separator => {}
            // Something follows the closing quote.
            Some(_) => return None,
        }
    }
}

/// The words of a line, each with the place of its first character.
fn words(line: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut start: Option<(usize, usize)> = None;
    for (at, (byte, c)) in line.char_indices().enumerate() {
        match (start, c.is_whitespace()) {
            (None, false) => start = Some((at, byte)),
            (Some((first, from)), true) => {
                if let Some(word) = line.get(from..byte) {
                    found.push((first, word));
                }
                start = None;
            }
            _ => {}
        }
        if found.len() > MAX_FIELDS {
            return found;
        }
    }
    if let Some((first, from)) = start {
        if let Some(word) = line.get(from..) {
            found.push((first, word));
        }
    }
    found
}

/// The header a line is, if it names a part and its place.
fn header(line: &str) -> Option<Header> {
    let of = |names: &[&str], separator: Option<char>, starts: Vec<usize>| {
        let columns: Vec<Option<Column>> = names.iter().map(|n| Column::of(n)).collect();
        let places = [Column::Ref, Column::PosX, Column::PosY]
            .iter()
            .all(|c| columns.contains(&Some(*c)));
        let others = names
            .iter()
            .zip(&columns)
            .filter(|(_, c)| c.is_none())
            .map(|(n, _)| n.chars().take(40).collect())
            .collect();
        places.then_some(Header {
            separator,
            columns,
            starts,
            others,
        })
    };
    if line.starts_with('#') {
        let (starts, names): (Vec<usize>, Vec<&str>) = words(line)
            .into_iter()
            .filter(|(_, w)| !w.bytes().all(|b| b == b'#'))
            .unzip();
        return of(&names, None, starts);
    }
    [',', ';', '\t'].into_iter().find_map(|separator| {
        let names = split(line, separator)?;
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        of(&names, Some(separator), Vec::new())
    })
}

/// Whether a file is a placement file, by its first bytes: nothing but comments and empty lines
/// before a header that names a part and its place.
pub(crate) fn looks_like_placement(head: &[u8]) -> bool {
    let head = head.get(..65536).unwrap_or(head);
    let text = String::from_utf8_lossy(head);
    for line in text
        .trim_start_matches('\u{feff}')
        .lines()
        .take(MAX_HEAD_LINES)
    {
        if header(line).is_some() {
            return true;
        }
        if !(line.trim().is_empty() || line.starts_with('#')) {
            return false;
        }
    }
    false
}

/// A placement file, read; places in mm from the file's own origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PlacementFile {
    pub parts: Vec<Placement>,
    /// The text form, which writes `_` for a space.
    text: bool,
    /// Columns this reader does not know, by name.
    other_columns: Vec<String>,
    bad: Lines,
    without_name: Lines,
    over: Lines,
}

/// The unit a comment line states (`## Unit = mm, Angle = deg.`), in mm.
fn unit(line: &str) -> Option<Result<f64, String>> {
    let stated = line.trim_start_matches('#').trim();
    let (unit, rest) = stated.split_once(',').unwrap_or((stated, ""));
    let (name, unit) = unit.split_once('=')?;
    if !name.trim().eq_ignore_ascii_case("unit") {
        return None;
    }
    if let Some((name, angle)) = rest.split_once('=') {
        if name.trim().eq_ignore_ascii_case("angle") && !angle.trim().starts_with("deg") {
            return Some(Err("its angles are not in degrees".into()));
        }
    }
    Some(match unit.trim() {
        "mm" => Ok(1.0),
        "inches" => Ok(25.4),
        other => {
            let shown: String = other.chars().take(20).collect();
            Err(format!(
                "it states the unit \"{shown}\", and only mm and inches are read"
            ))
        }
    })
}

/// A number with a decimal point, or, where a comma does not split the line, a decimal comma.
fn number(text: &str, separator: Option<char>) -> Option<f64> {
    if separator != Some(',') && !text.contains('.') && text.contains(',') {
        return decimal(&text.replace(',', "."));
    }
    decimal(text)
}

/// The fields of a line in the text form, by column. A value or a package that is empty leaves
/// only spaces, so then the numbers count from the end, and the rest by where they start.
fn text_fields<'a>(line: &'a str, header: &Header) -> Option<Vec<&'a str>> {
    let words = words(line);
    if words.len() == header.columns.len() {
        return Some(words.iter().map(|(_, w)| *w).collect());
    }
    let first_number = header
        .columns
        .iter()
        .position(|c| *c == Some(Column::PosX))?;
    let numbers = header.columns.len().checked_sub(first_number)?;
    let texts = words.len().checked_sub(numbers)?;
    let mut fields = vec![""; first_number];
    for (at, word) in words.iter().take(texts) {
        // The header's own `#` stands before the first name.
        let column = if *at == 0 {
            0
        } else {
            header.starts.iter().position(|s| s == at)?
        };
        *fields.get_mut(column)? = *word;
    }
    fields.extend(words.iter().skip(texts).map(|(_, w)| *w));
    Some(fields)
}

/// The part a line places; `None` when a field is missing or is not what its column says.
fn part(fields: &[&str], header: &Header, unit: f64) -> Option<Placement> {
    if fields.len() != header.columns.len() {
        return None;
    }
    let get = |column: Column| {
        let at = header.columns.iter().position(|c| *c == Some(column))?;
        fields.get(at).copied()
    };
    let place = |column| {
        number(get(column)?, header.separator)
            .map(|v| v * unit)
            .filter(|v| v.abs() <= FARTHEST)
    };
    let side = match get(Column::Side)?.to_ascii_lowercase().as_str() {
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        _ => return None,
    };
    Some(Placement {
        designator: get(Column::Ref)?.to_string(),
        footprint: get(Column::Package).unwrap_or_default().to_string(),
        at: Point {
            x: place(Column::PosX)?,
            y: place(Column::PosY)?,
        },
        // KiCad's turn is the board model's on both sides: our part R2 on the bottom, turned by
        // 30 degrees, has 30 here and `.CRot` -150 in the component layer (`component::read`).
        rotation_deg: normalized(number(get(Column::Rot)?, header.separator)?),
        side,
        models: Vec::new(),
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: get(Column::Val).unwrap_or_default().to_string(),
        fitted: true,
        height: None,
        properties: BTreeMap::new(),
    })
}

/// Reads a placement file. One that does not state its unit, or lacks a column that a place
/// needs, is refused.
pub(crate) fn read(bytes: &[u8]) -> Result<PlacementFile, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .map(|(at, line)| (at.saturating_add(1), line));
    let mut stated: Option<f64> = None;
    let mut found: Option<Header> = None;
    for (_, line) in lines.by_ref().take(MAX_HEAD_LINES) {
        if let Some(header) = header(line) {
            found = Some(header);
            break;
        }
        if let Some(unit) = line.starts_with('#').then(|| unit(line)).flatten() {
            stated = Some(unit?);
        }
    }
    let Some(header) = found else {
        return Err("it has no header line that names a part and its place".into());
    };
    let missing: Vec<&str> = NEEDED
        .iter()
        .filter(|c| !header.columns.contains(&Some(**c)))
        .map(|c| c.name())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "it has no column {}, so it does not place its parts",
            board_model::english_list(&missing, board_model::Conjunction::Or)
        ));
    }
    let Some(unit) = stated else {
        return Err(
            "it does not state the unit of its places, which is never guessed; export it as text \
             (KiCad's ASCII form states it), or add a first line \"## Unit = mm\" or \
             \"## Unit = inches\""
                .into(),
        );
    };
    let mut file = PlacementFile {
        text: header.separator.is_none(),
        other_columns: header.others.clone(),
        ..PlacementFile::default()
    };
    for (line_number, line) in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let owned: Vec<String>;
        let fields: Option<Vec<&str>> = match header.separator {
            None => text_fields(line, &header),
            Some(separator) => match split(line, separator) {
                Some(split) => {
                    owned = split;
                    Some(owned.iter().map(String::as_str).collect())
                }
                None => None,
            },
        };
        let Some(part) = fields.and_then(|f| part(&f, &header, unit)) else {
            file.bad.add(line_number);
            continue;
        };
        if part.designator.is_empty() {
            file.without_name.add(line_number);
        } else if file.parts.len() >= MAX_PARTS {
            file.over.add(line_number);
        } else {
            file.parts.push(part);
        }
    }
    Ok(file)
}

/// Whether two texts are one, where the text form has `_` for a space.
fn same_text(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .all(|(a, b)| a == b || matches!((a, b), (b'_', b' ') | (b' ', b'_')))
}

/// Takes `new` where `old` is empty, or where it only differs in having the spaces.
fn better_text(old: &mut String, new: &str) {
    if old.is_empty() || (old.as_str() != new && same_text(old, new) && new.contains(' ')) {
        *old = new.to_string();
    }
}

fn same_turn(a: f64, b: f64) -> bool {
    normalized(a - b).abs() <= SAME_TURN
}

/// What is known of a part's place from elsewhere: the side, when it is known, and the box of its
/// pads.
type Known = (Option<Side>, Bounds);

/// The box of each part's pads, and the place of each part that a component layer has.
fn known(board: &Board, layers: bool) -> HashMap<String, Known> {
    let mut found: HashMap<String, Known> = HashMap::new();
    let mut add = |name: &str, side: Option<Side>, at: Point| {
        let here = Bounds { min: at, max: at };
        match found.get_mut(name) {
            Some((s, b)) => {
                *s = s.or(side);
                *b = b.join(here);
            }
            None => {
                found.insert(name.to_string(), (side, here));
            }
        }
    };
    for item in &board.copper {
        if let CopperItem::PolygonPad {
            at,
            layer,
            hole,
            owner: Some(owner),
            ..
        } = item
        {
            let side = board.layers.get(*layer).and_then(|l| l.side);
            add(owner, side.filter(|_| hole.is_none()), *at);
        }
    }
    if layers {
        for p in &board.components {
            add(&p.designator, Some(p.side), p.at);
        }
    }
    found
}

/// How a file's places become the set's: moved, and the X of the bottom parts turned back when
/// the file has it negated.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    by: Point,
    negated: bool,
}

impl Way {
    fn at(self, p: &Placement) -> Point {
        let x = if self.negated && p.side == Side::Bottom {
            -p.at.x
        } else {
            p.at.x
        };
        shape::pt(x + self.by.x, p.at.y + self.by.y)
    }
}

/// Whether the parts fit the board this way: on each side at most one of [`ONE_OF`] lies outside
/// the board, and at most one of them off its own pads.
fn fits(parts: &[Placement], way: Way, board: Bounds, known: &HashMap<String, Known>) -> bool {
    [Side::Top, Side::Bottom].into_iter().all(|side| {
        let (mut count, mut outside, mut with_pads, mut off) = (0usize, 0usize, 0usize, 0usize);
        for p in parts.iter().filter(|p| p.side == side) {
            let at = way.at(p);
            let here = Bounds { min: at, max: at };
            count = count.saturating_add(1);
            let mut on_pads = false;
            if let Some((side, pads)) = known.get(&p.designator) {
                with_pads = with_pads.saturating_add(1);
                let size = (pads.max.x - pads.min.x).max(pads.max.y - pads.min.y);
                on_pads = side.is_none_or(|s| s == p.side)
                    && pads.contains(&here, NEAR_PADS + size / 2.0);
                if !on_pads {
                    off = off.saturating_add(1);
                }
            }
            // A plug on its pads may reach over the edge.
            if !on_pads && !board.contains(&here, EDGE) {
                outside = outside.saturating_add(1);
            }
        }
        outside.saturating_mul(ONE_OF) <= count && off.saturating_mul(ONE_OF) <= with_pads
    })
}

/// The box of the board: its outline, or its copper when it has none.
fn extent(board: &Board) -> Option<Bounds> {
    shape::contour_extent(&board.outline.outer).or_else(|| {
        board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region { contour, .. } => shape::contour_bounds(contour),
                CopperItem::Via { at, .. } | CopperItem::PolygonPad { at, .. } => {
                    Some(Bounds { min: *at, max: *at })
                }
                _ => None,
            })
            .reduce(Bounds::join)
    })
}

/// Parts whose files differ in something, by what it is.
#[derive(Default)]
struct Differ {
    place: Vec<String>,
    turn: Vec<String>,
    side: Vec<String>,
    package: Vec<String>,
    value: Vec<String>,
}

impl Differ {
    /// Compares a part of the board with the same one of a file, which only fills its gaps.
    fn compare(&mut self, mine: &mut Placement, theirs: &Placement) {
        let name = || theirs.designator.clone();
        if shape::dist(mine.at, theirs.at) > SAME_PLACE {
            self.place.push(name());
        }
        if !same_turn(mine.rotation_deg, theirs.rotation_deg) {
            self.turn.push(name());
        }
        if mine.side != theirs.side {
            self.side.push(name());
        }
        for (mine, theirs, list) in [
            (&mut mine.footprint, &theirs.footprint, &mut self.package),
            (&mut mine.comment, &theirs.comment, &mut self.value),
        ] {
            if !theirs.is_empty() && !mine.is_empty() && !same_text(mine, theirs) {
                list.push(name());
            }
            better_text(mine, theirs);
        }
    }

    fn notes(&self, name: &str, than: &str, notes: &mut Notes) {
        for (what, list) in [
            ("place", &self.place),
            ("turn", &self.turn),
            ("side", &self.side),
            ("package", &self.package),
            ("value", &self.value),
        ] {
            if !list.is_empty() {
                notes.add(
                    Severity::Warning,
                    format!(
                        "{name} has another {what} than {than} for {} part(s); its {what} was \
                         omitted: {}",
                        list.len(),
                        listed(list)
                    ),
                );
            }
        }
    }
}

/// Work left for pairing repeated designators, and whether any pairing was approximated.
struct PairChecks {
    left: usize,
    omitted: bool,
}

/// Takes from `list`, the indexes in `parts` of the parts of one designator, the one nearest `at`
/// and no farther than `within`. Past the limit any is as good, unless `within` has an end.
fn take_nearest(
    list: &mut Vec<usize>,
    parts: &[Placement],
    at: Point,
    within: f64,
    checks: &mut PairChecks,
) -> Option<usize> {
    if list.len() > checks.left {
        checks.omitted = true;
        return if within.is_finite() { None } else { list.pop() };
    }
    checks.left = checks.left.saturating_sub(list.len());
    let far = |i: usize| {
        parts
            .get(i)
            .map_or(f64::INFINITY, |p| shape::dist(p.at, at))
    };
    let (nearest, _) = list
        .iter()
        .enumerate()
        .map(|(k, i)| (k, far(*i)))
        .filter(|(_, d)| *d <= within)
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(list.swap_remove(nearest))
}

/// A designator as the text form writes it.
fn underscored(name: &str) -> String {
    name.replace(' ', "_")
}

/// Pairs the parts of a file with the board's own where their designators differ only by what a
/// file had to change. Gives the board's name for each of the file's names that has `_` for a
/// space; and where a test netlist cut a designator of the parts in `made` to six characters,
/// and one part of the file can be it, gives that part and its pads the whole name.
fn pair_names(
    board: &mut Board,
    parts: &[Placement],
    made: &BTreeSet<String>,
) -> HashMap<String, String> {
    let theirs: BTreeSet<&str> = parts.iter().map(|p| p.designator.as_str()).collect();
    let mine: BTreeSet<&str> = board
        .components
        .iter()
        .map(|p| p.designator.as_str())
        .collect();
    let mut spaced: HashMap<String, Vec<&str>> = HashMap::new();
    let mut cut: HashMap<String, BTreeSet<&str>> = HashMap::new();
    for name in mine.iter().filter(|n| !theirs.contains(*n)) {
        if name.contains(' ') {
            spaced.entry(underscored(name)).or_default().push(*name);
        }
        if made.contains(*name) && name.len() == CUT_WIDTH {
            cut.insert(underscored(name), BTreeSet::new());
        }
    }
    let mut own: HashMap<String, String> = HashMap::new();
    for name in theirs.iter().filter(|n| !mine.contains(*n)) {
        if let Some([one]) = spaced.get(*name).map(Vec::as_slice) {
            own.insert((*name).to_string(), (*one).to_string());
        } else if let Some(whole) = name
            .get(..CUT_WIDTH)
            .filter(|_| name.len() > CUT_WIDTH)
            .and_then(|start| cut.get_mut(&underscored(start)))
        {
            whole.insert(*name);
        }
    }
    let whole: HashMap<String, String> = cut
        .into_iter()
        .filter_map(|(start, names)| {
            let mut names = names.into_iter();
            let one = names.next()?;
            names.next().is_none().then(|| (start, one.to_string()))
        })
        .collect();
    if !whole.is_empty() {
        let change = |name: &mut String| {
            if name.len() == CUT_WIDTH && made.contains(name.as_str()) {
                if let Some(new) = whole.get(&underscored(name)) {
                    *name = new.clone();
                }
            }
        };
        for p in &mut board.components {
            change(&mut p.designator);
        }
        for item in &mut board.copper {
            if let CopperItem::PolygonPad {
                owner: Some(owner), ..
            } = item
            {
                change(owner);
            }
        }
    }
    own
}

/// Places the parts of the files on the board. `layers` says that the board's parts are those of
/// component layers, which win; without them its parts, if any, were made from their pads.
/// `origin` is how far a test netlist of the set was moved: KiCad can measure both files from the
/// same drill and place origin.
pub(crate) fn apply(
    board: &mut Board,
    files: &[(&str, &PlacementFile)],
    layers: bool,
    origin: Option<Point>,
    notes: &mut Notes,
) {
    // The designators whose parts are those of a file read before.
    let mut given: BTreeSet<String> = BTreeSet::new();
    let mut checks = PairChecks {
        left: MAX_PAIR_CHECKS,
        omitted: false,
    };
    for (name, file) in files {
        file_notes(name, file, notes);
        if file.parts.is_empty() {
            continue;
        }
        // Parts made from their pads: at the middle of them, not turned, without a package name.
        let from_pads = |board: &Board| -> BTreeSet<String> {
            board
                .components
                .iter()
                .filter(|p| !layers && !given.contains(&p.designator))
                .map(|p| p.designator.clone())
                .collect()
        };
        let unnamed = from_pads(board);
        let own = pair_names(board, &file.parts, &unnamed);
        let made = from_pads(board);
        let mut parts = file.parts.clone();
        for p in &mut parts {
            if let Some(name) = own.get(&p.designator) {
                p.designator.clone_from(name);
            }
        }
        let Some(way) = way(board, name, &parts, layers, origin, notes) else {
            continue;
        };
        // The board's parts of each designator that no line of this file is yet.
        let mut own_parts: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, p) in board.components.iter().enumerate() {
            own_parts.entry(p.designator.clone()).or_default().push(i);
        }
        // Parts may share a name (mounting holes, say), so a line is first the part that lies
        // where it says, and then, of those left, the nearest one.
        let mut pairs: Vec<Option<usize>> = vec![None; parts.len()];
        for within in [SAME_PLACE, f64::INFINITY] {
            for (p, pair) in parts.iter().zip(&mut pairs) {
                if let (None, Some(list)) = (*pair, own_parts.get_mut(&p.designator)) {
                    let at = way.at(p);
                    *pair = take_nearest(list, &board.components, at, within, &mut checks);
                }
            }
        }
        let mut differ = [Differ::default(), Differ::default()];
        let mut placed: Vec<String> = Vec::new();
        let mut again: BTreeMap<&str, usize> = BTreeMap::new();
        for (p, pair) in parts.iter().zip(pairs) {
            let part = Placement {
                at: way.at(p),
                ..p.clone()
            };
            let seen = again.entry(&p.designator).or_default();
            *seen = seen.saturating_add(1);
            let mine = pair.and_then(|i| board.components.get_mut(i));
            match mine {
                Some(mine) if made.contains(&p.designator) => {
                    placed.push(p.designator.clone());
                    *mine = part;
                }
                Some(mine) => {
                    let [layer, earlier] = &mut differ;
                    let differ = if given.contains(&p.designator) {
                        earlier
                    } else {
                        layer
                    };
                    differ.compare(mine, &part);
                }
                None => {
                    placed.push(p.designator.clone());
                    board.components.push(part);
                }
            }
        }
        let count = placed.len();
        let twice: Vec<String> = again
            .iter()
            .filter(|(_, n)| **n > 1)
            .map(|(d, n)| format!("{d} ({n} lines)"))
            .collect();
        given.extend(placed);
        let [layer, earlier] = &differ;
        layer.notes(name, "the component layers", notes);
        earlier.notes(name, "the placement file read before it", notes);
        if !twice.is_empty() {
            notes.add(
                Severity::Warning,
                format!(
                    "{name} has more than one line for a designator; each is a part of its own, \
                     and their pads cannot be told apart: {}",
                    listed(&twice)
                ),
            );
        }
        notes.add(
            Severity::Info,
            format!(
                "placed {count} part(s) from the placement file {name}, with no 3D models; it \
                 does not say which parts are not to be placed, so every part is read as fitted{}",
                if file.text {
                    ", and it has an underscore where a value or package has a space"
                } else {
                    ""
                }
            ),
        );
    }
    if checks.omitted {
        notes.add(
            Severity::Warning,
            format!(
                "placement pairing passed the limit of {MAX_PAIR_CHECKS} comparisons: repeated \
                 designators left were paired without comparing their places"
            ),
        );
    }
}

/// The way a file's places fit the board, with its notes; `None` when there is none.
fn way(
    board: &Board,
    name: &str,
    parts: &[Placement],
    layers: bool,
    origin: Option<Point>,
    notes: &mut Notes,
) -> Option<Way> {
    let Some(area) = extent(board) else {
        notes.add(
            Severity::Warning,
            format!(
                "{name} was omitted: the set has no outline and no copper, so nothing shows \
                 whether its parts fit the board"
            ),
        );
        return None;
    };
    let known = known(board, layers);
    let straight = |by| Way { by, negated: false };
    let turned = |by| Way { by, negated: true };
    let here = Point::default();
    let bottom = parts.iter().any(|p| p.side == Side::Bottom);
    let mut ways = vec![straight(here)];
    if bottom {
        ways.push(turned(here));
    }
    if let Some(by) = origin {
        ways.push(straight(by));
        if bottom {
            ways.push(turned(by));
        }
    }
    let fit = |way: &Way| fits(parts, *way, area, &known);
    let Some(way) = ways.iter().find(|w| fit(w)).copied() else {
        notes.add(
            Severity::Warning,
            format!(
                "{name} was omitted: too many of its {} part(s) lie outside the board or off their \
                 own pads, so it measures from another origin than the Gerber files; export both \
                 from the same origin",
                parts.len()
            ),
        );
        return None;
    };
    if way.by != here {
        notes.add(
            Severity::Info,
            format!(
                "{name} measures from the origin of the test netlist: its parts were moved by \
                 ({:.3}, {:.3}) mm",
                way.by.x, way.by.y
            ),
        );
    }
    if way.negated {
        notes.add(
            Severity::Info,
            format!(
                "{name} has the X of its bottom parts negated: they fit the board only when it is \
                 turned back"
            ),
        );
    } else if bottom && fit(&turned(way.by)) {
        notes.add(
            Severity::Info,
            format!(
                "the bottom parts of {name} would fit the board with their X negated as well; \
                 they were read as the file states them"
            ),
        );
    }
    Some(way)
}

fn file_notes(name: &str, file: &PlacementFile, notes: &mut Notes) {
    for (severity, lines, what) in [
        (
            Severity::Warning,
            &file.bad,
            "line(s) that do not give a part, its place, turn, and side were omitted",
        ),
        (
            Severity::Warning,
            &file.without_name,
            "part(s) without a designator were omitted",
        ),
        (
            Severity::Dropped,
            &file.over,
            "part(s) past the most a file may give were omitted",
        ),
    ] {
        if lines.count > 0 {
            notes.add(
                severity,
                format!("{name}: {} {what} ({})", lines.count, lines.text()),
            );
        }
    }
    if !file.other_columns.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "{name}: {} column(s) with names that are not read were omitted: {}",
                file.other_columns.len(),
                listed(&file.other_columns)
            ),
        );
    }
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
