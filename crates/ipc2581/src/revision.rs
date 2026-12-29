//! Revision differences measured in our CC0 export twins; see docs/ipc2581/format-notes.md.
use super::{bad, get, Attrs, ReadError};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Revision {
    B,
    C,
}

pub(super) fn root(a: &Attrs) -> Result<Revision, ReadError> {
    if get(a, "xmlns")? != "http://webstds.ipc.org/2581" {
        return Err(bad("unsupported IPC-2581 namespace"));
    }
    match get(a, "revision")? {
        "B" => Ok(Revision::B),
        "C" => Ok(Revision::C),
        rev => Err(ReadError::NotYet(format!("IPC-2581 revision {rev}"))),
    }
}

impl Revision {
    pub(super) fn board_step(self, a: &Attrs) -> Result<bool, ReadError> {
        // Our revision B exports omit the type; a stated type must still be BOARD.
        if self == Self::B && !a.contains_key("type") {
            return Ok(true);
        }
        Ok(get(a, "type")? == "BOARD")
    }
}

/// Our revision B slot exports omit Location. We leave them out rather than invent a place.
pub(super) const UNPLACED_SLOT: &str =
    "slot cavities that cannot be read because the file does not say where \
     they are (a slot is missing, which can open a net)";
