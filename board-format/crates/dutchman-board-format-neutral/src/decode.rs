//! Bounded, strict decoding of a neutral document: size, depth, and count limits first, then a
//! parse that refuses duplicate keys, then closed typed fields.

use std::cell::{Cell, RefCell};
use std::fmt;

use dutchman_board_core::{Budget, Note, Refusal, RefusalKind};
use dutchman_board_model::{Document, FORMAT, FORMAT_VERSION};
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

/// A decoded document and the notes it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodeResult {
    pub document: Document,
    /// The notes stored in the document. Decoding a neutral file adds none of its own.
    pub notes: Vec<Note>,
}

struct State<'a> {
    budget: &'a Budget,
    values: Cell<u64>,
    refusal: RefCell<Option<Refusal>>,
}

impl State<'_> {
    fn fail<E: de::Error>(&self, refusal: Refusal) -> E {
        let message = refusal.to_string();
        self.refusal.borrow_mut().get_or_insert(refusal);
        E::custom(message)
    }

    fn count<E: de::Error>(&self) -> Result<(), E> {
        let n = self.values.get().saturating_add(1);
        self.values.set(n);
        if n > self.budget.max_values {
            return Err(self.fail(Refusal::new(
                RefusalKind::Budget,
                "budget.max_values",
                "the document has too many values",
            )));
        }
        Ok(())
    }

    fn text<E: de::Error>(&self, s: &str) -> Result<(), E> {
        if s.len() as u64 > self.budget.max_string_bytes {
            return Err(self.fail(Refusal::new(
                RefusalKind::Budget,
                "budget.max_string_bytes",
                "a string is longer than the limit",
            )));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Seed<'a, 'b>(&'a State<'b>);

impl<'de> DeserializeSeed<'de> for Seed<'_, '_> {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Seed<'_, '_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        self.0.count::<E>()?;
        Ok(Value::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        self.0.count::<E>()?;
        Ok(Value::Number(v.into()))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        self.0.count::<E>()?;
        Ok(Value::Number(v.into()))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        self.0.count::<E>()?;
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number is not finite"))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        self.0.count::<E>()?;
        self.0.text::<E>(v)?;
        Ok(Value::String(v.to_string()))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        self.0.count::<E>()?;
        Ok(Value::Null)
    }

    fn visit_none<E: de::Error>(self) -> Result<Value, E> {
        self.visit_unit()
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        self.0.count::<A::Error>()?;
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(self)? {
            if items.len() as u64 >= self.0.budget.max_collection_entries {
                return Err(self.0.fail(Refusal::new(
                    RefusalKind::Budget,
                    "budget.max_collection_entries",
                    "a collection has too many entries",
                )));
            }
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        self.0.count::<A::Error>()?;
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            self.0.text::<A::Error>(&key)?;
            if out.len() as u64 >= self.0.budget.max_collection_entries {
                return Err(self.0.fail(Refusal::new(
                    RefusalKind::Budget,
                    "budget.max_collection_entries",
                    "a collection has too many entries",
                )));
            }
            if out.contains_key(&key) {
                return Err(self.0.fail(Refusal::new(
                    RefusalKind::Invalid,
                    "decode.duplicate_key",
                    format!("duplicate key {key:?}"),
                )));
            }
            let value = map.next_value_seed(self)?;
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }
}

/// Deepest nesting of arrays and objects, found without recursion. Stops at `limit + 1`.
fn nesting_depth(bytes: &[u8], limit: u32) -> u32 {
    let (mut depth, mut max, mut in_string, mut escaped) = (0u32, 0u32, false, false);
    for &b in bytes {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                max = max.max(depth);
                if max > limit {
                    return max;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

/// Parses bytes into a duplicate-free JSON value tree within the budget.
pub fn parse_value(bytes: &[u8], budget: &Budget) -> Result<Value, Refusal> {
    if bytes.len() as u64 > budget.max_input_bytes {
        return Err(Refusal::new(
            RefusalKind::Budget,
            "budget.max_input_bytes",
            "the input is larger than the input limit",
        ));
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "decode.bom",
            "a byte order mark is not allowed",
        ));
    }
    if std::str::from_utf8(bytes).is_err() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "decode.utf8",
            "the input is not valid UTF-8",
        ));
    }
    if nesting_depth(bytes, budget.max_depth) > budget.max_depth {
        return Err(Refusal::new(
            RefusalKind::Budget,
            "budget.max_depth",
            "the input is nested too deeply",
        ));
    }
    let state = State {
        budget,
        values: Cell::new(0),
        refusal: RefCell::new(None),
    };
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let parsed = Seed(&state)
        .deserialize(&mut de)
        .and_then(|v| de.end().map(|()| v));
    match parsed {
        Ok(v) => Ok(v),
        Err(e) => Err(state.refusal.into_inner().unwrap_or_else(|| {
            Refusal::new(
                RefusalKind::Invalid,
                "decode.syntax",
                format!("not valid JSON: {e}"),
            )
        })),
    }
}

/// Decodes neutral JSON bytes. Decoding does not imply that semantic validation succeeds.
pub fn decode(bytes: &[u8], budget: &Budget) -> Result<DecodeResult, Refusal> {
    let value = parse_value(bytes, budget)?;
    let Value::Object(root) = &value else {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "decode.shape",
            "the document must be a JSON object",
        ));
    };
    match root.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        _ => {
            return Err(Refusal::new(
                RefusalKind::Unsupported,
                "decode.format",
                format!("the format must be {FORMAT}"),
            ))
        }
    }
    match root.get("format_version").and_then(Value::as_str) {
        Some(FORMAT_VERSION) => {}
        other => {
            return Err(Refusal::new(
                RefusalKind::Unsupported,
                "decode.version",
                format!(
                "format version {other:?} is not supported; this reader supports {FORMAT_VERSION}"
            ),
            ))
        }
    }
    let document: Document = serde_json::from_value(value)
        .map_err(|e| Refusal::new(RefusalKind::Invalid, "decode.shape", e.to_string()))?;
    let notes = document.notes.clone();
    Ok(DecodeResult { document, notes })
}
