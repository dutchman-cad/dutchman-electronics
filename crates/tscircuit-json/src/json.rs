//! The JSON tree of a file, in as little memory as its reader needs. A map of `serde_json` takes a
//! block of more than 600 bytes for each object, and a board file is mostly objects of two or
//! three numbers: the points of routes, outlines, and pours. Here an object is a list of its
//! fields in the order of their names, and a field's name is stored once for the whole file.
//!
//! `serde_json` still reads the text, one element of the file at a time.

use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::Number;

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(Number),
    String(Box<str>),
    Array(Box<[Value]>),
    Object(Fields),
}

/// The fields of an object, in the order of their names; each name is there once.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fields(Box<[(Rc<str>, Value)]>);

impl Fields {
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        let at = self.0.binary_search_by(|(own, _)| (**own).cmp(name)).ok()?;
        self.0.get(at).map(|(_, value)| value)
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(name, _)| &**name)
    }
}

impl Value {
    /// A field of an object; `None` for any other value.
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.as_object()?.get(name)
    }

    pub(crate) fn as_object(&self) -> Option<&Fields> {
        match self {
            Value::Object(fields) => Some(fields),
            _ => None,
        }
    }

    pub(crate) fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(list) => Some(list),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(is) => Some(*is),
            _ => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => n.as_f64(),
            _ => None,
        }
    }

    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Number(n) => n.as_u64(),
            _ => None,
        }
    }

    pub(crate) fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    pub(crate) fn is_boolean(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    pub(crate) fn is_string(&self) -> bool {
        matches!(self, Value::String(_))
    }

    /// This object with a field set to `value`; any other value stays as it is.
    pub(crate) fn with(&self, name: &str, value: Value) -> Value {
        let Value::Object(fields) = self else {
            return self.clone();
        };
        let others = fields.0.iter().filter(|(own, _)| **own != *name);
        let mut fields: Vec<(Rc<str>, Value)> = others.cloned().collect();
        fields.push((Rc::from(name), value));
        Value::Object(sorted(fields))
    }
}

fn sorted(mut fields: Vec<(Rc<str>, Value)>) -> Fields {
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    Fields(fields.into_boxed_slice())
}

/// Makes values, and keeps the names of fields so that each is stored once.
#[derive(Default)]
struct Maker {
    names: BTreeSet<Rc<str>>,
}

impl Maker {
    fn name(&mut self, name: &str) -> Rc<str> {
        if let Some(known) = self.names.get(name) {
            return known.clone();
        }
        let new: Rc<str> = Rc::from(name);
        self.names.insert(new.clone());
        new
    }

    /// The value in its small form. The caller has bounded the depth of the text.
    fn value(&mut self, value: serde_json::Value) -> Value {
        match value {
            serde_json::Value::Null => Value::Null,
            serde_json::Value::Bool(is) => Value::Bool(is),
            serde_json::Value::Number(n) => Value::Number(n),
            serde_json::Value::String(text) => Value::String(text.into_boxed_str()),
            serde_json::Value::Array(list) => {
                Value::Array(list.into_iter().map(|v| self.value(v)).collect())
            }
            serde_json::Value::Object(map) => {
                let mut fields = Vec::with_capacity(map.len());
                for (name, value) in map {
                    fields.push((self.name(&name), self.value(value)));
                }
                Value::Object(sorted(fields))
            }
        }
    }

    /// The elements of a text that is a list, each read on its own, so that only one of them at a
    /// time takes the memory of a `serde_json` tree. `None` when the text is anything else, or
    /// has a fault.
    fn one_by_one(&mut self, bytes: &[u8]) -> Option<Vec<Value>> {
        let mut rest = after_space(after_space(bytes).strip_prefix(b"[")?);
        let mut elements = Vec::new();
        if let Some(end) = rest.strip_prefix(b"]") {
            return after_space(end).is_empty().then_some(elements);
        }
        loop {
            let mut one =
                serde_json::Deserializer::from_slice(rest).into_iter::<serde_json::Value>();
            let value = one.next()?.ok()?;
            let end = one.byte_offset();
            elements.push(self.value(value));
            rest = after_space(rest.get(end..)?);
            if let Some(more) = rest.strip_prefix(b",") {
                rest = more;
                continue;
            }
            let end = rest.strip_prefix(b"]")?;
            elements.shrink_to_fit();
            return after_space(end).is_empty().then_some(elements);
        }
    }
}

fn after_space(bytes: &[u8]) -> &[u8] {
    let space = |b: &u8| matches!(b, b' ' | b'\n' | b'\r' | b'\t');
    let start = bytes.iter().position(|b| !space(b));
    start.and_then(|at| bytes.get(at..)).unwrap_or_default()
}

