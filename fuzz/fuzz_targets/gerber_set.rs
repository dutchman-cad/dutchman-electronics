//! Small fab sets, including filename inference and explicit artwork and hole roles, and the read
//! that `convert` uses.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use board_model::LayerMap;
use gerber::SetFile;
use libfuzzer_sys::fuzz_target;

const NAMES: &[&str] = &[
    "x-F_Cu.gtl",
    "x-B_Mask.gbs",
    "x-Edge_Cuts.gm1",
    "x-PTH.drl",
    "x-NPTH.drl",
    "x.drl",
    "x_Legend_Top.gbr",
    "x.GP1",
    "x.gbrjob",
];
const ROLES: &[&str] = &[
    "plated-holes",
    "unplated-holes",
    "copper-top",
    "copper-bottom",
    "copper-2",
    "mask-top",
    "mask-bottom",
    "silkscreen-top",
    "silkscreen-bottom",
    "mechanical",
    "none",
];

fn byte(input: &mut &[u8]) -> u8 {
    match input.split_first() {
        Some((&value, rest)) => {
            *input = rest;
            value
        }
        None => 0,
    }
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> &'a [u8] {
    let (value, rest) = input.split_at(count.min(input.len()));
    *input = rest;
    value
}

fuzz_target!(|data: &[u8]| {
    // One count byte, then per file: name, role (zero leaves it unmapped), LE u16 size.
    // Name 9 adds a byte length and a lossy UTF-8 name. The last file takes all remaining
    // bytes, so a one-file seed preserves a complete fixture without a size limit.
    let mut input = data;
    let count = usize::from(byte(&mut input) % 6) + 1;
    let mut files = Vec::new();
    let mut mapping = LayerMap::default();
    for i in 0..count {
        let name_id = usize::from(byte(&mut input)) % (NAMES.len() + 1);
        let role_id = usize::from(byte(&mut input)) % (ROLES.len() + 1);
        let size = usize::from(u16::from_le_bytes([byte(&mut input), byte(&mut input)]));
        let name = match NAMES.get(name_id) {
            Some(name) => (*name).to_owned(),
            None => {
                let size = usize::from(byte(&mut input));
                String::from_utf8_lossy(take(&mut input, size)).into_owned()
            }
        };
        if let Some(role) = role_id.checked_sub(1).and_then(|id| ROLES.get(id)) {
            mapping.0.push((name.clone(), (*role).to_owned()));
        }
        let size = if i + 1 == count { input.len() } else { size };
        files.push(SetFile {
            name,
            bytes: take(&mut input, size).to_vec(),
        });
    }
    if let Some(entry) = files.first() {
        guard::run(|| {
            let _ = gerber::read_set(&entry.name, &files);
            let _ = gerber::read_set_for_design(&entry.name, &files);
            let _ = gerber::set_layers(&files);
            let _ = gerber::read_set_mapped(&entry.name, &files, &mapping);
            let _ = gerber::set_layers_mapped(&files, &mapping);
        });
    }
});
