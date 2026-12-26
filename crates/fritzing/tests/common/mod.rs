//! Packs files into a ZIP archive, so that the test sketches stay readable in the repository.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{InputFormat, ReadOutcome};
use fritzing::Fritzing;

pub const SKETCH: &str = include_str!("../boards/two-parts/sketch.fz");
pub const PART: &str = include_str!("../boards/two-parts/part.demo.fzp");
pub const DRAWING: &str = include_str!("../boards/two-parts/svg.pcb.demo.svg");
pub const SHAPED: &str = include_str!("../boards/shaped-board/sketch.fz");

/// A file of an archive, with what its headers say about it.
pub struct File {
    pub name: String,
    pub method: u16,
    pub flags: u16,
    pub crc: u32,
    pub size: u32,
    pub packed: Vec<u8>,
}

pub fn stored(name: &str, data: &[u8]) -> File {
    File {
        name: name.to_owned(),
        method: 0,
        flags: 0,
        crc: crc32(data),
        size: u32::try_from(data.len()).unwrap(),
        packed: data.to_vec(),
    }
}

pub fn deflated(name: &str, data: &[u8]) -> File {
    File {
        method: 8,
        packed: miniz_oxide::deflate::compress_to_vec(data, 6),
        ..stored(name, data)
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let low = crc & 1;
            crc >>= 1;
            if low == 1 {
                crc ^= 0xEDB8_8320;
            }
        }
    }
    !crc
}

/// The archive (APPNOTE 4.3.6).
pub fn zip(files: &[File]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut list = Vec::new();
    for f in files {
        let at = u32::try_from(out.len()).unwrap();
        let packed = u32::try_from(f.packed.len()).unwrap();
        let name = u16::try_from(f.name.len()).unwrap();
        // The fields that both headers have, from the version needed to the length of the extra
        // field.
        let mut same = Vec::new();
        for v in [20, f.flags, f.method, 0, 0] {
            same.extend(v.to_le_bytes());
        }
        for v in [f.crc, packed, f.size] {
            same.extend(v.to_le_bytes());
        }
        for v in [name, 0] {
            same.extend(v.to_le_bytes());
        }
        out.extend(b"PK\x03\x04");
        out.extend(&same);
        out.extend(f.name.as_bytes());
        out.extend(&f.packed);

        list.extend(b"PK\x01\x02");
        list.extend(20_u16.to_le_bytes());
        list.extend(&same);
        list.extend([0_u8; 10]);
        list.extend(at.to_le_bytes());
        list.extend(f.name.as_bytes());
    }
    let count = u16::try_from(files.len()).unwrap();
    let start = u32::try_from(out.len()).unwrap();
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(u32::try_from(list.len()).unwrap().to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// The sketch with the part and its drawing, as a `.fzz` file.
pub fn packed(sketch: &str, part: &str, drawing: &str) -> Vec<u8> {
    zip(&[
        deflated("Demo.fz", sketch.as_bytes()),
        deflated("part.demo.fzp", part.as_bytes()),
        stored("svg.pcb.demo.svg", drawing.as_bytes()),
    ])
}

pub fn read(bytes: &[u8]) -> ReadOutcome {
    Fritzing.read(bytes).unwrap()
}

/// The one note with these words.
pub fn note(out: &ReadOutcome, words: &str) -> board_model::Note {
    let found: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains(words))
        .collect();
    assert_eq!(found.len(), 1, "{words:?} in {:#?}", out.notes);
    found[0].clone()
}
