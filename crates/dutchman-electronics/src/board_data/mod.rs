//! Board data: a file beside the design that says what its parts do, beyond their shape. This
//! version looks for LEDs and controls, in KiCad and Eagle boards. docs/board-data.md says what counts as
//! proof; a fact without proof stays unknown.

mod build;
mod detect;
#[cfg(feature = "kicad")]
mod kicad;
mod lens;
mod model;
mod nets;
mod pins;

pub(crate) use build::{build, Built, Request};
pub use model::*;
