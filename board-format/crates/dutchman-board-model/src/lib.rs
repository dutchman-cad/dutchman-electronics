//! The neutral PCB design document: typed objects, exact curves, units, and the validator.
//!
//! Units are millimeters and degrees, Y up, counterclockwise. The model knows no source
//! format and no CAD application.

mod annotations;
mod common;
mod compare;
mod design;
mod document;
mod geometry;
mod layers;
mod merge;
mod model_files;
mod nearby;
mod net_names;
mod outside_stack;
mod pads;
mod paths;
mod routing;
mod validate;

pub use annotations::*;
pub use common::*;
pub use compare::{compare, CompareOptions, Comparison, Difference, DifferenceKind};
pub use design::*;
pub use document::*;
pub use geometry::*;
pub use layers::*;
pub use merge::{merge_contours, MergedPiece, MergedRing};
pub use model_files::{ModelFile, ModelFiles, NoModelFile, MODEL_FOLDER};
pub use nearby::{contours_meet, holes_leave_outline, Bounds, BoxIndex};
pub use net_names::{name_net_classes, name_nets, used_nets};
pub use outside_stack::{copper_outside_stack, layers_outside_stack};
pub use pads::*;
pub use paths::{board_path, check_paths, object_path, pad_net_path, pad_path, path_step};
pub use routing::*;
pub use validate::{check, validate, CheckReport};
