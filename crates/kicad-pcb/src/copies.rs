//! Copies of names that many items share: a net's name on each piece of copper, a part's name on
//! each of its shapes, and the name KiCad shows for a layer on each text there. The file holds
//! the name once, so copying it for each item could take far more memory than the file has.

use std::cell::Cell;

use board_model::{ReadError, MAX_INPUT_BYTES};

/// What is left for the copies of one board. `None` when a copy did not fit.
pub(crate) struct Copies(Cell<Option<usize>>);

impl Default for Copies {
    fn default() -> Self {
        Copies::within(MAX_INPUT_BYTES)
    }
}

impl Copies {
    pub(crate) fn within(limit: usize) -> Self {
        Copies(Cell::new(Some(limit)))
    }

    /// A copy of `name`, or nothing when the copies would take too much; [`Copies::check`] then
    /// says so.
    pub(crate) fn of(&self, name: &str) -> String {
        let left = self.0.get().and_then(|left| left.checked_sub(name.len()));
        self.0.set(left);
        left.map(|_| name.to_string()).unwrap_or_default()
    }

    pub(crate) fn some<S: AsRef<str>>(&self, name: Option<S>) -> Option<String> {
        name.map(|name| self.of(name.as_ref()))
    }

    /// An error when a copy did not fit.
    pub(crate) fn check(&self) -> Result<(), ReadError> {
        self.0.get().map(|_| ()).ok_or_else(|| {
            ReadError::Invalid(format!(
                "the names that the board's items share take more than {MAX_INPUT_BYTES} bytes \
                 when each item has its own"
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_stop_at_the_limit() {
        let copies = Copies::within(6);
        assert_eq!(copies.of("GND"), "GND");
        assert_eq!(copies.some(Some("GND")), Some("GND".to_string()));
        assert_eq!(copies.some(None::<&str>), None);
        assert!(copies.check().is_ok());
        assert_eq!(copies.of("GND"), "");
        // Nothing fits after that, however short.
        assert_eq!(copies.of("A"), "");
        assert!(copies.check().is_err());
    }
}
