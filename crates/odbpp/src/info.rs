//! `misc/info`: one `KEY=VALUE` per line (docs/odbpp/format-notes.md).
use super::*;
use std::collections::BTreeMap;

/// The most lines of `misc/info` we read.
const MAX_INFO_LINES: usize = 1000;
/// The longest value we keep.
const MAX_VALUE_CHARS: usize = 256;

/// The length unit of a job, or of one of its files. We measured it on exports of one board in
/// both units (`tests/inches`, docs/odbpp/format-notes.md, "Units").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// `MM`: lengths are in millimeters, and the sizes in a symbol's name in micrometers.
    Mm,
    /// `INCH`: lengths are in inches, and the sizes in a symbol's name in thousandths of one.
    Inch,
}

/// Millimeters in an inch.
const MM_PER_INCH: f64 = 25.4;

impl Units {
    /// The unit a `UNITS=` value names. `what` is the file, for the error.
    fn parse(value: &str, what: &str) -> Result<Self, ReadError> {
        match value.trim() {
            "MM" => Ok(Self::Mm),
            "INCH" => Ok(Self::Inch),
            other => Err(ReadError::NotYet(format!(
                "{what} is in {} units; only MM and INCH are read",
                other.chars().take(16).collect::<String>()
            ))),
        }
    }

    /// The unit of one file: the one its own `UNITS=` line states, else `job`'s. A file that
    /// states two different units is refused, because we could not tell which of its numbers are
    /// in which.
    pub(super) fn of_file<'a>(
        lines: impl Iterator<Item = &'a str>,
        job: Self,
        what: &str,
    ) -> Result<Self, ReadError> {
        let mut stated = None;
        for value in lines.filter_map(|l| l.strip_prefix("UNITS=")) {
            let units = Self::parse(value, what)?;
            if stated.is_some_and(|before| before != units) {
                return Err(bad(format!("{what} states two different units")));
            }
            stated = Some(units);
        }
        Ok(stated.unwrap_or(job))
    }

    /// A length of the file in millimeters.
    pub(super) fn length(self, value: f64) -> f64 {
        match self {
            Self::Mm => value,
            Self::Inch => value * MM_PER_INCH,
        }
    }

    /// A size in a symbol's name in millimeters: such a size is in a thousandth of the unit.
    pub(super) fn symbol(self, value: f64) -> f64 {
        self.length(value) / 1000.0
    }

    /// A coordinate or a length as the file writes it, in millimeters; `None` when it is no
    /// number or lies outside what a board can have. An angle has no unit: read it with
    /// [`outline::number`].
    pub(super) fn number(self, text: &str) -> Option<f64> {
        text.parse::<f64>()
            .ok()
            .map(|v| self.length(v))
            .filter(|v| v.is_finite() && v.abs() <= outline::MAX_COORD)
    }

    /// The point of two coordinates of the file.
    pub(super) fn point(self, x: &str, y: &str) -> Option<board_model::Point> {
        Some(board_model::Point {
            x: self.number(x)?,
            y: self.number(y)?,
        })
    }
}

/// What `misc/info` says.
#[derive(Clone, Debug, PartialEq)]
pub struct JobInfo {
    pub job_name: Option<String>,
    pub units: Units,
    /// `ODB_VERSION_MAJOR` and `ODB_VERSION_MINOR`, when both are given.
    pub version: Option<(u32, u32)>,
    /// `ODB_SOURCE`: the program family that wrote the job.
    pub source: Option<String>,
    /// `SAVE_APP`: the program and version that last saved it.
    pub save_app: Option<String>,
    /// Keys we do not use (counted in a note).
    pub unknown_keys: usize,
}

fn number(map: &BTreeMap<String, String>, key: &str) -> Result<Option<u32>, ReadError> {
    map.get(key)
        .map(|v| {
            v.parse::<u32>()
                .map_err(|_| bad(format!("misc/info: {key} is not a number")))
        })
        .transpose()
}

pub(super) fn parse(bytes: &[u8]) -> Result<JobInfo, ReadError> {
    let all = lines(bytes, MAX_INFO_BYTES, "misc/info")?;
    if all.len() > MAX_INFO_LINES {
        return Err(bad("misc/info has too many lines"));
    }
    let mut map = BTreeMap::new();
    for line in &all {
        let (k, v) = key_value(line).ok_or_else(|| bad("misc/info: a line is not KEY=VALUE"))?;
        if v.chars().count() > MAX_VALUE_CHARS {
            return Err(bad(format!("misc/info: the value of {k} is too long")));
        }
        if map.insert(k.to_string(), v.to_string()).is_some() {
            return Err(bad(format!("misc/info: {k} is given twice")));
        }
    }
    let units = match map.get("UNITS").map(String::as_str) {
        Some(value) => Units::parse(value, "the ODB++ job")?,
        None => return Err(bad("misc/info has no UNITS")),
    };
    let version = match (
        number(&map, "ODB_VERSION_MAJOR")?,
        number(&map, "ODB_VERSION_MINOR")?,
    ) {
        (Some(major), Some(minor)) => Some((major, minor)),
        _ => None,
    };
    let known = [
        "JOB_NAME",
        "UNITS",
        "ODB_VERSION_MAJOR",
        "ODB_VERSION_MINOR",
        "ODB_SOURCE",
        "CREATION_DATE",
        "SAVE_DATE",
        "SAVE_APP",
    ];
    let get = |k: &str| map.get(k).filter(|v| !v.is_empty()).cloned();
    Ok(JobInfo {
        job_name: get("JOB_NAME"),
        units,
        version,
        source: get("ODB_SOURCE"),
        save_app: get("SAVE_APP"),
        unknown_keys: map.keys().filter(|k| !known.contains(&k.as_str())).count(),
    })
}
