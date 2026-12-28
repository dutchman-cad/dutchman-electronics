//! A whole Gerber set in a ZIP, a tar, or a gzip-compressed tar through `read_design`, which is
//! what `convert` calls. A file of any other format that is known by its first bytes goes to the
//! design read of its reader. ODB++ archives have their own target, `odbpp`.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use std::path::PathBuf;

use dutchman_electronics::package::{read_design, Input};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    guard::run(|| {
        // The folder does not exist, so nothing is read from the disk.
        let input = Input {
            circuit_json_source: None,
            path: PathBuf::from("/nonexistent-fuzz-folder/board"),
            bytes: data.to_vec(),
            parameters: Vec::new(),
            variants: Vec::new(),
            notes: Vec::new(),
        };
        let _ = read_design(&input, None, None);
    });
});
