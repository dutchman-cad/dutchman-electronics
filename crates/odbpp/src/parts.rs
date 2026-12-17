//! Components and feature ownership measured in our CC0 exports.
use super::*;
use board_model::{Placement, Point};

const LIMIT: usize = 100_000;
pub(super) type Owners = BTreeMap<(String, usize), String>;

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
    let mut dropped = 0usize;
    // Component properties other than Value that carry text: name -> parts. The board model has
    // no place for them.
    let mut properties: BTreeMap<String, usize> = BTreeMap::new();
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
        let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
            dropped = dropped.saturating_add(1);
            continue;
        };
        let mut current = None;
        let mut count = 0usize;
        for line in text_lines(&bytes, MAX_FEATURE_BYTES, "components")? {
            let w: Vec<_> = line.split_whitespace().collect();
            match w.first().copied() {
                Some("UNITS=MM") => (),
                Some("CMP") => {
                    if count >= LIMIT || board.components.len() >= LIMIT {
                        return Err(bad("component count limit"));
                    }
                    let _package = index(&w, 1)?;
                    if word(&w, 5)? != mirror {
                        return Err(bad("unsupported component mirror"));
                    }
                    let reference = word(&w, 6)?.to_string();
                    if !references.insert(reference.clone()) {
                        return Err(bad("duplicate component reference"));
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
                        source_kind: String::new(),
                        comment: String::new(),
                        fitted: true,
                        height: None,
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
                Some("PRP") => {
                    let name = word(&w, 1)?;
                    let empty = line
                        .strip_prefix("PRP")
                        .map(str::trim_start)
                        .and_then(|rest| rest.strip_prefix(name))
                        .is_some_and(|rest| rest.trim() == "''");
                    if !empty {
                        if properties.len() < 64 || properties.contains_key(name) {
                            let n = properties.entry(name.to_string()).or_default();
                            *n = n.saturating_add(1);
                        } else {
                            dropped = dropped.saturating_add(1);
                        }
                    }
                }
                Some("TOP") => {
                    let (i, component) = current.ok_or_else(|| bad("pin without component"))?;
                    let pin = index(&w, 1)?;
                    let _ = (number(&w, 2)?, number(&w, 3)?, number(&w, 4)?);
                    if word(&w, 5)? != mirror {
                        return Err(bad("unsupported pin mirror"));
                    }
                    let _ = (index(&w, 6)?, index(&w, 7)?, word(&w, 8)?);
                    if pins.len() >= LIMIT {
                        return Err(bad("pin count limit"));
                    }
                    let reference = board
                        .components
                        .get(i)
                        .ok_or_else(|| bad("missing component"))?
                        .designator
                        .clone();
                    if pins
                        .insert((code.to_string(), component, pin), reference)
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
                            .cloned()
                    } else {
                        None
                    };
                }
                Some("NET") => owner = None,
                Some("FID") if w.get(1) == Some(&"C") => {
                    let layer = layers
                        .get(index(&w, 2)?)
                        .ok_or_else(|| bad("unknown feature layer"))?;
                    let feature = index(&w, 3)?;
                    if let Some(reference) = &owner {
                        if owners.len() >= LIMIT {
                            return Err(bad("ownership count limit"));
                        }
                        if owners
                            .insert((layer.clone(), feature), reference.clone())
                            .is_some()
                        {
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
    let mut notes = Vec::new();
    if !properties.is_empty() {
        let list: Vec<String> = properties
            .iter()
            .map(|(name, n)| format!("{name} ({n})"))
            .collect();
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "ODB++: component properties with text are not kept in the board model: {}",
                list.join(", ")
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
                message: format!("ODB++: {n} {what} are not read"),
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
    fn properties_with_text_are_counted_by_name() {
        let job = read_job(
            include_bytes!("../tests/boards/k10-one-resistor/misc/info"),
            include_bytes!("../tests/boards/k10-one-resistor/matrix/matrix"),
        )
        .unwrap();
        let good = String::from_utf8(
            include_bytes!(
                "../tests/boards/k10-one-resistor/steps/pcb/layers/comp_+_top/components"
            )
            .to_vec(),
        )
        .unwrap();
        // The export's empty Datasheet and Description are not counted; a property with text is.
        let edited = good.replace(
            "PRP Value '10k'\n",
            "PRP Value '10k'\nPRP MPN 'RC0603-10K'\nPRP Manufacturer 'Maker'\n",
        );
        assert_ne!(edited, good);
        let mut board = Board::default();
        let (_, notes) = read(
            &job,
            &Files(edited.into_bytes(), Vec::new()),
            "pcb",
            &mut board,
        )
        .unwrap();
        assert_eq!(board.components[0].comment, "10k");
        let note = notes
            .iter()
            .find(|n| n.message.contains("properties with text"))
            .map(|n| n.message.as_str())
            .unwrap_or_default();
        assert!(
            note.ends_with("MPN (1), Manufacturer (1)")
                || note.ends_with("Manufacturer (1), MPN (1)"),
            "{note}"
        );
        assert!(!note.contains("Datasheet"), "{note}");
        let (_, notes) = read(
            &job,
            &Files(good.into_bytes(), Vec::new()),
            "pcb",
            &mut Board::default(),
        )
        .unwrap();
        assert!(!notes
            .iter()
            .any(|n| n.message.contains("properties with text")));
    }
}
