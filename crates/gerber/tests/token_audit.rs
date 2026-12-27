//! Keep the support inventory equal to the kinds in our CC0 fabrication sets.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::Path;

type Kinds = BTreeSet<String>;
const DOC: &str = include_str!("../../../docs/support/gerber.md");

fn add(kinds: &mut Kinds, group: &str, value: &str) {
    kinds.insert(format!("{group}:{value}"));
}

fn attribute(kinds: &mut Kinds, group: &str, text: &str) {
    let (name, value) = text.split_once(',').unwrap_or((text, ""));
    let key = if name.ends_with(".FileFunction")
        || name.ends_with(".FilePolarity")
        || name.ends_with(".AperFunction")
    {
        let value = if group == "drill" && name == "TA.AperFunction" {
            value
        } else {
            value.split(',').next().unwrap()
        };
        format!("{name}:{value}")
    } else {
        name.to_string()
    };
    add(kinds, group, &key);
}

fn layer(kinds: &mut Kinds, text: &str) {
    // Percent-delimited extended blocks contain star-delimited records. Macro
    // bodies must be scanned separately: their numbers are not D/G commands.
    for (index, block) in text.split('%').enumerate() {
        let records: Vec<_> = block
            .split('*')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if index % 2 == 1 {
            if let Some(name) = records.first().and_then(|s| s.strip_prefix("AM")) {
                add(kinds, "command", "AM");
                add(kinds, "template", name);
                for record in records.iter().skip(1).filter(|s| !s.starts_with('$')) {
                    let primitive = record.split([',', ' ']).next().unwrap();
                    add(kinds, "primitive", primitive);
                }
                continue;
            }
            for record in records {
                if let Some(rest) = record.strip_prefix("ADD") {
                    add(kinds, "command", "AD");
                    let template = rest
                        .trim_start_matches(|c: char| c.is_ascii_digit())
                        .split(',')
                        .next()
                        .unwrap();
                    add(kinds, "template", template);
                } else if record.starts_with("TF")
                    || record.starts_with("TA")
                    || record.starts_with("TO")
                {
                    add(kinds, "command", &record[..2]);
                    attribute(kinds, "attribute", record);
                } else if record.starts_with("TD") {
                    add(kinds, "command", record);
                } else if record.starts_with("FS") || record.starts_with("MO") {
                    add(kinds, "command", &record[..2]);
                    add(
                        kinds,
                        "command",
                        &format!("{}:{}", &record[..2], &record[2..]),
                    );
                } else {
                    add(kinds, "command", record);
                }
            }
        } else {
            for record in records {
                if record.starts_with("G04") {
                    add(kinds, "command", "G04");
                    continue;
                }
                let mut chars = record.chars().peekable();
                while let Some(letter) = chars.next() {
                    let mut value = String::new();
                    while chars.peek().is_some_and(|c| !c.is_ascii_alphabetic()) {
                        value.push(chars.next().unwrap());
                    }
                    match letter {
                        'D' => add(
                            kinds,
                            "command",
                            if value.parse::<u32>().unwrap() >= 10 {
                                "Dn"
                            } else {
                                match value.as_str() {
                                    "01" => "D01",
                                    "02" => "D02",
                                    "03" => "D03",
                                    _ => panic!("unexpected operation {value}"),
                                }
                            },
                        ),
                        'X' | 'Y' | 'I' | 'J' => {
                            add(kinds, "command", "coordinates");
                            add(kinds, "command", &letter.to_string());
                        }
                        _ => add(kinds, "command", &format!("{letter}{value}")),
                    }
                }
            }
        }
    }
}

fn drill(kinds: &mut Kinds, text: &str) {
    for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(attr) = line.strip_prefix("; #@! ") {
            attribute(kinds, "drill", attr);
        } else if line.starts_with(";TYPE=") || line.starts_with(";FILE_FORMAT=") {
            add(kinds, "drill", line);
        } else if line.starts_with(';') {
            add(kinds, "drill", "comment");
        } else if let Some(tool) = line.strip_prefix('T') {
            let letters: String = tool.chars().filter(char::is_ascii_alphabetic).collect();
            add(kinds, "drill", &format!("Tn{letters}"));
        } else if line.starts_with('X') || line.starts_with('Y') {
            let axes: String = line.chars().filter(|c| matches!(c, 'X' | 'Y')).collect();
            add(kinds, "drill", &axes);
            if line.contains("G85") {
                add(kinds, "drill", "G85");
            }
        } else if line.starts_with("G00") || line.starts_with("G01") {
            add(kinds, "drill", &line[..3]);
        } else {
            add(kinds, "drill", line);
        }
    }
}

fn walk(path: &Path, kinds: &mut Kinds) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, kinds);
        } else if path.file_name().and_then(|s| s.to_str()) == Some(".gitattributes") {
            // Repository settings that keep the exports byte for byte, not a fixture.
            continue;
        } else {
            // Nested route exports inherit their set's declaration.
            let readme = path
                .ancestors()
                .map(|dir| dir.join("README.txt"))
                .find(|file| file.is_file())
                .unwrap();
            assert!(std::fs::read_to_string(readme)
                .unwrap()
                .contains("Released under CC0 1.0"));
            let text = std::fs::read_to_string(&path).unwrap();
            if text.trim_start().starts_with("M48") {
                drill(kinds, &text);
            } else if text.trim_start().starts_with('%') || text.trim_start().starts_with("G04") {
                layer(kinds, &text);
            } else {
                assert!(
                    matches!(
                        path.extension().and_then(|s| s.to_str()),
                        Some("txt" | "gbrjob")
                    ),
                    "unclassified fixture: {}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn the_audit_names_exactly_the_kinds_on_our_boards() {
    let mut observed = Kinds::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards"),
        &mut observed,
    );
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fab-set/full"),
        &mut observed,
    );
    let documented: Kinds = DOC
        .lines()
        .filter(|line| line.starts_with("| "))
        .filter_map(|line| line.split('|').nth(4))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .map(str::to_string)
        .collect();
    let missing: Vec<_> = observed.difference(&documented).collect();
    let stale: Vec<_> = documented.difference(&observed).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "missing rows: {missing:?}\nstale rows: {stale:?}"
    );
}

#[test]
fn scanners_keep_unknown_kinds_visible() {
    let mut kinds = Kinds::new();
    layer(
        &mut kinds,
        "%MOZZ*%%AMFuture*99,1*%%ADD10Future,1*%%TF.Future,x*%G99*D10*X1Y2D03*",
    );
    drill(&mut kinds, "M48\n; #@! TF.Future,x\nT1C1\n%\nG99\nM30");
    for key in [
        "command:MO:ZZ",
        "template:Future",
        "primitive:99",
        "attribute:TF.Future",
        "command:G99",
        "drill:TF.Future",
        "drill:G99",
    ] {
        assert!(kinds.contains(key), "missing {key}");
    }
}
