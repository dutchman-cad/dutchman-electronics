//! Two runs give the same bytes, and a file that went through our own reader and writer once does
//! not change when it goes through them again.
//!
//! The first reading of a new file may lose what its format or our reader does not hold;
//! `every_board_counts.rs` compares that with the source. From then on nothing may be lost, grow,
//! or drift. A neutral document holds everything, so it may not change even the first time.
//!
//! This runs the command itself, with its files, so the project file, the custom rules file, and
//! the 3D model files count too.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "easyeda",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::ReadOutcome;
use dutchman_board_core::Budget;
use dutchman_electronics::convert::Target;
use every_board::{command, every_format, Scratch, Source};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[path = "support/every_board.rs"]
mod every_board;

/// The board data names the file that it was made from, and the second reading has another one.
fn without_input_name(bytes: &[u8]) -> Vec<u8> {
    let mut data: Value = serde_json::from_slice(bytes).unwrap();
    if let Some(data) = data.as_object_mut() {
        data.remove("board");
        data.remove("source");
    }
    serde_json::to_vec_pretty(&data).unwrap()
}

/// The bytes of each written file, by its path from the folder of the board.
fn contents(folder: &Path, written: &[PathBuf]) -> BTreeMap<PathBuf, Vec<u8>> {
    written
        .iter()
        .map(|path| {
            let name = path.strip_prefix(folder).unwrap_or(path).to_path_buf();
            let mut bytes = std::fs::read(path).unwrap();
            if name.to_string_lossy().ends_with(".board-data.json") {
                bytes = without_input_name(&bytes);
            }
            (name, bytes)
        })
        .collect()
}

/// A value as a line that does not depend on the IDs, on the last digits of a number, or on the
/// corner at which a ring starts. `name` is the field that holds it.
fn without_ids(value: &Value, name: &str) -> String {
    match value {
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields
                .iter()
                .filter(|(name, _)| !name.ends_with("_id") && !name.ends_with("_ids"))
                .map(|(name, value)| format!("{name}:{}", without_ids(value, name)))
                .collect();
            fields.sort();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let mut items: Vec<_> = items.iter().map(|item| without_ids(item, "")).collect();
            // These fields hold closed rings. A route or a path is not turned.
            if matches!(name, "points" | "vertices" | "outline") {
                // The first ring in the order of text starts at a least item, and few are least.
                let least = items.iter().min().cloned();
                let turned = (0..items.len())
                    .filter(|&by| items.get(by) == least.as_ref())
                    .map(|by| [&items[by..], &items[..by]].concat())
                    .min();
                items = turned.unwrap_or_default();
            }
            format!("[{}]", items.join(","))
        }
        Value::Number(number) => {
            // To a millionth, by way of a thousandth of that, so that a value halfway between
            // two millionths does not go either way with its last digit.
            let billionths = (number.as_f64().unwrap() * 1e9).round();
            format!("{}", (billionths / 1e3).round() + 0.0)
        }
        other => other.to_string(),
    }
}

/// Circuit JSON lists its elements by their IDs as text, `graphic-10` before `graphic-2`, and
/// our reader numbers them in the order of the file. So the order of the elements, and of the
/// lists of the board data that follow it, says nothing. Everything else must stay.
fn without_order(files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for (name, bytes) in files {
        let name = name.to_string_lossy();
        let lines = if name.ends_with(".circuit.json") {
            let elements: Vec<Value> = serde_json::from_slice(bytes).unwrap();
            let mut lines: Vec<_> = elements.iter().map(|e| without_ids(e, "")).collect();
            lines.sort();
            lines
        } else if name.ends_with(".board-data.json") {
            let mut data: Value = serde_json::from_slice(bytes).unwrap();
            for list in data.as_object_mut().unwrap().values_mut() {
                if let Some(list) = list.as_array_mut() {
                    list.sort_by_cached_key(Value::to_string);
                }
            }
            vec![serde_json::to_string_pretty(&data).unwrap()]
        } else {
            continue;
        };
        *bytes = lines.join("\n").into_bytes();
    }
}

