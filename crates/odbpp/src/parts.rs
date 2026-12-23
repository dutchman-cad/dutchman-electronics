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

fn word<'a>(words: &[&'a str], n: usize) -> Result<&'a str, ReadError> {
    words
        .get(n)
        .copied()
        .ok_or_else(|| bad("short part record"))
}
fn index(words: &[&str], n: usize) -> Result<usize, ReadError> {
    let v = word(words, n)?.parse::<usize>().map_err(bad)?;
    if v >= LIMIT {
        return Err(bad("part index limit"));
    }
    Ok(v)
}
fn number(words: &[&str], n: usize) -> Result<f64, ReadError> {
    outline::number(word(words, n)?).ok_or_else(|| bad("invalid part number"))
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
        let mut current = None;
        let mut count = 0usize;
        for line in text_lines(&bytes, MAX_FEATURE_BYTES, "components")? {
            let w: Vec<_> = line.split_whitespace().collect();
            match w.first().copied() {
                Some(s) if s.starts_with("UNITS=") => {
                    outline::units(line.trim_start_matches("UNITS="), "the components file")?;
                }
                Some("CMP") => {
                    if count >= LIMIT || board.components.len() >= LIMIT {
                        return Err(bad("component count limit"));
                    }
                    let _package = index(&w, 1)?;
                    if word(&w, 5)? != mirror {
                        return Err(bad("unsupported component mirror"));
                    }
                    let mut reference = word(&w, 6)?.to_string();
                    // KiCad keeps references apart within a side only (two sides of a board
                    // may both write `REF**`), and ownership goes by the reference.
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
                            if references.insert(candidate.clone()) {
                                break candidate;
                            }
                        };
                        names.spend(reference.len())?;
                        renamed = renamed.saturating_add(1);
                    }
                    current = Some((board.components.len(), count));
                    count = count.saturating_add(1);
                    board.components.push(Placement {
                        designator: reference,
                        footprint: word(&w, 7)?.into(),
                        at: Point {
                            x: number(&w, 2)?,
                            y: number(&w, 3)?,
                        },
                        rotation_deg: (-number(&w, 4)? + 180.0).rem_euclid(360.0) - 180.0,
                        side,
                        models: Vec::new(),
                        models_hidden: false,
                        hidden_models: Vec::new(),
                        source_kind: String::new(),
                        comment: String::new(),
                        fitted: true,
                        height: None,
                        properties: Default::default(),
                    });
                }
                Some("PRP") if word(&w, 1)? == "Value" => {
                    let value = line
                        .strip_prefix("PRP Value ")
                        .and_then(|s| s.strip_prefix('\''))
                        .and_then(|s| s.strip_suffix('\''))
                        .ok_or_else(|| bad("invalid Value property"))?;
                    let c = current
                        .and_then(|(i, _)| board.components.get_mut(i))
                        .ok_or_else(|| bad("property without component"))?;
                    c.comment = value.into();
                }
                // Every other property is a data field of the part: `PRP name 'value'`, the value
                // from the first quote to the last.
                Some("PRP") => {
                    let name = word(&w, 1)?;
                    let value = line
                        .trim_start()
                        .strip_prefix("PRP")
                        .and_then(|rest| rest.trim_start().strip_prefix(name))
                        .and_then(|rest| rest.trim().strip_prefix('\''))
                        .and_then(|rest| rest.strip_suffix('\''));
                    let c = current
                        .and_then(|(i, _)| board.components.get_mut(i))
                        .ok_or_else(|| bad("property without component"))?;
                    match value {
                        Some(value) => field_tally.add(&mut c.properties, name, value),
                        None => dropped = dropped.saturating_add(1),
                    }
                }
                Some("TOP") => {
                    let (i, component) = current.ok_or_else(|| bad("pin without component"))?;
                    let pin = index(&w, 1)?;
                    let _ = (number(&w, 2)?, number(&w, 3)?, number(&w, 4)?);
                    if word(&w, 5)? != mirror {
                        return Err(bad("unsupported pin mirror"));
                    }
                    let _ = (index(&w, 6)?, index(&w, 7)?);
                    let number = pin_name(word(&w, 8)?);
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
                        .insert((code.to_string(), component, pin), Pin { part, number })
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
                        pins.get(&(word(&w, 2)?.into(), index(&w, 3)?, index(&w, 4)?))
                    } else {
                        None
                    };
                }
                Some("NET") => owner = None,
                Some("FID") if w.get(1) == Some(&"C") => {
                    let layer = layers
                        .get(index(&w, 2)?)
                        .ok_or_else(|| bad("unknown feature layer"))?;
                    // A position in the layer's features file, which may hold more records than
                    // LIMIT; it is only a key, and the count of keys is bounded below.
                    let feature = word(&w, 3)?.parse::<usize>().map_err(bad)?;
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
                        || matches!(s, "HDR" | "UNITS=MM" | "NET" | "FID") => {}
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
        for bytes in [
            vec![255],
            vec![b'x'; MAX_LINE_BYTES + 1],
            b"CMP 0 NaN 0 0 N R1 P".to_vec(),
            b"CMP 9999999999999999999999 0 0 0 N R1 P".to_vec(),
            b"TOP 0 0 0 0 N 0 0 1".to_vec(),
        ] {
            assert!(read(
                &job,
                &Files(bytes, Vec::new()),
                "pcb",
                &mut Board::default()
            )
            .is_err());
        }
        for bytes in [
            vec![255],
            vec![b'x'; MAX_LINE_BYTES + 1],
            b"LYR f.cu\nSNT TOP T 999999999999999999999 0".to_vec(),
            b"FID C 100000 0".to_vec(),
        ] {
            assert!(read(
                &job,
                &Files(good.clone(), bytes),
                "pcb",
                &mut Board::default()
            )
            .is_err());
        }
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
