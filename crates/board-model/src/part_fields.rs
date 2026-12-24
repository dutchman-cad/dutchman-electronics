//! A part's data fields ([`crate::Placement::properties`]), as every reader takes them: bounded,
//! and without losing a second value of one name.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

use crate::{Note, Severity};

/// The most data fields one part keeps.
pub const MAX_PART_FIELDS: usize = 256;
/// The longest name of a data field, in bytes.
pub const MAX_PART_FIELD_NAME_BYTES: usize = 256;
/// The longest value of a data field, in bytes.
pub const MAX_PART_FIELD_VALUE_BYTES: usize = 65_536;

/// What [`PartFields::add`] could not take as it is, counted for the reader's notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartFields {
    pub omitted: usize,
    pub numbered: usize,
}

impl PartFields {
    /// Adds one field to a part's. A name that comes again with another value takes a number
    /// (`MPN_2`), and the same field said twice is one. A field without a name, one past the
    /// limits, and one past the most a part keeps are counted as omitted.
    pub fn add(&mut self, fields: &mut BTreeMap<String, String>, name: &str, value: &str) {
        // The same field said twice says nothing new.
        if fields.get(name).is_some_and(|kept| kept == value) {
            return;
        }
        if name.is_empty()
            || name.len() > MAX_PART_FIELD_NAME_BYTES
            || value.len() > MAX_PART_FIELD_VALUE_BYTES
            || fields.len() >= MAX_PART_FIELDS
        {
            self.omitted = self.omitted.saturating_add(1);
            return;
        }
        if let Entry::Vacant(free) = fields.entry(name.to_string()) {
            free.insert(value.to_string());
            return;
        }
        // A part holds at most `MAX_PART_FIELDS` names, so one of these numbers is free.
        for number in 2..=MAX_PART_FIELDS.saturating_add(1) {
            if let Entry::Vacant(free) = fields.entry(format!("{name}_{number}")) {
                free.insert(value.to_string());
                self.numbered = self.numbered.saturating_add(1);
                return;
            }
        }
        self.omitted = self.omitted.saturating_add(1);
    }

    /// The notes for what was counted.
    pub fn notes(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        if self.omitted > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} part field(s) omitted: without a name, with a name over {MAX_PART_FIELD_NAME_BYTES} bytes or a value over {MAX_PART_FIELD_VALUE_BYTES}, or past the first {MAX_PART_FIELDS} of one part",
                    self.omitted
                ),
            });
        }
        if self.numbered > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} part field(s) numbered: their part has the name already, with another value",
                    self.numbered
                ),
            });
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_name_takes_a_number_and_a_repeated_field_is_one() {
        let (mut tally, mut fields) = (PartFields::default(), BTreeMap::new());
        for (name, value) in [("MPN", "a"), ("MPN_2", "b"), ("MPN", "c"), ("MPN", "a")] {
            tally.add(&mut fields, name, value);
        }
        let kept: Vec<(&str, &str)> = fields
            .iter()
            .map(|(n, v): (&String, &String)| (n.as_str(), v.as_str()))
            .collect();
        assert_eq!(kept, [("MPN", "a"), ("MPN_2", "b"), ("MPN_3", "c")]);
        assert_eq!((tally.numbered, tally.omitted), (1, 0));
    }

    #[test]
    fn fields_past_the_limits_are_counted() {
        let (mut tally, mut fields) = (PartFields::default(), BTreeMap::new());
        for i in 0..MAX_PART_FIELDS + 2 {
            tally.add(&mut fields, &format!("A{i}"), "v");
        }
        assert_eq!((fields.len(), tally.omitted), (MAX_PART_FIELDS, 2));
        fields.clear();
        tally.add(&mut fields, "", "v");
        tally.add(&mut fields, &"N".repeat(MAX_PART_FIELD_NAME_BYTES + 1), "v");
        tally.add(
            &mut fields,
            "long",
            &"v".repeat(MAX_PART_FIELD_VALUE_BYTES + 1),
        );
        assert!(fields.is_empty());
        assert_eq!(tally.omitted, 5);
    }
}