/// The elements of a file; `Ok(None)` when it is JSON, but not a list. The caller has bounded the
/// depth and the count of its values.
pub(crate) fn elements(bytes: &[u8]) -> Result<Option<Vec<Value>>, serde_json::Error> {
    if let Some(elements) = Maker::default().one_by_one(bytes) {
        return Ok(Some(elements));
    }
    // The text as a whole says what is wrong with it, and where.
    let whole: serde_json::Value = serde_json::from_slice(bytes)?;
    let serde_json::Value::Array(list) = whole else {
        return Ok(None);
    };
    let mut maker = Maker::default();
    Ok(Some(list.into_iter().map(|v| maker.value(v)).collect()))
}

#[cfg(test)]
impl From<serde_json::Value> for Value {
    fn from(value: serde_json::Value) -> Value {
        Maker::default().value(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value as `serde_json` has it, to compare the two.
    fn back(value: &Value) -> serde_json::Value {
        match value {
            Value::Null => serde_json::Value::Null,
            Value::Bool(is) => (*is).into(),
            Value::Number(n) => serde_json::Value::Number(n.clone()),
            Value::String(text) => (&**text).into(),
            Value::Array(list) => list.iter().map(back).collect(),
            Value::Object(fields) => fields
                .keys()
                .map(|name| (name.to_string(), back(fields.get(name).unwrap())))
                .collect(),
        }
    }

    fn same(text: &[u8]) {
        let whole: serde_json::Value = serde_json::from_slice(text).unwrap();
        let read = elements(text).unwrap().unwrap();
        let read: Vec<serde_json::Value> = read.iter().map(back).collect();
        assert_eq!(serde_json::Value::Array(read), whole);
    }

    #[test]
    fn the_tree_is_the_one_serde_json_makes() {
        for text in [
            "[]",
            " [ ] \n",
            r#"[{}, [], "a,]\"b", {"b":1,"a":[1.5,-2,18446744073709551615],"c":null}]"#,
            // The last of two fields of one name counts.
            r#"[{"x":1,"y":2,"x":3}]"#,
            // Bare values are read as part of the whole text.
            "[1, true ,null,2.5e3]",
            "[{\"\u{b5}\":\"\\u00b5\\n\"}\r\n\t]",
        ] {
            same(text.as_bytes());
        }
        let boards = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
        let mut compared = 0;
        for entry in std::fs::read_dir(boards).unwrap() {
            let path = entry.unwrap().path();
            // `hostile-depth.json` is nested too deep to compare.
            if path.to_string_lossy().ends_with(".circuit.json") {
                same(&std::fs::read(path).unwrap());
                compared += 1;
            }
        }
        assert!(compared > 0);
    }

    #[test]
    fn a_fault_is_told_as_for_the_whole_text() {
        for text in [
            "",
            "[",
            "[{}",
            "[{},]",
            "[{} {}]",
            "[{}]]",
            "[{\"a\":}]",
            "[{\"a\":1}\n,{\"a\"}]",
        ] {
            let whole = serde_json::from_slice::<serde_json::Value>(text.as_bytes());
            assert_eq!(
                elements(text.as_bytes()).unwrap_err().to_string(),
                whole.unwrap_err().to_string(),
                "{text}"
            );
        }
        assert!(elements(b"{\"type\":\"pcb_board\"}").unwrap().is_none());
    }

    #[test]
    fn a_value_is_small_and_a_name_is_stored_once() {
        assert!(std::mem::size_of::<Value>() <= 24);
        let read = elements(br#"[{"x":1,"y":2},{"y":3,"x":{"x":4}}]"#).unwrap();
        let read = read.unwrap();
        let name = |v: &Value| match v {
            Value::Object(fields) => fields.0[0].0.clone(),
            other => panic!("{other:?}"),
        };
        let inner = read[1].get("x").unwrap();
        assert!(Rc::ptr_eq(&name(&read[0]), &name(&read[1])));
        assert!(Rc::ptr_eq(&name(&read[0]), &name(inner)));
        assert_eq!(inner.get("x").and_then(Value::as_u64), Some(4));
    }

    #[test]
    fn a_field_is_set_or_added() {
        let e = Value::from(serde_json::json!({"a": 1, "c": 2}));
        for (name, expected) in [
            ("b", serde_json::json!({"a": 1, "b": true, "c": 2})),
            ("c", serde_json::json!({"a": 1, "c": true})),
        ] {
            assert_eq!(e.with(name, Value::Bool(true)), Value::from(expected));
        }
        assert_eq!(Value::Null.with("a", Value::Null), Value::Null);
    }
}
