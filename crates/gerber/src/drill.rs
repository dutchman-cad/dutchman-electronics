//! A drill file: XNC (the Excellon subset Ucamco specifies), plus the things the drill files
//! of our own test exports carry that XNC does not define (docs/gerber-sources.md, "What we
//! learned from our own exports").

use board_model::Point;

/// The most holes one drill file may make.
pub(crate) const MAX_HOLES: usize = 1_000_000;
/// The most holes the drill files of one set make together: a hit takes 3 bytes in a file and
/// some 300 on a board.
pub(crate) const MAX_SET_HOLES: usize = 2_000_000;
/// The most tools one drill file may declare.
const MAX_TOOLS: usize = 10_000;
/// Why a drill file without its header is not read.
const NO_HEADER: &str = "the file does not start with M48, so its holes were not read";

/// One hole: drilled round, or a slot from `at` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrillHole {
    pub plated: Option<bool>,
    pub at: Point,
    pub diameter: f64,
    /// The other end of a slot (G85, or a straight rout).
    pub to: Option<Point>,
    /// The tool's `TA.AperFunction` says it drills vias (`ViaDrill`).
    pub via: bool,
}

/// One declared tool: its diameter in mm and what its `TA.AperFunction` says of it.
#[derive(Clone, Copy)]
struct Tool {
    diameter: f64,
    plated: Option<bool>,
    via: bool,
    special: Special,
}

/// What a tool's `TA.AperFunction` says of its holes beyond plating, which the board model
/// cannot keep: they are read as ordinary holes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Special {
    #[default]
    Ordinary,
    /// `BackDrill`: a drill that removes the plating of a via's stub.
    Back,
    /// `CastellatedDrill`: holes cut through at the board's edge.
    Castellated,
}

/// Where the file says its plating comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlatingSource {
    /// The `TF.FileFunction` attribute (XNC section 4).
    Attribute,
    /// Altium's `;TYPE=` header comment.
    TypeComment,
    /// The file's name (KiCad's `-PTH` / `-NPTH`), when the file says nothing.
    FileName,
}

/// A drill file, read.
#[derive(Clone, Debug, Default)]
pub(crate) struct DrillFile {
    /// The fields of `TF.FileFunction`, when the file has one.
    pub function: Option<Vec<String>>,
    /// `TF.ProjectId`, whole: XNC attributes follow the Gerber ones (XNC section 4).
    pub project: Option<String>,
    /// `Some(true)` plated, `Some(false)` not, from a `;TYPE=` comment.
    pub type_comment: Option<bool>,
    pub holes: Vec<DrillHole>,
    /// The step between coordinates in mm, when the file gives them in a fixed format
    /// (`;FILE_FORMAT=` or a template in the unit line); coordinates with a decimal point give none.
    pub resolution: Option<f64>,
    pub warnings: Vec<String>,
    /// Design information the file carries that is read without its meaning (Info notes).
    pub infos: Vec<String>,
}

impl DrillFile {
    /// Whether the holes are plated, and where that came from.
    pub(crate) fn plating(&self) -> Option<(bool, PlatingSource)> {
        let from_attribute = self.function.as_ref().and_then(|f| {
            let first = f.first()?;
            if first.eq_ignore_ascii_case("Plated") {
                Some(true)
            } else if first.eq_ignore_ascii_case("NonPlated") {
                Some(false)
            } else {
                None
            }
        });
        match (from_attribute, self.type_comment) {
            (Some(p), _) => Some((p, PlatingSource::Attribute)),
            (None, Some(p)) => Some((p, PlatingSource::TypeComment)),
            _ => None,
        }
    }

    pub(crate) fn mixed(&self) -> bool {
        self.function
            .as_ref()
            .and_then(|f| f.first())
            .is_some_and(|v| v.eq_ignore_ascii_case("MixedPlating"))
    }

