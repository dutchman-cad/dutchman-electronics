//! Board data: a file beside the design that says what its parts do, beyond their shape. This
//! version looks for LEDs, connectors, test points, buttons, and jumpers in every format whose
//! parts we read, for encoders, switches, relays, buzzers, displays, motors, and haptics in KiCad and Eagle boards, for
//! sockets and plugs when the user gives a module map, and for heat sink surfaces when the user
//! gives a heat sink map (`formats` says where). We describe the evidence in docs/board-data.md.
//! A fact without proof stays unknown.

mod build;
mod connectors;
mod detect;
mod evidence;
mod formats;
#[cfg(feature = "kicad")]
mod kicad;
mod lens;
mod model;
mod modules;
mod nets;
mod pads;
mod pins;

pub(crate) use build::{build, Built, Request};
#[cfg(feature = "tscircuit")]
pub(crate) mod carried;
pub use connectors::{Connector, ConnectorPin};
pub(crate) use formats::{finds_surfaces, looks_beyond_leds};
pub use model::*;
#[cfg(test)]
pub(crate) use modules::block_for_tests;
pub use modules::Modules;
