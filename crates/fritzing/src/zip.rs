//! The files inside a `.fzz` sketch, which is a ZIP archive (docs/fritzing/plan.md, "The file").
//!
//! Written from PKWARE's public ZIP specification, APPNOTE.TXT (cited as "APPNOTE 4.3.12"); see
//! LEGAL.md for its terms. We read one archive on one disk, with entries that are stored or
//! deflated, as all the sketches we saw are. The sizes in the headers are never trusted for
//! memory: unpacking stops at a limit, and one budget holds for all the files of a sketch.

use std::collections::BTreeMap;

use board_model::{ReadError, MAX_INPUT_BYTES};
use miniz_oxide::inflate::{decompress_to_vec_with_limit, TINFLStatus};

use crate::invalid;

/// Signatures (APPNOTE 4.3.7, 4.3.12, and 4.3.16).
const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// Fixed sizes of the local header, the central directory header, and the end record.
const LOCAL_LEN: usize = 30;
const CENTRAL_LEN: usize = 46;
const END_LEN: usize = 22;
/// The end record's comment is at most this long (its length has 2 bytes).
const MAX_COMMENT: usize = 0xFFFF;
/// Encrypted, strongly encrypted, or with a masked header (APPNOTE 4.4.4).
const FLAGS_ENCRYPTED: u16 = 1 | (1 << 6) | (1 << 13);
/// Compression methods (APPNOTE 4.4.5).
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// A sketch with more files than this is refused.
const MAX_ENTRIES: usize = 10_000;

/// Whether the bytes start like a ZIP archive that holds files.
pub(crate) fn is_zip(head: &[u8]) -> bool {
    head.starts_with(&LOCAL.to_le_bytes())
}

/// The name of the first file, from the local header at the start of the archive.
pub(crate) fn first_name(head: &[u8]) -> Option<&str> {
    if !is_zip(head) {
        return None;
    }
    let end = LOCAL_LEN.checked_add(usize::from(u16_at(head, 26)?))?;
    std::str::from_utf8(head.get(LOCAL_LEN..end)?).ok()
}

struct Entry {
    method: u16,
    encrypted: bool,
    crc: u32,
    size: u32,
    data: std::ops::Range<usize>,
}

