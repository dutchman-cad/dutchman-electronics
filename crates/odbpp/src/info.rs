//! `misc/info`: one `KEY=VALUE` per line (docs/odbpp/format-notes.md).
use super::*;
use std::collections::BTreeMap;

/// The most lines of `misc/info` we read.
const MAX_INFO_LINES: usize = 1000;
/// The longest value we keep.
const MAX_VALUE_CHARS: usize = 256;

/// The length unit of the job. Only millimeters are measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    Mm,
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
        Some("MM") => Units::Mm,
        Some(other) => {
            return Err(ReadError::NotYet(format!(
                "ODB++ units {other}: only MM exports are measured"
            )))
        }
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