    /// The copper layers the holes join, from `TF.FileFunction` (`Plated,1,4,PTH`).
    pub(crate) fn span(&self) -> Option<(u32, u32)> {
        let f = self.function.as_ref()?;
        let a = f.get(1)?.trim().parse().ok()?;
        let b = f.get(2)?.trim().parse().ok()?;
        Some((a, b))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FixedFormat {
    integers: usize,
    decimals: usize,
}

impl FixedFormat {
    fn new(integers: usize, decimals: usize) -> Option<Self> {
        ((1..=7).contains(&integers) && (1..=7).contains(&decimals))
            .then_some(Self { integers, decimals })
    }

    /// A number template (`000.000`): zeros around one point, as many as there are digits.
    fn from_template(field: &str) -> Option<Self> {
        let (integers, decimals) = field.split_once('.')?;
        let zeros = |s: &str| s.bytes().all(|b| b == b'0');
        (zeros(integers) && zeros(decimals))
            .then(|| Self::new(integers.len(), decimals.len()))
            .flatten()
    }

    /// The format of a file that may state it twice: by `;FILE_FORMAT=` and by the template of
    /// its unit line. We do not choose between two that differ.
    fn agreed(comment: Option<Self>, template: Option<Self>) -> Result<Option<Self>, String> {
        match (comment, template) {
            (Some(c), Some(t)) if c != t => Err(format!(
                ";FILE_FORMAT={}:{} and the number template of the unit line ({}.{} digits) \
                 disagree",
                c.integers, c.decimals, t.integers, t.decimals
            )),
            (c, t) => Ok(c.or(t)),
        }
    }
}

#[derive(Default)]
struct Counts {
    undefined: usize,
    routs: usize,
    no_tool: usize,
    back: usize,
    castellated: usize,
}

impl Counts {
    fn hole(&mut self, special: Special) {
        match special {
            Special::Ordinary => {}
            Special::Back => self.back = self.back.saturating_add(1),
            Special::Castellated => self.castellated = self.castellated.saturating_add(1),
        }
    }
}

/// Recognize an XNC header, including a percent-prefixed candidate so it can be
/// rejected explicitly by the parser rather than reported as a missing job file.
pub(crate) fn looks_like_drill(head: &[u8]) -> bool {
    String::from_utf8_lossy(head)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
        .take(2)
        .find(|l| *l != "%")
        .is_some_and(|l| l == "M48")
}

/// Whether a file without an XNC header still reads like a drill file: a tool line and a line of
/// coordinates alone, with no word of a Gerber layer file. It cannot be read (XNC 3.2), but a set
/// must say that its holes are missing.
pub(crate) fn looks_like_drill_without_header(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let lines = || text.lines().map(str::trim);
    let tool = lines().any(|l| {
        l.strip_prefix('T').is_some_and(|r| {
            r.starts_with(|c: char| c.is_ascii_digit())
                && r.chars()
                    .all(|c| c.is_ascii_digit() || "CFSBHZ.+-".contains(c))
        })
    });
    let hit = lines().any(|l| {
        l.starts_with(['X', 'Y'])
            && l.contains(|c: char| c.is_ascii_digit())
            && l.chars()
                .all(|c| c.is_ascii_digit() || "XYG.+-".contains(c))
    });
    tool && hit
}

/// The holes of a set's drill files with those of one more file.
pub(crate) fn in_set(before: usize, more: usize) -> Result<usize, String> {
    let all = before.saturating_add(more);
    if all > MAX_SET_HOLES {
        return Err(format!(
            "the drill files of the set together make more than {MAX_SET_HOLES} holes"
        ));
    }
    Ok(all)
}

fn parse_attribute(line: &str) -> Option<(&str, Vec<String>)> {
    let body = line
        .strip_prefix(';')?
        .trim_start()
        .strip_prefix("#@!")?
        .trim();
    let (name, rest) = body.split_once(',').unwrap_or((body, ""));
    let values = if rest.is_empty() {
        Vec::new()
    } else {
        rest.split(',').map(|s| s.trim().to_string()).collect()
    };
    Some((name, values))
}

/// Reads a drill file. An error says why the file as a whole cannot be read.
pub(crate) fn read(bytes: &[u8]) -> Result<DrillFile, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = DrillFile::default();
    let mut counts = Counts::default();
    let mut unit: Option<f64> = None;
    let mut lz = false;
    let mut fixed: Option<FixedFormat> = None;
    let mut comment_format = None;
    let mut template_format = None;
    let mut tools: std::collections::HashMap<u32, Tool> = std::collections::HashMap::new();
    let mut tool: Option<Tool> = None;
    let mut aperture_plating = None;
    let mut aperture_via = false;
    let mut aperture_special = Special::Ordinary;
    let mut point = Point::default();
    let mut header = false;
    let mut routing = false;
    let mut path: Vec<(Point, Point)> = Vec::new();
    // Arcs and undefined moves of the open path: what makes it more than straight lines.
    let mut path_unread = 0usize;
    let mut down = false;
    let mut seen_m48 = false;

    let value =
        |s: &str, unit: Option<f64>, fixed: Option<FixedFormat>, lz: bool| -> Result<f64, String> {
            let unit = unit.ok_or("a coordinate comes before the unit (METRIC or INCH)")?;
            if s.contains('.') {
                let v: f64 = s
                    .parse()
                    .ok()
                    .filter(|v: &f64| v.is_finite())
                    .ok_or_else(|| format!("{s} is not a number"))?;
                return Ok(v * unit);
            }
            // Without a decimal point: a stated format (`;FILE_FORMAT=a:b` or the unit line's
            // template) with LZ, which keeps leading zeros and may leave out trailing ones.
            let (Some(f), true) = (fixed, lz) else {
                return Err(format!(
                    "coordinate {s} has no decimal point and the file gives no format we read"
                ));
            };
            let (negative, digits) = match s.as_bytes().first() {
                Some(b'-') => (true, s.get(1..).unwrap_or("")),
                Some(b'+') => (false, s.get(1..).unwrap_or("")),
                _ => (false, s),
            };
            if digits.is_empty() || digits.len() > 15 || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(format!("{s} is not a coordinate"));
            }
            let mut n: i64 = digits
                .parse()
                .map_err(|_| format!("{s} is not a coordinate"))?;
            for _ in digits.len()..(f.integers + f.decimals) {
                n = n.checked_mul(10).ok_or("a coordinate is too large")?;
            }
            // At most 15 digits: exact as an f64.
            let v = n as f64 / 10f64.powi(f.decimals as i32) * unit;
            Ok(if negative { -v } else { v })
        };