/// Where two sets of files differ, in words.
fn difference(
    first: &BTreeMap<PathBuf, Vec<u8>>,
    second: &BTreeMap<PathBuf, Vec<u8>>,
) -> Vec<String> {
    let (names, others): (Vec<_>, Vec<_>) = (first.keys().collect(), second.keys().collect());
    if names != others {
        return vec![format!("the files are {names:?}, then {others:?}")];
    }
    let mut found = Vec::new();
    for (name, bytes) in first {
        let other = &second[name];
        if bytes == other {
            continue;
        }
        let same = bytes.iter().zip(other).take_while(|(a, b)| a == b).count();
        // A few words on each side of the first byte that differs.
        let near = |bytes: &[u8]| {
            let from = same.saturating_sub(80);
            let to = bytes.len().min(same + 80);
            String::from_utf8_lossy(&bytes[from.min(to)..to]).into_owned()
        };
        found.push(format!(
            "{} differs from byte {same}: {:?}, then {:?}",
            name.display(),
            near(bytes),
            near(other)
        ));
    }
    found
}

fn check(source: &Source, target: Target) -> Vec<String> {
    let scratch = Scratch::new(&format!("{}-{target:?}", source.name));
    let run = |input: &Path, name: &str| {
        let folder = scratch.0.join(name);
        let shown = command(input, target, &folder)?;
        Ok::<_, String>((contents(&folder, &shown.written), shown))
    };
    let (first, shown) = match run(&source.path, "first") {
        Ok(first) => first,
        // A refusal must be the same refusal twice.
        Err(why) => {
            return match run(&source.path, "second") {
                Err(again) if again == why => Vec::new(),
                Err(again) => vec![format!("{target:?}: refused with {why:?}, then {again:?}")],
                Ok(_) => vec![format!("{target:?}: refused with {why:?}, then written")],
            };
        }
    };
    let mut wrong = Vec::new();
    match run(&source.path, "second") {
        Ok((second, _)) => wrong.extend(
            difference(&first, &second)
                .into_iter()
                .map(|w| format!("two runs: {w}")),
        ),
        Err(why) => wrong.push(format!("the second run is refused: {why}")),
    }
    let board = shown.board();
    let again = match target {
        Target::Neutral => {
            // A neutral document is one file: what stands beside it is made from the source board.
            let mut first = first;
            first.retain(|name, _| name.as_os_str() == every_board::file_name(target));
            neutral_again(board).map(|again| (first, again))
        }
        _ => run(board, "again").and_then(|(mut again, shown)| {
            let (mut third, shown) = run(shown.board(), "third")?;
            // The board data tells of the file that was read, so it is one trip behind the new
            // board: a KiCad file of a board without a solder mask gets the mask's layers on the
            // second trip, and KiCad's own rule then makes the board's core thinner. It has to
            // stay the same from the next trip on.
            let data = |name: &&PathBuf| name.to_string_lossy().ends_with(".board-data.json");
            let late: Vec<PathBuf> = again
                .keys()
                .filter(data)
                .filter(|name| third.contains_key(*name) && again.get(*name) != third.get(*name))
                .cloned()
                .collect();
            if target == Target::Kicad && !late.is_empty() {
                let (mut fourth, _) = run(shown.board(), "fourth")?;
                for name in late {
                    if let (Some(before), Some(after)) = (third.remove(&name), fourth.remove(&name))
                    {
                        again.insert(name.clone(), before);
                        third.insert(name, after);
                    }
                }
            }
            if target == Target::Tscircuit {
                without_order(&mut again);
                without_order(&mut third);
            }
            Ok((again, third))
        }),
    };
    match again {
        Ok((before, after)) => wrong.extend(
            difference(&before, &after)
                .into_iter()
                .map(|w| format!("read and written again: {w}")),
        ),
        Err(why) => wrong.push(format!("the new file cannot be converted again: {why}")),
    }
    wrong
        .into_iter()
        .map(|what| format!("{target:?}: {what}"))
        .collect()
}

/// The command does not read a neutral document, so its own reader does it here.
fn neutral_again(board: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, String> {
    let budget = Budget::default();
    let bytes = std::fs::read(board).map_err(|error| error.to_string())?;
    let read = dutchman_board_format_neutral::decode(&bytes, &budget)
        .map_err(|refusal| refusal.to_string())?;
    let written = dutchman_board_format_neutral::encode(&read.document, &budget)
        .map_err(|refusal| refusal.to_string())?;
    let name = PathBuf::from(every_board::file_name(Target::Neutral));
    Ok(BTreeMap::from([(name, written.bytes)]))
}

fn to_kicad(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Kicad)
}

fn to_circuit_json(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Tscircuit)
}

fn to_neutral(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Neutral)
}

mod kicad {
    use super::*;

    every_format!(to_kicad);
}

mod circuit_json {
    use super::*;

    every_format!(to_circuit_json);
}

mod neutral {
    use super::*;

    every_format!(to_neutral);
}
