//! The objects that one note counts, by their paths.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use crate::note::Note;

/// The most objects that a counted note lists. A note counts all of them, and says that its list
/// stops here when there are more.
pub const MAX_LISTED: usize = 10_000;

/// Different objects of one kind, for one note: their exact number, and the paths of the first
/// [`MAX_LISTED`]. An object that is added again, such as a pad of a footprint that two parts use,
/// counts once.
#[derive(Debug, Clone, Default)]
pub struct Listed {
    paths: Vec<String>,
    /// The hash of each path, so that a long list does not hold every path twice.
    known: HashSet<u64>,
}

impl Listed {
    pub fn add(&mut self, path: impl Into<String>) {
        let path = path.into();
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        if self.known.insert(hasher.finish()) && self.paths.len() < MAX_LISTED {
            self.paths.push(path);
        }
    }

    /// How many different objects there are.
    pub fn count(&self) -> u64 {
        self.known.len() as u64
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// The note with the number of these objects and their paths.
    pub fn note(self, mut note: Note) -> Note {
        note.count = self.count();
        note.omitted_examples = note.count.saturating_sub(self.paths.len() as u64);
        if note.omitted_examples > 0 {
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
