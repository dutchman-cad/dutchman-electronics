//! Board data: a file beside the design that says what its parts do, beyond their shape. This
//! version looks for LEDs in every format whose parts we read, and for connectors, test points,
//! buttons, jumpers, encoders, switches, relays, and buzzers in KiCad and Eagle boards, and for
//! sockets and plugs in them when the user gives a module map. We describe the evidence in docs/board-data.md. A fact without proof
//! stays unknown.

mod build;
mod connectors;
mod detect;
mod evidence;
#[cfg(feature = "kicad")]
mod kicad;
mod lens;
mod model;
mod modules;
mod nets;
mod pins;

pub(crate) use build::{build, looks_beyond_leds, Built, Request};
pub use connectors::{Connector, ConnectorPin};
pub use model::*;
#[cfg(test)]
pub(crate) use modules::block_for_tests;
pub use modules::Modules;
