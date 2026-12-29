//! The objects that one note counts, by their paths.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use crate::note::Note;

/// The most objects that a counted note lists. A note counts all of them, and says that its list
/// stops here when there are more.
pub const MAX_LISTED: usize = 10_000;

/// Different objects of one kind, for one note: their exact number, and the paths of the first
/// [`MAX_LISTED`]. [`Listed::add`] counts an object once. [`Listed::add_times`] counts it each
/// time, as for a pad of a footprint that two parts use, and still lists its path once.
#[derive(Debug, Clone, Default)]
pub struct Listed {
    paths: Vec<String>,
    /// The hash of each path, so that a long list does not hold every path twice.
    known: HashSet<u64>,
    /// How often an object was counted beyond its first time.
    again: u64,
}

impl Listed {
    pub fn add(&mut self, path: impl Into<String>) {
        self.insert(path.into());
    }

    /// Counts the object `times` more, and lists its path once.
    pub fn add_times(&mut self, path: impl Into<String>, times: u64) {
        if times > 0 {
            let first = u64::from(self.insert(path.into()));
            self.again = self.again.saturating_add(times.saturating_sub(first));
        }
    }

    /// Whether the object is new.
    fn insert(&mut self, path: String) -> bool {
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        let new = self.known.insert(hasher.finish());
        if new && self.paths.len() < MAX_LISTED {
            self.paths.push(path);
        }
        new
    }

    /// How many there are: each object once, and each further time of [`Listed::add_times`].
    pub fn count(&self) -> u64 {
        (self.known.len() as u64).saturating_add(self.again)
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// The note with the number of these objects and their paths.
    pub fn note(self, mut note: Note) -> Note {
        note.count = self.count();
        note.omitted_examples = note.count.saturating_sub(self.paths.len() as u64);
        if self.known.len() > self.paths.len() {
            let said = note.message.trim_end_matches('.');
            note.message = format!("{said}. This note lists only the first {MAX_LISTED} of them");
        }
        note.field_paths = self.paths;
        note
    }
}

impl<P: Into<String>> Extend<P> for Listed {
    fn extend<T: IntoIterator<Item = P>>(&mut self, paths: T) {
        for path in paths {
            self.add(path);
        }
    }
}

impl<P: Into<String>> FromIterator<P> for Listed {
    fn from_iter<T: IntoIterator<Item = P>>(paths: T) -> Listed {
        let mut listed = Listed::default();
        listed.extend(paths);
        listed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::Stage;

    fn lost() -> Note {
        Note::new("target.feature_dropped", Stage::Encode, "Tracks are lost.")
    }

    #[test]
    fn a_note_lists_each_object_that_it_counts() {
        let note = ["/a", "/b", "/a"]
            .into_iter()
            .collect::<Listed>()
            .note(lost());
        assert_eq!((note.count, note.omitted_examples), (2, 0));
        assert_eq!(note.field_paths, ["/a", "/b"]);
        assert_eq!(note.message, "Tracks are lost.");
    }

    #[test]
    fn an_object_counted_each_time_is_listed_once() {
        let mut listed = Listed::default();
        listed.add_times("/a", 2);
        listed.add_times("/b", 1);
        listed.add_times("/a", 1);
        listed.add_times("/c", 0);
        let note = listed.note(lost());
        assert_eq!((note.count, note.omitted_examples), (4, 2));
        assert_eq!(note.field_paths, ["/a", "/b"]);
        assert_eq!(note.message, "Tracks are lost.");
    }

    #[test]
    fn a_note_says_when_its_list_is_cut() {
        let paths = (0..MAX_LISTED + 3).map(|i| format!("/{i}"));
        let note = paths.collect::<Listed>().note(lost());
        assert_eq!(note.count, MAX_LISTED as u64 + 3);
        assert_eq!(note.omitted_examples, 3);
        assert_eq!(note.field_paths.len(), MAX_LISTED);
        assert_eq!(
            note.message,
            "Tracks are lost. This note lists only the first 10000 of them"
        );
    }
}