    // Splits `X1.0Y2.0` (either may be left out, keeping the point before: Altium) into a point.
    let coords = |s: &str,
                  point: Point,
                  unit: Option<f64>,
                  fixed: Option<FixedFormat>,
                  lz: bool|
     -> Result<(Point, Option<f64>), String> {
        let mut p = point;
        let mut a = None;
        let mut rest = s;
        while let Some(letter) = rest.chars().next() {
            let after = rest.get(1..).unwrap_or("");
            let end = after
                .find(|c: char| c.is_ascii_uppercase())
                .unwrap_or(after.len());
            let v = after.get(..end).unwrap_or("");
            match letter {
                'X' => p.x = value(v, unit, fixed, lz)?,
                'Y' => p.y = value(v, unit, fixed, lz)?,
                'A' => {
                    a = Some(value(v, unit, None, false).or_else(|_| value(v, unit, fixed, lz))?)
                }
                _ => return Err(format!("{s} is not a coordinate")),
            }
            rest = after.get(end..).unwrap_or("");
        }
        Ok((p, a))
    };

    let finish_path = |path: &mut Vec<(Point, Point)>,
                       unread: &mut usize,
                       tool: Option<Tool>,
                       holes: &mut Vec<DrillHole>,
                       counts: &mut Counts| {
        if path.is_empty() && *unread == 0 {
            return;
        }
        match (path.as_slice(), *unread, tool) {
            ([(a, b)], 0, Some(t)) => {
                counts.hole(t.special);
                holes.push(DrillHole {
                    plated: t.plated,
                    at: *a,
                    diameter: t.diameter,
                    to: Some(*b),
                    via: t.via,
                });
            }
            _ => counts.routs += 1,
        }
        path.clear();
        *unread = 0;
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if out.holes.len() > MAX_HOLES {
            return Err(format!("the file makes more than {MAX_HOLES} holes"));
        }
        if line.starts_with(';') {
            if let Some((name, values)) = parse_attribute(line) {
                if name == "TF.FileFunction" {
                    out.function = Some(values);
                } else if name == "TF.ProjectId" {
                    out.project = Some(values.join(","));
                } else if name == "TA.AperFunction" {
                    aperture_plating = values.first().and_then(|v| match v.as_str() {
                        "Plated" => Some(true),
                        "NonPlated" => Some(false),
                        _ => None,
                    });
                    aperture_via = values.iter().any(|v| v == "ViaDrill");
                    aperture_special = if values.iter().any(|v| v == "BackDrill") {
                        Special::Back
                    } else if values.iter().any(|v| v == "CastellatedDrill") {
                        Special::Castellated
                    } else {
                        Special::Ordinary
                    };
                } else if name == "TD" || name == "TD.AperFunction" {
                    aperture_plating = None;
                    aperture_via = false;
                    aperture_special = Special::Ordinary;
                }
            } else if let Some(t) = line.strip_prefix(";TYPE=") {
                match t.trim() {
                    "PLATED" => out.type_comment = Some(true),
                    "NON_PLATED" => out.type_comment = Some(false),
                    _ => {}
                }
            } else if let Some(f) = line.strip_prefix(";FILE_FORMAT=") {
                let parsed = f
                    .trim()
                    .split_once(':')
                    .and_then(|(a, b)| FixedFormat::new(a.parse().ok()?, b.parse().ok()?));
                comment_format = parsed.or(comment_format);
                fixed = FixedFormat::agreed(comment_format, template_format)?;
            }
            continue;
        }
        // The unit, with the zero suppression XNC allows after it (`METRIC,LZ`, `INCH,TZ`),
        // and the number template some files put after that (`METRIC,LZ,000.000`).
        let mut fields = line.split(',');
        let unit_name = fields.next().unwrap_or("");
        if matches!(unit_name, "METRIC" | "INCH") {
            let zeros = fields.next().map(str::trim);
            let template = fields.next().map(|f| FixedFormat::from_template(f.trim()));
            let known = match (zeros, template) {
                (None | Some("" | "LZ" | "TZ"), None) => true,
                (Some("LZ" | "TZ"), Some(Some(_))) => fields.next().is_none(),
                _ => false,
            };
            if !known {
                let shown: String = line.chars().take(60).collect();
                return Err(format!(
                    "we do not read the unit line {shown}: after METRIC or INCH we read LZ or TZ, \
                     and then a number template such as 000.000"
                ));
            }
            unit = Some(if unit_name == "METRIC" { 1.0 } else { 25.4 });
            lz = zeros == Some("LZ");
            if let Some(template) = template.flatten() {
                template_format = Some(template);
                fixed = FixedFormat::agreed(comment_format, template_format)?;
            }
            continue;
        }
        match line {
            "M48" => {
                header = true;
                seen_m48 = true;
                continue;
            }
            "%" if header => {
                header = false;
                continue;
            }
            "FMAT,2" | "G90" => continue,
            "M30" => {
                finish_path(
                    &mut path,
                    &mut path_unread,
                    tool,
                    &mut out.holes,
                    &mut counts,
                );
                break;
            }
            "G05" => {
                finish_path(
                    &mut path,
                    &mut path_unread,
                    tool,
                    &mut out.holes,
                    &mut counts,
                );
                routing = false;
                down = false;
                continue;
            }
            "M15" => {
                down = true;
                continue;
            }
            "M16" => {
                finish_path(
                    &mut path,
                    &mut path_unread,
                    tool,
                    &mut out.holes,
                    &mut counts,
                );
                down = false;
                continue;
            }
            _ => {}
        }
        if !seen_m48 {
            return Err(NO_HEADER.into());
        }
        if let Some(rest) = line.strip_prefix('T') {
            // A tool declaration (header) or selection (body): T<n>[F..][S..][C<diameter>].
            let n_end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            let Some(n) = rest.get(..n_end).and_then(|n| n.parse::<u32>().ok()) else {
                counts.undefined += 1;
                continue;
            };
            let params = rest.get(n_end..).unwrap_or("");
            if let Some(c) = params.find('C') {
                // The diameter ends at the next parameter letter (`T1C0.8F200S50`).
                let d = params.get(c + 1..).unwrap_or("");
                let d = d
                    .split(|ch: char| ch.is_ascii_uppercase())
                    .next()
                    .unwrap_or("");
                let d: f64 = d
                    .parse()
                    .ok()
                    .filter(|d: &f64| d.is_finite() && *d > 0.0)
                    .ok_or_else(|| format!("tool T{n} has no valid diameter"))?;
                if tools.len() >= MAX_TOOLS {
                    return Err(format!("the file declares more than {MAX_TOOLS} tools"));
                }
                tools.insert(
                    n,
                    Tool {
                        diameter: d * unit.ok_or("a tool comes before the unit")?,
                        plated: aperture_plating,
                        via: aperture_via,
                        special: aperture_special,
                    },
                );
                if !header {
                    tool = tools.get(&n).copied();
                }
            } else {
                finish_path(
                    &mut path,
                    &mut path_unread,
                    tool,
                    &mut out.holes,
                    &mut counts,
                );
                tool = tools.get(&n).copied();
                if tool.is_none() && n != 0 {
                    return Err(format!("tool T{n} is used but not declared"));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("G00") {
            finish_path(
                &mut path,
                &mut path_unread,
                tool,
                &mut out.holes,
                &mut counts,
            );
            routing = true;
            point = coords(rest, point, unit, fixed, lz)?.0;
            continue;
        }
        if let Some(rest) = line.strip_prefix("G01") {
            let (to, _) = coords(rest, point, unit, fixed, lz)?;
            if routing && down {
                // A path of two lines is already one that is not read, however many follow.
                if path.len() < 2 {
                    path.push((point, to));
                }
            } else {
                counts.undefined += 1;
            }
            point = to;
            continue;
        }
        if line.starts_with("G02") || line.starts_with("G03") {
            let (to, _) = coords(line.get(3..).unwrap_or(""), point, unit, fixed, lz)?;
            if routing && down {
                path_unread += 1;
            } else {
                counts.undefined += 1;
            }
            point = to;
            continue;
        }
        if line.starts_with('X') || line.starts_with('Y') {
            // Coordinates alone are a drill hit in drill mode only (XNC 3.9). In rout mode every
            // move has its own command (XNC 3.7 and 3.12 to 3.14): with the tool down they are
            // part of a path whose shape the file does not give as XNC has it, so the path is
            // omitted as a whole; with the tool up they cut nothing.
            if routing && !line.contains("G85") {
                point = coords(line, point, unit, fixed, lz)?.0;
                if down {
                    path_unread += 1;
                } else {
                    counts.undefined += 1;
                }
                continue;
            }
            let Some(t) = tool else {
                counts.no_tool += 1;
                continue;
            };
            if let Some((a, b)) = line.split_once("G85") {
                let (start, _) = coords(a, point, unit, fixed, lz)?;
                let (end, _) = coords(b, start, unit, fixed, lz)?;
                counts.hole(t.special);
                out.holes.push(DrillHole {
                    plated: t.plated,
                    at: start,
                    diameter: t.diameter,
                    to: Some(end),
                    via: t.via,
                });
                point = end;
            } else {
                let (at, _) = coords(line, point, unit, fixed, lz)?;
                counts.hole(t.special);
                out.holes.push(DrillHole {
                    plated: t.plated,
                    at,
                    diameter: t.diameter,
                    to: None,
                    via: t.via,
                });
                point = at;
            }
            continue;
        }
        counts.undefined += 1;
    }
    finish_path(
        &mut path,
        &mut path_unread,
        tool,
        &mut out.holes,
        &mut counts,
    );
    if !seen_m48 {
        return Err(NO_HEADER.into());
    }
    if counts.undefined > 0 {
        out.warnings.push(format!(
            "{} line(s) not defined by XNC were omitted",
            counts.undefined
        ));
    }
    if counts.routs > 0 {
        out.warnings.push(format!(
            "{} rout path(s) that are not one straight line were omitted",
            counts.routs
        ));
    }
    if counts.no_tool > 0 {
        out.warnings.push(format!(
            "{} hole(s) before any tool was selected were omitted",
            counts.no_tool
        ));
    }
    if counts.back > 0 {
        out.infos.push(format!(
            "{} back-drill hole(s) (BackDrill) were read as ordinary holes: the depth that \
             removes a via's stub is not kept",
            counts.back
        ));
    }
    if counts.castellated > 0 {
        out.infos.push(format!(
            "{} castellated hole(s) (CastellatedDrill) were read as ordinary holes: that they \
             are cut through at the board's edge is not kept",
            counts.castellated
        ));
    }
    if let (Some(f), Some(unit)) = (fixed, unit) {
        out.resolution = Some(10f64.powi(-(f.decimals as i32)) * unit);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn an_xnc_file_with_a_slot_routed_and_drilled() {
        let f = read(
            b"M48\n; #@! TF.FileFunction,Plated,1,2,PTH\nMETRIC\nT1C0.8\n%\nG05\nT1\n\
              X1.0Y2.0\nX109.4Y-110.0G85X110.6Y-110.0\nG00X1.0Y1.0\nM15\nG01X3.0Y1.0\nM16\nG05\nM30\n",
        )
        .expect("reads");
        assert_eq!(f.plating(), Some((true, PlatingSource::Attribute)));
        assert_eq!(f.span(), Some((1, 2)));
        assert_eq!(f.holes.len(), 3);
        assert_eq!(
            f.holes[1].to,
            Some(Point {
                x: 110.6,
                y: -110.0
            })
        );
        assert_eq!(f.holes[2].at, Point { x: 1.0, y: 1.0 });
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn the_drill_files_of_a_set_share_one_count_of_holes() {
        let half = MAX_SET_HOLES / 2;
        assert_eq!(in_set(half, half), Ok(MAX_SET_HOLES));
        assert!(in_set(MAX_SET_HOLES, 1).is_err());
        assert!(in_set(1, usize::MAX).is_err());
    }

    // Original hand-written CC0 text: a 10 by 10 mm rout that gives G01 on its first side only,
    // then a hit after G05, and coordinates in rout mode with the tool up.
    #[test]
    fn coordinates_alone_in_rout_mode_are_no_drill_hits() {
        let f = read(
            b"M48\nMETRIC\nT1C1.0\n%\nG05\nT1\nG00X10.0Y10.0\nM15\nG01X20.0Y10.0\nX20.0Y20.0\n\
              X10.0Y20.0\nX10.0Y10.0\nM16\nG05\nX5.0Y5.0\nM30\n",
        )
        .expect("reads");
        assert_eq!(f.holes.len(), 1, "{:?}", f.holes);
        assert_eq!(
            (f.holes[0].at, f.holes[0].to),
            (Point { x: 5.0, y: 5.0 }, None)
        );
        assert_eq!(
            f.warnings,
            ["1 rout path(s) that are not one straight line were omitted"]
        );
        let up = read(b"M48\nMETRIC\nT1C1.0\n%\nT1\nG00X1.0Y1.0\nX2.0Y2.0\nM30\n").expect("reads");
        assert!(up.holes.is_empty());
        assert_eq!(up.warnings, ["1 line(s) not defined by XNC were omitted"]);
    }

    #[test]
    fn altiums_fixed_point_coordinates() {
        let f = read(
            b"M48\n;FILE_FORMAT=4:4\nMETRIC,LZ\n;TYPE=PLATED\nT01F00S00C0.3000\n%\nT01\n\
              X0006Y0009\nX00138Y00125\nY0005\nM30\n",
        )
        .expect("reads");
        assert_eq!(f.plating(), Some((true, PlatingSource::TypeComment)));
        let at: Vec<(f64, f64)> = f.holes.iter().map(|h| (h.at.x, h.at.y)).collect();
        assert!(near(at[0].0, 6.0) && near(at[0].1, 9.0), "{at:?}");
        assert!(near(at[1].0, 13.8) && near(at[1].1, 12.5), "{at:?}");
        assert!(near(at[2].0, 13.8) && near(at[2].1, 5.0), "{at:?}");
        assert!(near(f.holes[0].diameter, 0.3));
    }

    // Original hand-written CC0 text: the number template of the unit line.
    #[test]
    fn the_unit_lines_number_template_places_the_point() {
        let f = read(
            b"M48\nMETRIC,LZ,000.000\n; a comment\nT01C2.501\nT02C3.000\n%\nT01\n\
              X218180Y080594\nX2Y05\nM30\n",
        )
        .expect("reads");
        let at: Vec<(f64, f64)> = f.holes.iter().map(|h| (h.at.x, h.at.y)).collect();
        assert_eq!(at.len(), 2);
        assert!(near(at[0].0, 218.18) && near(at[0].1, 80.594), "{at:?}");
        assert!(near(at[1].0, 200.0) && near(at[1].1, 50.0), "{at:?}");
        assert!(near(f.holes[0].diameter, 2.501));
        assert_eq!(f.resolution, Some(0.001));
        let inch = read(b"M48\nINCH,LZ,00.0000\nT1C0.1\n%\nT1\nX01Y-005\nM30\n").expect("reads");
        let at = inch.holes[0].at;
        assert!(near(at.x, 25.4) && near(at.y, -12.7), "{at:?}");
    }

    #[test]
    fn a_unit_line_we_do_not_read_is_named() {
        for line in [
            "METRIC,LZ,000.00a",
            "METRIC,LZ,000000",
            "METRIC,LZ,.000",
            "METRIC,LZ,00000000.000",
            "METRIC,LZ,000.000,1",
            "METRIC,LZ,",
            "METRIC,,000.000",
            "METRIC,000.000",
        ] {
            let text = format!("M48\n{line}\nT1C1.0\n%\nM30\n");
            let error = read(text.as_bytes()).expect_err(line);
            assert!(error.contains(&format!("unit line {line}")), "{error}");
        }
        // The header of tests/hostile.rs: its second template has more digits than we read.
        assert!(
            read(b"M48\nMETRIC,TZ,000.000\nMETRIC,LZ,00.0000000000000000000000\n%\nM30\n").is_err()
        );
    }

    #[test]
    fn a_template_and_a_file_format_that_disagree_are_refused() {
        let comment = ";FILE_FORMAT=4:4\n";
        let unit = "METRIC,LZ,000.000\n";
        for head in [format!("{comment}{unit}"), format!("{unit}{comment}")] {
            let error = read(format!("M48\n{head}%\nM30\n").as_bytes()).expect_err("refuses");
            assert!(error.contains("disagree"), "{error}");
        }
        let same = format!("M48\n;FILE_FORMAT=3:3\n{unit}T1C1.0\n%\nT1\nX001Y002\nM30\n");
        let f = read(same.as_bytes()).expect("reads");
        assert!(near(f.holes[0].at.x, 1.0) && near(f.holes[0].at.y, 2.0));
    }

    // Original hand-written fixture, released under CC0 1.0.
    // Two 0.8 mm slots, endpoints (1,2)-(3,2), one per plating class;
    // a plated via drill at (4,2), and an unattributed drill at (5,2).
    #[test]
    fn mixed_tools_keep_plating_on_slots_and_vias() {
        let f = read(b"M48\n; #@! TF.FileFunction,MixedPlating,1,2\nMETRIC\n; #@! TA.AperFunction,Plated,PTH,ComponentDrill\nT1C0.8\n; #@! TA.AperFunction,NonPlated,NPTH,ComponentDrill\nT2C0.8\n; #@! TA.AperFunction,Plated,PTH,ViaDrill\nT3C0.3\n; #@! TD\nT4C0.5\n%\nT1\nX1.0Y2.0G85X3.0Y2.0\nT2\nX1.0Y2.0G85X3.0Y2.0\nT3\nX4.0Y2.0\nT4\nX5.0Y2.0\nM30\n").expect("reads");
        assert!(f.mixed());
        assert_eq!(f.span(), Some((1, 2)));
        assert_eq!(
            f.holes.iter().map(|h| h.plated).collect::<Vec<_>>(),
            vec![Some(true), Some(false), Some(true), None]
        );
        assert_eq!(
            f.holes.iter().map(|h| h.via).collect::<Vec<_>>(),
            vec![false, false, true, false]
        );
        for h in &f.holes[..2] {
            assert_eq!(h.at, Point { x: 1.0, y: 2.0 });
            assert_eq!(h.to, Some(Point { x: 3.0, y: 2.0 }));
            assert!(near(h.diameter, 0.8));
        }
    }

    #[test]
    fn bad_files_are_errors() {
        assert!(read(b"X1Y1\n").is_err());
        assert!(read(b"M48\nMETRIC\nT1C0.8\n%\nT2\n").is_err());
        assert!(read(b"M48\nMETRIC\nT1C0.8\n%\nT1\nX1Y1\n").is_err());
        assert!(looks_like_drill(b"; comment\nM48\n"));
        // Original hand-written CC0 rejection case: no unit/format is guessed.
        assert!(looks_like_drill(b"%\nM48\nM72\n%\n"));
        assert!(read(b"%\nM48\nM72\n%\n").is_err());
        assert!(!looks_like_drill(b"%FSLAX46Y46*%"));
    }
}
