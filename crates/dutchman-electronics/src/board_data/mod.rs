//! Board data: a file beside the design that says what its parts do, beyond their shape. This
//! version looks for LEDs in every format whose parts we read, and for connectors, test points,
//! buttons, and jumpers in KiCad and Eagle boards. We describe the evidence in
//! docs/board-data.md. A fact without proof stays unknown.

mod build;
mod connectors;
mod detect;
mod evidence;
#[cfg(feature = "kicad")]
mod kicad;
mod lens;
mod model;
mod nets;
mod pins;

pub(crate) use build::{build, Built, Request};
pub use connectors::{Connector, ConnectorPin};
pub use model::*;
