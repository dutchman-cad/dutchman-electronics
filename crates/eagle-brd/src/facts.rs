//! The library name of each part, for [`crate::circuit_facts`]: a board's `element` names its
//! `library` (our Fusion boards in `tests/boards/fusion`).

use std::collections::BTreeMap;

use board_model::circuit::{CircuitFacts, PartFacts, MAX_FACT_BYTES, MAX_FACT_PARTS};
use board_model::{ReadError, MAX_INPUT_BYTES};
use quick_xml::{events::Event, Reader};

use crate::invalid;

/// The most elements of an XML file, and how deep they may lie.
const MAX_XML_ELEMENTS: usize = 2_000_000;
const MAX_XML_DEPTH: usize = 64;

/// Told of each element: the names of the elements around it, its name, and its attributes.
pub(crate) type Visit<'a> = dyn FnMut(&[String], &str, &BTreeMap<String, String>) + 'a;

/// Calls `visit` for every element with the names of the elements around it and its
/// attributes (those we could read and that are not too long).
pub(crate) fn walk(bytes: &[u8], visit: &mut Visit<'_>) -> Result<(), ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("only XML files are read"))?;
    if text.contains("<!ENTITY") {
        return Err(invalid("entity declarations are forbidden"));
    }
    let mut reader = Reader::from_reader(bytes);
    let mut path: Vec<String> = Vec::new();
    let mut count = 0usize;
    loop {
        match reader.read_event().map_err(invalid)? {
            Event::Start(e) | Event::Empty(e) => {
                let end = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX);
                let empty = bytes.get(..end).is_some_and(|b| b.ends_with(b"/>"));
                count = count.saturating_add(1);
                if count > MAX_XML_ELEMENTS || path.len() >= MAX_XML_DEPTH {
                    return Err(invalid("XML element/depth limit exceeded"));
                }
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(invalid)?
                    .to_string();
                let mut attributes = BTreeMap::new();
                for attribute in e.attributes().take(128) {
                    let attribute = attribute.map_err(invalid)?;
                    if attribute.value.len() > MAX_FACT_BYTES {
                        continue;
                    }
                    let key = std::str::from_utf8(attribute.key.as_ref()).map_err(invalid)?;
                    let value = attribute
                        .decoded_and_normalized_value(
                            quick_xml::XmlVersion::Implicit1_0,
                            reader.decoder(),
                        )
                        .map_err(invalid)?;
                    attributes.insert(key.to_string(), value.into_owned());
                }
                visit(&path, &name, &attributes);
                if !empty {
                    path.push(name);
                }
            }
            Event::End(_) => {
                path.pop();
            }
            Event::DocType(e) if e.as_ref().contains(&b'[') => {
                return Err(invalid("DTD subsets forbidden"));
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

pub(crate) fn board(bytes: &[u8]) -> Result<CircuitFacts, ReadError> {
    let mut facts = CircuitFacts::default();
    // The design rules that the reader adds up to the board's thickness.
    let (mut copper, mut isolate) = (false, false);
    walk(bytes, &mut |path, tag, a| {
        if tag == "param" && path == ["eagle", "drawing", "board", "designrules"] {
            let name = a.get("name").map(String::as_str);
            copper |= name == Some("mtCopper");
            isolate |= name == Some("mtIsolate");
        }
        if tag != "element" || path != ["eagle", "drawing", "board", "elements"] {
            return;
        }
        let (Some(name), Some(library)) = (a.get("name"), a.get("library")) else {
            return;
        };
        if facts.parts.len() < MAX_FACT_PARTS {
            facts.parts.entry(name.clone()).or_insert(PartFacts {
                names: vec![library.clone()],
                ..PartFacts::default()
            });
        }
    })?;
    facts.thickness_stated = copper && isolate;
    Ok(facts)
}