/// An opened archive, with what may still be unpacked from it.
pub(crate) struct Archive<'a> {
    bytes: &'a [u8],
    entries: BTreeMap<String, Entry>,
    left: usize,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([*s.first()?, *s.get(1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let low = u16_at(b, at)?;
    let high = u16_at(b, at.checked_add(2)?)?;
    Some(u32::from(low) | (u32::from(high) << 16))
}

/// The place of the end record (APPNOTE 4.3.16): the last one whose comment ends with the file.
fn find_end(bytes: &[u8]) -> Option<usize> {
    let last = bytes.len().checked_sub(END_LEN)?;
    let first = last.saturating_sub(MAX_COMMENT);
    (first..=last).rev().find(|&at| {
        u32_at(bytes, at) == Some(END)
            && u16_at(bytes, at.saturating_add(20))
                .and_then(|n| at.checked_add(END_LEN)?.checked_add(usize::from(n)))
                == Some(bytes.len())
    })
}

impl<'a> Archive<'a> {
    /// Reads the list of files and checks where the data of each lies.
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Self, ReadError> {
        let damaged = || invalid("the .fzz archive is damaged");
        let end = find_end(bytes).ok_or_else(damaged)?;
        let word = |at: usize| u16_at(bytes, end.saturating_add(at));
        let long = |at: usize| u32_at(bytes, end.saturating_add(at));
        let total = usize::from(word(10).ok_or_else(damaged)?);
        if word(4) != Some(0) || word(6) != Some(0) || word(8) != word(10) {
            return Err(invalid("the .fzz archive spans several disks"));
        }
        if total > MAX_ENTRIES {
            return Err(invalid(format!(
                "the .fzz archive holds more than {MAX_ENTRIES} files"
            )));
        }
        let size = usize::try_from(long(12).ok_or_else(damaged)?).map_err(|_| damaged())?;
        let start = usize::try_from(long(16).ok_or_else(damaged)?).map_err(|_| damaged())?;
        let stop = start
            .checked_add(size)
            .filter(|stop| *stop <= end)
            .ok_or_else(damaged)?;
        let mut entries = BTreeMap::new();
        let mut spans = Vec::new();
        let mut at = start;
        for _ in 0..total {
            let header = bytes
                .get(at..stop)
                .filter(|h| h.len() >= CENTRAL_LEN && u32_at(h, 0) == Some(CENTRAL))
                .ok_or_else(damaged)?;
            let word = |o: usize| u16_at(header, o).unwrap_or(0);
            let long = |o: usize| u32_at(header, o).unwrap_or(0);
            let name_end = CENTRAL_LEN.saturating_add(usize::from(word(28)));
            let name = header.get(CENTRAL_LEN..name_end).ok_or_else(damaged)?;
            let next = name_end
                .saturating_add(usize::from(word(30)))
                .saturating_add(usize::from(word(32)));
            at = at.saturating_add(next);
            if at > stop {
                return Err(damaged());
            }
            let packed = usize::try_from(long(20)).map_err(|_| damaged())?;
            let local = usize::try_from(long(42)).map_err(|_| damaged())?;
            let data = Self::data_of(bytes, local, packed, name)
                .filter(|data| data.end <= start)
                .ok_or_else(damaged)?;
            spans.push((local, data.end));
            let name = String::from_utf8_lossy(name).into_owned();
            let entry = Entry {
                method: word(10),
                encrypted: word(8) & FLAGS_ENCRYPTED != 0,
                crc: long(16),
                size: long(24),
                data,
            };
            if entries.insert(name, entry).is_some() {
                return Err(invalid("the .fzz archive holds a file twice"));
            }
        }
        // Files that share bytes are how a small archive is made to unpack to a huge one.
        spans.sort_unstable();
        let apart = spans.windows(2).all(|pair| match pair {
            [a, b] => a.1 <= b.0,
            _ => true,
        });
        if !apart {
            return Err(damaged());
        }
        Ok(Self {
            bytes,
            entries,
            left: MAX_INPUT_BYTES,
        })
    }

    /// Where the data of the file whose local header (APPNOTE 4.3.7) is at `local` lies.
    fn data_of(
        bytes: &[u8],
        local: usize,
        packed: usize,
        name: &[u8],
    ) -> Option<std::ops::Range<usize>> {
        if u32_at(bytes, local)? != LOCAL {
            return None;
        }
        let name_at = local.checked_add(LOCAL_LEN)?;
        let name_end = name_at.checked_add(usize::from(u16_at(bytes, local.checked_add(26)?)?))?;
        if bytes.get(name_at..name_end)? != name {
            return None;
        }
        let from = name_end.checked_add(usize::from(u16_at(bytes, local.checked_add(28)?)?))?;
        Some(from..from.checked_add(packed)?)
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Unpacks one file. All the files of a sketch together may take 256 MiB, counted on what
    /// comes out.
    pub(crate) fn read(&mut self, name: &str) -> Result<Vec<u8>, ReadError> {
        let damaged = || invalid("a file in the .fzz archive is damaged");
        let too_large = || invalid("the .fzz archive unpacks to more than 256 MiB");
        let entry = self.entries.get(name).ok_or_else(damaged)?;
        if entry.encrypted {
            return Err(ReadError::NotYet("an encrypted .fzz archive".into()));
        }
        let packed = self.bytes.get(entry.data.clone()).ok_or_else(damaged)?;
        let out = match entry.method {
            STORED if packed.len() > self.left => return Err(too_large()),
            STORED => packed.to_vec(),
            DEFLATED => match decompress_to_vec_with_limit(packed, self.left) {
                Ok(out) => out,
                Err(e) if e.status == TINFLStatus::HasMoreOutput => return Err(too_large()),
                Err(_) => return Err(damaged()),
            },
            method => {
                return Err(ReadError::NotYet(format!(
                    "a .fzz archive compressed with method {method}"
                )))
            }
        };
        self.left = self.left.saturating_sub(out.len());
        if u32::try_from(out.len()) != Ok(entry.size) || crc32(&out) != entry.crc {
            return Err(damaged());
        }
        Ok(out)
    }
}

/// The CRC-32 of APPNOTE 4.4.7: the polynomial 0xEDB88320, reflected, started and finished with
/// all ones.
fn crc32(data: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|i| {
        (0..8).fold(u32::try_from(i).unwrap_or(0), |c, _| {
            if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        })
    });
    let mut crc = u32::MAX;
    for byte in data {
        let low = crc.to_le_bytes().first().copied().unwrap_or(0);
        let index = usize::from(low ^ byte);
        crc = table.get(index).copied().unwrap_or(0) ^ (crc >> 8);
    }
    !crc
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    /// An archive (APPNOTE 4.3.6) of files with these names, each with the same deflated data.
    fn archive(names: &[&str], data: &[u8]) -> Vec<u8> {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let size = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for name in names {
            let at = out.len();
            let mut same = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
            same.extend(crc32(data).to_le_bytes());
            same.extend(size(packed.len()));
            same.extend(size(data.len()));
            same.extend(size(name.len()));
            out.extend(LOCAL.to_le_bytes());
            out.extend(&same);
            out.extend(name.as_bytes());
            out.extend(&packed);
            list.extend(CENTRAL.to_le_bytes());
            list.extend([20, 0]);
            list.extend(&same);
            list.extend([0; 10]);
            list.extend(size(at));
            list.extend(name.as_bytes());
        }
        let start = out.len();
        out.extend(&list);
        out.extend(END.to_le_bytes());
        let count = u8::try_from(names.len()).unwrap();
        out.extend([0, 0, 0, 0, count, 0, count, 0]);
        out.extend(size(list.len()));
        out.extend(size(start));
        out.extend([0, 0]);
        out
    }

    #[test]
    fn files_come_out_as_they_went_in() {
        let bytes = archive(&["a.fz", "part.b.fzp"], b"some text, some text");
        assert_eq!(first_name(&bytes), Some("a.fz"));
        let mut opened = Archive::open(&bytes).unwrap();
        assert_eq!(opened.names().collect::<Vec<_>>(), ["a.fz", "part.b.fzp"]);
        assert_eq!(opened.read("a.fz").unwrap(), b"some text, some text");
        assert!(opened.has("a.fz") && !opened.has("b.fz"));
        assert!(opened.read("b.fz").is_err());
    }

    #[test]
    fn all_files_share_one_limit_on_what_comes_out() {
        let bytes = archive(&["a", "b", "c"], &[b' '; 1000]);
        let mut opened = Archive::open(&bytes).unwrap();
        assert_eq!(opened.left, 256 << 20);
        opened.left = 2500;
        assert!(opened.read("a").is_ok() && opened.read("b").is_ok());
        let error = opened.read("c").unwrap_err().to_string();
        assert!(error.contains("more than 256 MiB"));
    }

    #[test]
    fn the_checksum_is_the_one_of_the_specification() {
        // The check value of CRC-32: the checksum of the digits 1 to 9.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
