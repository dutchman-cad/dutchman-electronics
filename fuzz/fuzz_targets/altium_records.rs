//! The records of an Altium `.PcbDoc` into the read that `convert` uses. The fuzzer gives the
//! streams and this target builds the OLE container around them, so a change reaches a record
//! instead of breaking the container.
//!
//! The input is a list of streams: one byte that picks the path in `STREAMS`, the length as a
//! little-endian u32, and the bytes. The last stream takes what is left when its length says more.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use altium_pcbdoc::{special_strings, Altium};
use libfuzzer_sys::fuzz_target;
use std::io::{Cursor, Write};

/// The streams the reader opens. `fuzz/seed_readers.py` holds the same list in the same order.
const STREAMS: &[&str] = &[
    "/FileHeader",
    "/Board6/Data",
    "/BoardRegions/Data",
    "/Nets6/Data",
    "/Classes6/Data",
    "/Rules6/Data",
    "/DifferentialPairs6/Header",
    "/DifferentialPairs6/Data",
    "/Dimensions6/Data",
    "/Components6/Data",
    "/ComponentBodies6/Data",
    "/ShapeBasedComponentBodies6/Data",
    "/Models/Data",
    "/Models/0",
    "/Models/1",
    "/ModelsNoEmbed/Data",
    "/EmbeddedFonts6/Header",
    "/EmbeddedFonts6/Data",
    "/Texts6/Data",
    "/WideStrings6/Data",
    "/Pads6/Data",
    "/Vias6/Data",
    "/Tracks6/Data",
    "/Arcs6/Data",
    "/Fills6/Data",
    "/Polygons6/Data",
    "/Regions6/Data",
    "/ShapeBasedRegions6/Data",
];
/// The most streams of one input: twice as many as there are paths, so that one can repeat.
const MOST: usize = 2 * STREAMS.len();

fn container(mut input: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
    for _ in 0..MOST {
        let Some((head, rest)) = input.split_first_chunk::<5>() else {
            break;
        };
        let [id, size @ ..] = *head;
        let size = usize::try_from(u32::from_le_bytes(size)).unwrap_or(usize::MAX);
        let (bytes, rest) = rest.split_at(size.min(rest.len()));
        input = rest;
        let path = STREAMS[usize::from(id) % STREAMS.len()];
        if let Some((folder, _)) = path.rsplit_once('/') {
            if !folder.is_empty() && !file.exists(folder) {
                file.create_storage(folder)?;
            }
        }
        file.create_stream(path)?.write_all(bytes)?;
    }
    file.flush()?;
    Ok(file.into_inner().into_inner())
}

fuzz_target!(|data: &[u8]| {
    let Ok(bytes) = container(data) else {
        return;
    };
    guard::run(|| {
        if let Ok(mut out) = Altium.read_with_mechanical(&bytes) {
            let parameters = [("PCBNumber", "DN-0001"), ("BoardRevision", "A")]
                .map(|(n, v)| (n.to_string(), v.to_string()));
            let _ = special_strings::resolve_texts(&mut out.board, &parameters);
        }
    });
});
