//! Components and feature ownership measured in our CC0 exports.
use super::*;
use board_model::{PartFields, Placement, Point};

const LIMIT: usize = 100_000;
/// The part a copper feature belongs to, and the name of its pin there.
#[derive(Clone, Debug)]
pub(super) struct Pin {
    pub part: String,
    pub number: Option<String>,
}

/// Each owned copper feature's pin, by layer folder, then feature number.
pub(super) type Owners = BTreeMap<String, BTreeMap<usize, Pin>>;

/// A pin name as the board gives it. The exporter writes `NPTH` and a count for a pad without a
/// number (`k10-one-thru-hole-pads`: `NPTH0` on the pad its board leaves unnumbered), which is
/// not a name of the board.
fn pin_name(pin: &str) -> Option<String> {
    let generated = pin
        .strip_prefix("NPTH")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (!generated).then(|| pin.to_string())
}

fn index(words: &[&str], n: usize) -> Option<usize> {
    words.get(n)?.parse::<usize>().ok().filter(|v| *v < LIMIT)
}
/// An angle, which has no unit.
fn angle(words: &[&str], n: usize) -> Option<f64> {
    outline::number(words.get(n)?)
}
fn point(words: &[&str], n: usize, units: Units) -> Option<Point> {
    units.point(words.get(n)?, words.get(n.checked_add(1)?)?)
}
/// One `CMP` record, or why it is left out.
fn component(
    w: &[&str],
    side: Side,
    mirror: &str,
    units: Units,
) -> Result<Placement, &'static str> {
    const UNREAD: &str = "component records that cannot be read";
    let _package = index(w, 1).ok_or(UNREAD)?;
    if *w.get(5).ok_or(UNREAD)? != mirror {
        return Err("component records with an unsupported mirror flag");
    }
    Ok(Placement {
        designator: w.get(6).ok_or(UNREAD)?.to_string(),
        footprint: w.get(7).ok_or(UNREAD)?.to_string(),
        at: point(w, 2, units).ok_or(UNREAD)?,
        rotation_deg: (-angle(w, 4).ok_or(UNREAD)? + 180.0).rem_euclid(360.0) - 180.0,
        side,
        models: Vec::new(),
        models_hidden: false,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    })
}
/// One `TOP` record of a component: the pin's index and its name.
fn pin_record(w: &[&str], mirror: &str, units: Units) -> Option<(usize, Option<String>)> {
    let pin = index(w, 1)?;
    let _ = (point(w, 2, units)?, angle(w, 4)?);
    if *w.get(5)? != mirror {
        return None;
    }
    let _ = (index(w, 6)?, index(w, 7)?);
    Some((pin, pin_name(w.get(8)?)))
}
/// Counts one record that is left out.
fn lose(lost: &mut BTreeMap<&'static str, usize>, kind: &'static str) {
    let n = lost.entry(kind).or_default();
    *n = n.saturating_add(1);
}

pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
) -> Result<(Owners, Vec<Note>), ReadError> {
    let mut pins = BTreeMap::new();
    let mut references = BTreeSet::new();
    // The next number to try for each reference that both sides hold.
    let mut suffixes = BTreeMap::<String, usize>::new();
    let mut renamed = 0usize;
    let mut dropped = 0usize;
    let mut field_tally = PartFields::default();
    let mut names = Budget::new(
        MAX_PART_NAME_BYTES,
        "the pins repeat too many bytes of part names",
    );
    let mut lost = BTreeMap::<&'static str, usize>::new();
    // The component files, and every reference written in them: a number added to tell two parts
    // apart must not spell a third.
    let mut files = Vec::new();
    let mut written = BTreeSet::<String>::new();
    for layer in job.matrix.layers.iter().filter(|l| l.kind == "COMPONENT") {
        let (side, code, mirror) = match layer.name.as_str() {
            "COMP_+_TOP" => (Side::Top, "T", "N"),
            "COMP_+_BOT" => (Side::Bottom, "B", "M"),
            _ => {
                dropped = dropped.saturating_add(1);
                continue;
            }
        };
        let path = layer_path(step, &layer.name, "components")
            .ok_or_else(|| bad("invalid component layer"))?;
        // A side without parts has no components file (`k10-empty-outline`).
        let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
            continue;
        };
        for line in text_lines(&bytes, MAX_FEATURE_BYTES, "components")? {
            let mut words = line.split_whitespace();
            if words.next() == Some("CMP") && written.len() < LIMIT {
                // The sixth word after `CMP` is the reference.
                if let Some(reference) = words.nth(5) {
                    written.insert(reference.to_string());
                }
            }
        }
        files.push((side, code, mirror, bytes));
    }
    for (side, code, mirror, bytes) in &files {
        let (side, code, mirror) = (*side, *code, *mirror);
        let mut current = None;
        let mut count = 0usize;
        let all = text_lines(bytes, MAX_FEATURE_BYTES, "components")?;
        let units = Units::of_file(&all, job.info.units, "the components file")?;
        for line in all {
            let w: Vec<_> = line.split_whitespace().collect();
            match w.first().copied() {
                Some(s) if s.starts_with("UNITS=") => {}
                Some("CMP") => {
                    if count >= LIMIT || board.components.len() >= LIMIT {
                        return Err(bad("component count limit"));
                    }
                    // `eda/data` names a component by its place among all the records, so one
                    // that is left out keeps its place.
                    let place = count;
                    count = count.saturating_add(1);
                    match component(&w, side, mirror, units) {
                        Ok(mut part) => {
                            // KiCad keeps references apart within a side only (two sides of a
                            // board may both write `REF**`), and ownership goes by the reference.
                            let mut reference = part.designator.clone();
                            if !references.insert(reference.clone()) {
                                let next = suffixes.entry(reference.clone()).or_insert(1);
                                let mut tries = 0usize;
                                reference = loop {
                                    let candidate = format!("{reference}_{next}");
                                    *next = next.saturating_add(1);
                                    tries = tries.saturating_add(1);
                                    if tries > LIMIT {
                                        return Err(bad("component reference limit"));
                                    }
                                    if !written.contains(&candidate)
                                        && references.insert(candidate.clone())
                                    {
                                        break candidate;
                                    }
                                };
                                names.spend(reference.len())?;
                                renamed = renamed.saturating_add(1);
                                part.designator = reference;
                            }
                            current = Some((Some(board.components.len()), place));
                            board.components.push(part);
                        }
                        Err(why) => {
                            current = Some((None, place));
                            lose(&mut lost, why);
                        }
                    }
                }
                Some("PRP") if w.get(1) == Some(&"Value") => {
                    let value = line
                        .strip_prefix("PRP Value ")
                        .and_then(|s| s.strip_prefix('\''))
                        .and_then(|s| s.strip_suffix('\''));
                    match (current, value) {
                        (None, _) => lose(&mut lost, "values that follow no component"),
                        // Its component is already counted.
                        (Some((None, _)), _) => {}
                        (_, None) => lose(&mut lost, "component values that cannot be read"),
                        (Some((Some(i), _)), Some(value)) => {
                            if let Some(c) = board.components.get_mut(i) {
                                c.comment = value.into();
                            }
                        }
                    }
                }
                // Every other property is a data field of the part: `PRP name 'value'`, the value
                // from the first quote to the last.
                Some("PRP") => {
                    let i = match current {
                        None => {
                            lose(&mut lost, "data fields that follow no component");
                            continue;
                        }
                        // Its component is already counted.
                        Some((None, _)) => continue,
                        Some((Some(i), _)) => i,
                    };
                    let Some(name) = w.get(1).copied() else {
                        lose(&mut lost, "data fields that cannot be read");
                        continue;
                    };
                    let value = line
                        .trim_start()
                        .strip_prefix("PRP")
                        .and_then(|rest| rest.trim_start().strip_prefix(name))
                        .and_then(|rest| rest.trim().strip_prefix('\''))
                        .and_then(|rest| rest.strip_suffix('\''));
                    match (board.components.get_mut(i), value) {
                        (Some(c), Some(value)) => field_tally.add(&mut c.properties, name, value),
                        _ => dropped = dropped.saturating_add(1),
                    }
                }
                Some("TOP") => {
                    let Some((i, place)) = current else {
                        lose(&mut lost, "pin records that follow no component");
                        continue;
                    };
                    let Some(i) = i else { continue };
                    let Some((pin, number)) = pin_record(&w, mirror, units) else {
                        lose(&mut lost, "pin records that cannot be read");
                        continue;
                    };
                    if pins.len() >= LIMIT {
                        return Err(bad("pin count limit"));
                    }
                    let part = names.copy(
                        &board
                            .components
                            .get(i)
                            .ok_or_else(|| bad("missing component"))?
                            .designator,
                    )?;
                    if pins
                        .insert((code.to_string(), place, pin), Pin { part, number })
                        .is_some()
                    {
                        return Err(bad("duplicate component pin"));
                    }
                }
                Some(s) if s.starts_with('#') || s.starts_with('@') => (),
                _ => dropped = dropped.saturating_add(1),
            }
        }
    }
    let mut owners = Owners::new();
    let mut owned = 0usize;
    let mut geometry = 0usize;
    if let Some(bytes) = tree.file(&format!("steps/{step}/eda/data"), MAX_FEATURE_BYTES)? {
        let mut layers = Vec::new();
        let mut owner = None;
        for line in text_lines(&bytes, MAX_FEATURE_BYTES, "eda/data")? {
            let w: Vec<_> = line.split_whitespace().collect();
            match w.first().copied() {
                Some("LYR") => layers = w.iter().skip(1).map(|s| s.to_string()).collect(),
                Some("SNT") => {
                    owner = if w.get(1) == Some(&"TOP") {
                        let key = w
                            .get(2)
                            .zip(index(&w, 3))
                            .zip(index(&w, 4))
                            .map(|((code, part), pin)| (code.to_string(), part, pin));
                        if key.is_none() {
                            lose(&mut lost, "pin link records that cannot be read");
                        }
                        key.and_then(|key| {
                            let pin = pins.get(&key);
                            if pin.is_none() && !files.iter().any(|f| f.1 == key.0) {
                                lose(&mut lost, "pin links to a side without a components file");
                            }
                            pin
                        })
                    } else {
                        None
                    };
                }
                Some("NET") => owner = None,
                Some("FID") if w.get(1) == Some(&"C") => {
                    // The feature is a position in the layer's features file, which may hold
                    // more records than LIMIT; it is only a key, and the count of keys is
                    // bounded below.
                    let link = index(&w, 2)
                        .and_then(|at| layers.get(at))
                        .zip(w.get(3).and_then(|v| v.parse::<usize>().ok()));
                    let Some((layer, feature)) = link else {
                        lose(&mut lost, "pad links that cannot be read");
                        continue;
                    };
                    if let Some(pin) = owner {
                        if owned >= LIMIT {
                            return Err(bad("ownership count limit"));
                        }
                        owned = owned.saturating_add(1);
                        names.spend(pin.part.len())?;
                        names.spend(pin.number.as_ref().map_or(0, String::len))?;
                        let layer_owners = owners.entry(layer.clone()).or_default();
                        if layer_owners.insert(feature, pin.clone()).is_some() {
                            return Err(bad("duplicate pad ownership"));
                        }
                    }
                }
                Some("PKG" | "PIN" | "CT" | "OB" | "OS" | "OE" | "CE") => {
                    geometry = geometry.saturating_add(1)
                }
                Some(s)
                    if s.starts_with('#')
                        || s.starts_with('@')
                        || s.starts_with("UNITS=")
                        || matches!(s, "HDR" | "NET" | "FID") => {}
                _ => dropped = dropped.saturating_add(1),
            }
        }
    }
    let mut notes = field_tally.notes();
    if renamed > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "ODB++: {renamed} component reference(s) written twice are told apart by a \
                 number; their own spelling is omitted"
            ),
        });
    }
    for (n, what) in [
        (
            dropped,
            "component records or layers without supported content",
        ),
        (
            geometry,
            "package geometry records (no 3D body established)",
        ),
    ] {
        if n > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("ODB++: {n} {what} are omitted"),
            });
        }
    }
    for (what, n) in lost {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("ODB++: {n} {what} are omitted"),
        });
    }
    // As in IPC-2581: the export carries no body or height (format notes, "Bodies"), so each
    // package gets one note and the command supplies bodies as for other formats without them.
    let packages: BTreeSet<&str> = board
        .components
        .iter()
        .map(|c| c.footprint.as_str())
        .collect();
    for package in packages {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("No 3D body available for package {package}"),
        });
    }
    Ok((owners, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Files(Vec<u8>, Vec<u8>);
    impl Tree for Files {
        fn file(&self, path: &str, _: usize) -> Result<Option<Vec<u8>>, ReadError> {
            Ok(Some(if path.ends_with("components") {
                self.0.clone()
            } else {
                self.1.clone()
            }))
        }
        fn head(&self, _: &str, _: usize) -> Result<Option<Vec<u8>>, ReadError> {
            Ok(None)
        }
    }
    #[test]
    fn a_generated_name_is_not_a_pad_number() {
        assert_eq!(pin_name("1"), Some("1".to_string()));
        assert_eq!(pin_name("NPTH"), Some("NPTH".to_string()));
        assert_eq!(pin_name("NPTH0"), None);
    }
    #[test]
    fn hostile_parts_and_eda() {
        let job = read_job(
            include_bytes!("../tests/boards/k10-one-resistor/misc/info"),
            include_bytes!("../tests/boards/k10-one-resistor/matrix/matrix"),
        )
        .unwrap();
        let good = include_bytes!(
            "../tests/boards/k10-one-resistor/steps/pcb/layers/comp_+_top/components"
        )
        .to_vec();
        let run = |components: Vec<u8>, eda: Vec<u8>| {
            read(&job, &Files(components, eda), "pcb", &mut Board::default())
        };
        for bytes in [vec![255], vec![b'x'; MAX_LINE_BYTES + 1]] {
            assert!(run(bytes.clone(), Vec::new()).is_err());
            assert!(run(good.clone(), bytes).is_err());
        }
        let noted = |found: Result<(Owners, Vec<Note>), ReadError>, what: &str| {
            found.is_ok_and(|(_, notes)| notes.iter().any(|n| n.message.contains(what)))
        };
        for (bytes, what) in [
            (
                &b"CMP 0 NaN 0 0 N R1 P"[..],
                "component records that cannot be read",
            ),
            (
                b"CMP 9999999999999999999999 0 0 0 N R1 P",
                "component records that cannot be read",
            ),
            (
                b"TOP 0 0 0 0 N 0 0 1",
                "pin records that follow no component",
            ),
        ] {
            assert!(noted(run(bytes.to_vec(), Vec::new()), what), "{what}");
        }
        for (bytes, what) in [
            (
                &b"LYR f.cu\nSNT TOP T 999999999999999999999 0"[..],
                "pin link records that cannot be read",
            ),
            (b"FID C 100000 0", "pad links that cannot be read"),
        ] {
            assert!(noted(run(good.clone(), bytes.to_vec()), what), "{what}");
        }
    }

    /// Component files of the top side and, when given, the bottom side; and `eda/data`.
    fn two_sides(
        top: &str,
        bottom: Option<&str>,
        eda: &str,
    ) -> Result<(Board, Vec<Note>), ReadError> {
        struct Sides<'a>(&'a str, Option<&'a str>, &'a str);
        impl Tree for Sides<'_> {
            fn file(&self, path: &str, _: usize) -> Result<Option<Vec<u8>>, ReadError> {
                let text = if path.ends_with("comp_+_top/components") {
                    Some(self.0)
                } else if path.ends_with("comp_+_bot/components") {
                    self.1
                } else {
                    Some(self.2)
                };
                Ok(text.map(|t| t.as_bytes().to_vec()))
            }
            fn head(&self, _: &str, _: usize) -> Result<Option<Vec<u8>>, ReadError> {
                Ok(None)
            }
        }
        const MATRIX: &str = "STEP {\nCOL=1\nNAME=PCB\n}\n\
LAYER {\nROW=1\nCONTEXT=BOARD\nTYPE=COMPONENT\nNAME=COMP_+_TOP\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=2\nCONTEXT=BOARD\nTYPE=COMPONENT\nNAME=COMP_+_BOT\nPOLARITY=POSITIVE\n}\n";
        let job = read_job(
            include_bytes!("../tests/boards/k10-one-resistor/misc/info"),
            MATRIX.as_bytes(),
        )?;
        let mut board = Board::default();
        let (_, notes) = read(&job, &Sides(top, bottom, eda), "pcb", &mut board)?;
        Ok((board, notes))
    }

    #[test]
    fn an_added_number_never_takes_a_written_reference() -> Result<(), ReadError> {
        let (board, _) = two_sides(
            "CMP 0 1 1 0 N R1 P\n",
            Some("CMP 0 2 2 0 M R1 P\nCMP 0 3 3 0 M R1_1 P\n"),
            "",
        )?;
        let names: Vec<&str> = board
            .components
            .iter()
            .map(|c| c.designator.as_str())
            .collect();
        assert_eq!(names, ["R1", "R1_2", "R1_1"]);
        Ok(())
    }

    #[test]
    fn pin_links_to_a_side_without_its_file_are_counted() -> Result<(), ReadError> {
        let top = "CMP 0 1 1 0 N R1 P\nTOP 0 1 1 0 N 0 0 1\n";
        // One link to the top pin, two to the bottom side, whose file is missing.
        let eda = "SNT TOP T 0 0\nSNT TOP B 0 0\nSNT TOP B 0 1\n";
        let (_, notes) = two_sides(top, None, eda)?;
        assert!(
            notes.iter().any(|n| n.message
                == "ODB++: 2 pin links to a side without a components file are omitted"),
            "{notes:?}"
        );
        Ok(())
    }

    #[test]
    fn properties_become_the_fields_of_their_part() -> Result<(), ReadError> {
        let job = read_job(
            include_bytes!("../tests/boards/k10-one-resistor/misc/info"),
            include_bytes!("../tests/boards/k10-one-resistor/matrix/matrix"),
        )?;
        let good = String::from_utf8_lossy(include_bytes!(
            "../tests/boards/k10-one-resistor/steps/pcb/layers/comp_+_top/components"
        ));
        // KiCad 10.0.9 writes a space in a name as `_` and leaves quotes in a value as they are.
        let edited = good.replace(
            "PRP Value '10k'\n",
            "PRP Value '10k'\nPRP MPN 'RC0603-10K'\nPRP Part_Number 'A 'B' C'\nPRP MPN 'x'\n\
             PRP Unquoted y\n",
        );
        assert_ne!(edited, good);
        let mut board = Board::default();
        let (_, notes) = read(
            &job,
            &Files(edited.into_bytes(), Vec::new()),
            "pcb",
            &mut board,
        )?;
        let fields: Vec<(&str, &str)> = board
            .components
            .iter()
            .flat_map(|c| &c.properties)
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("Datasheet", ""),
                ("Description", ""),
                ("MPN", "RC0603-10K"),
                ("MPN_2", "x"),
                ("Part_Number", "A 'B' C"),
            ]
        );
        assert!(notes
            .iter()
            .any(|n| n.message.starts_with("1 part field(s) numbered")));
        assert!(notes.iter().any(|n| n
            .message
            .starts_with("ODB++: 1 component records or layers")));
        Ok(())
    }
}
