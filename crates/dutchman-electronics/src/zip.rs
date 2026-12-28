//! Reads the files of a ZIP archive held in memory, for a Gerber set passed as one ZIP of fab
//! outputs. Written from PKWARE's public ZIP specification, APPNOTE.TXT (cited as "APPNOTE
//! 4.3.12"); docs/gerber-sources.md says what we took from it. Deflate data is inflated with
//! `miniz_oxide`. Nothing is written to disk.
//!
//! Only what a fab ZIP needs is read: one archive on one disk, entries stored (method 0) or
//! deflated (method 8). The central directory is the list of entries; every entry's local header
//! is checked against it, and the entries' data must lie apart, before the central directory.
//! Anything else is not a well-formed archive and the whole ZIP is refused. An entry that is
//! encrypted, compressed another way, larger than the limits, or whose name would leave the
//! archive (`..`, an absolute path, a drive letter, a backslash) is kept in the list with the
//! reason it is not read. Sizes in the headers are never trusted for memory: inflating stops at
//! the limit the caller gives.

use miniz_oxide::inflate::TINFLStatus;

/// Signatures (APPNOTE 4.3.7, 4.3.12, 4.3.16).
const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// Fixed sizes of the local header, central directory header and end record.
const LOCAL_LEN: usize = 30;
const CENTRAL_LEN: usize = 46;
const END_LEN: usize = 22;
/// The end record's comment is at most this long (its length is 2 bytes).
const MAX_COMMENT: usize = 0xFFFF;
/// The ZIP64 extended information extra field (APPNOTE 4.5.3).
const ZIP64_EXTRA: u16 = 0x0001;

/// General purpose bit flags (APPNOTE 4.4.4).
const FLAG_ENCRYPTED: u16 = 1;
const FLAG_DATA_DESCRIPTOR: u16 = 1 << 3;
const FLAG_STRONG_ENCRYPTION: u16 = 1 << 6;
const FLAG_UTF8: u16 = 1 << 11;
const FLAG_MASKED_HEADER: u16 = 1 << 13;

/// Compression methods (APPNOTE 4.4.5).
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const AE_X: u16 = 99;

/// True when `head` starts like a ZIP archive: a local header, or the end record of an empty one.
pub fn is_zip(head: &[u8]) -> bool {
    head.starts_with(&LOCAL.to_le_bytes()) || head.starts_with(&END.to_le_bytes())
}

/// One entry of the central directory.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    /// The name as stored, folders separated by `/`.
    pub name: String,
    /// A folder entry (its name ends in `/`); it holds no data.
    pub folder: bool,
    /// Why the entry is not read, when it is not.
    pub refused: Option<String>,
    pub(crate) method: u16,
    pub(crate) crc: u32,
    /// The uncompressed size the central directory states.
    pub(crate) size: u64,
    /// Where the entry's data lies in the archive.
    pub(crate) data: std::ops::Range<usize>,
}

/// A ZIP archive's entries, checked.
pub(crate) struct Archive<'a> {
    pub(crate) bytes: std::borrow::Cow<'a, [u8]>,
    pub entries: Vec<Entry>,
    /// How many entries the archive says it holds; more than `entries` when it holds more than
    /// were looked at.
    pub total: usize,
}

/// Why an entry's data could not be had.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fail {
    /// It inflates to more than the limit given.
    TooLarge,
    /// Its data is damaged: it does not inflate, or its size or CRC-32 differ from the directory.
    Damaged(String),
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([*s.first()?, *s.get(1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([
        *s.first()?,
        *s.get(1)?,
        *s.get(2)?,
        *s.get(3)?,
    ]))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    let lo = u64::from(u32_at(b, at)?);
    let hi = u64::from(u32_at(b, at.checked_add(4)?)?);
    Some(lo | (hi << 32))
}

/// Finds the end of central directory record (APPNOTE 4.3.16): the last one whose comment ends
/// exactly at the end of the file, else the last one whose comment fits before it.
fn find_end(bytes: &[u8]) -> Result<usize, String> {
    let last = bytes
        .len()
        .checked_sub(END_LEN)
        .ok_or("too short to be a ZIP")?;
    let first = last.saturating_sub(MAX_COMMENT);
    let mut fitting = None;
    let mut past_end = false;
    for at in (first..=last).rev() {
        if u32_at(bytes, at) != Some(END) {
            continue;
        }
        let comment = usize::from(u16_at(bytes, at + 20).unwrap_or(u16::MAX));
        let end = at + END_LEN + comment;
        if end == bytes.len() {
            return Ok(at);
        }
        if end < bytes.len() {
            fitting = fitting.or(Some(at));
        } else {
            past_end = true;
        }
    }
    match (fitting, past_end) {
        (Some(at), _) => Ok(at),
        (None, true) => Err("the end record's comment runs past the end of the file".into()),
        (None, false) => Err("it has no end of central directory record".into()),
    }
}

/// Why a stored name would not stay inside the archive, if it would not.
fn unsafe_name(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("it has no name");
    }
    if name.contains('\\') {
        return Some("its name holds a backslash");
    }
    if name.starts_with('/') {
        return Some("its name is an absolute path");
    }
    if name.contains(':') {
        return Some("its name holds a drive letter or a colon");
    }
    if name.chars().any(char::is_control) {
        return Some("its name holds a control character");
    }
    let body = name.strip_suffix('/').unwrap_or(name);
    for part in body.split('/') {
        match part {
            ".." => return Some("its name leaves the archive (..)"),
            "" | "." => return Some("its name is not a plain path"),
            _ => {}
        }
    }
    None
}

/// The values a ZIP64 extended information extra field replaces (APPNOTE 4.5.3): each of
/// `size`, `compressed` and `offset` that is all ones in the header, in that order.
fn zip64(
    extra: &[u8],
    size: &mut u64,
    compressed: &mut u64,
    offset: &mut u64,
) -> Result<(), &'static str> {
    let mut at = 0usize;
    while let (Some(id), Some(len)) = (u16_at(extra, at), u16_at(extra, at + 2)) {
        let body = at + 4;
        let next = body + usize::from(len);
        if next > extra.len() {
            return Err("its extra field runs past its end");
        }
        if id == ZIP64_EXTRA {
            let mut field = body;
            for value in [size, compressed, offset] {
                if *value == u64::from(u32::MAX) {
                    if field + 8 > next {
                        return Err("its ZIP64 field is too short");
                    }
                    *value = u64_at(extra, field).ok_or("its ZIP64 field is too short")?;
                    field += 8;
                }
            }
            return Ok(());
        }
        at = next;
    }
    Ok(())
}

/// Reads the central directory of `bytes`, at most `most` entries of it, and checks each
/// entry's local header and where its data lies. `limit` is the most bytes an entry may inflate
/// to; a larger one is refused.
pub(crate) fn open(bytes: &[u8], most: usize, limit: u64) -> Result<Archive<'_>, String> {
    let end = find_end(bytes)?;
    let field = |at: usize| u16_at(bytes, end + at).unwrap_or(0);
    let (disk, cd_disk, on_disk, total) = (field(4), field(6), field(8), field(10));
    let cd_size = u32_at(bytes, end + 12).unwrap_or(0);
    let cd_offset = u32_at(bytes, end + 16).unwrap_or(0);
    if total == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
        return Err(
            "it is a ZIP64 archive whose directory lies beyond the limits read here".into(),
        );
    }
    if disk != 0 || cd_disk != 0 || on_disk != total {
        return Err("it spans several disks".into());
    }
    let cd_start = usize::try_from(cd_offset).unwrap_or(usize::MAX);
    let cd_end = cd_start
        .checked_add(usize::try_from(cd_size).unwrap_or(usize::MAX))
        .filter(|e| *e <= end)
        .ok_or("the central directory runs into its end record")?;
    let total = usize::from(total);
    let mut entries = Vec::new();
    let mut spans: Vec<(usize, usize, usize)> = Vec::new();
    let mut at = cd_start;
    for number in 1..=total.min(most) {
        let cut = || format!("the central directory is cut short at entry {number} of {total}");
        if at + CENTRAL_LEN > cd_end || u32_at(bytes, at) != Some(CENTRAL) {
            return Err(cut());
        }
        let h = |o: usize| u16_at(bytes, at + o).unwrap_or(0);
        let w = |o: usize| u32_at(bytes, at + o).unwrap_or(0);
        let (flags, method, crc) = (h(8), h(10), w(16));
        let (name_len, extra_len, comment_len) =
            (usize::from(h(28)), usize::from(h(30)), usize::from(h(32)));
        let name_at = at + CENTRAL_LEN;
        let extra_at = name_at + name_len;
        let next = extra_at + extra_len + comment_len;
        if next > cd_end {
            return Err(cut());
        }
        let raw_name = bytes.get(name_at..extra_at).ok_or_else(cut)?;
        let extra = bytes.get(extra_at..extra_at + extra_len).ok_or_else(cut)?;
        let name = if flags & FLAG_UTF8 != 0 {
            std::str::from_utf8(raw_name)
                .map(str::to_string)
                .map_err(|_| format!("entry {number}: its name is not UTF-8"))?
        } else {
            String::from_utf8_lossy(raw_name).into_owned()
        };
        let (mut size, mut compressed, mut offset) =
            (u64::from(w(24)), u64::from(w(20)), u64::from(w(42)));
        zip64(extra, &mut size, &mut compressed, &mut offset)
            .map_err(|e| format!("{name}: {e}"))?;
        let folder = name.ends_with('/');
        let mut refused = if flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION | FLAG_MASKED_HEADER)
            != 0
            || method == AE_X
        {
            Some("encrypted".to_string())
        } else if let Some(why) = unsafe_name(&name) {
            Some(why.to_string())
        } else if method != STORED && method != DEFLATED {
            Some(format!(
                "compressed with method {method}; only stored and deflate are read"
            ))
        } else {
            None
        };

        // The local header (APPNOTE 4.3.7) must lie before the central directory and agree
        // with it; its data must end before the central directory too.
        let local = usize::try_from(offset)
            .ok()
            .filter(|l| l.checked_add(LOCAL_LEN).is_some_and(|e| e <= cd_start))
            .ok_or_else(|| format!("{name}: its local header lies outside the archive's data"))?;
        if u32_at(bytes, local) != Some(LOCAL) {
            return Err(format!("{name}: no local header where the directory says"));
        }
        let l16 = |o: usize| u16_at(bytes, local + o).unwrap_or(0);
        let l32 = |o: usize| u32_at(bytes, local + o).unwrap_or(0);
        let data_start = local + LOCAL_LEN + usize::from(l16(26)) + usize::from(l16(28));
        let data_end = usize::try_from(compressed)
            .ok()
            .and_then(|c| data_start.checked_add(c))
            .filter(|e| *e <= cd_start)
            .ok_or_else(|| format!("{name}: its data runs into the central directory"))?;
        let local_name = bytes.get(local + LOCAL_LEN..local + LOCAL_LEN + usize::from(l16(26)));
        if refused.as_deref() != Some("encrypted") {
            let mut differs = l16(8) != method
                || (l16(6) & FLAG_ENCRYPTED) != (flags & FLAG_ENCRYPTED)
                || local_name != Some(raw_name);
            // With a data descriptor the local header's sizes are zero; a ZIP64 entry's local
            // sizes are all ones and in its own extra field.
            if l16(6) & FLAG_DATA_DESCRIPTOR == 0 && l32(18) != u32::MAX && l32(22) != u32::MAX {
                differs |= l32(14) != crc
                    || u64::from(l32(18)) != compressed
                    || u64::from(l32(22)) != size;
            }
            if differs {
                return Err(format!(
                    "{name}: its local header and the central directory disagree"
                ));
            }
        }
        if refused.is_none() && size > limit {
            refused = Some(format!(
                "it states {size} bytes uncompressed, more than {limit}"
            ));
        }
        if refused.is_none() && method == STORED && size != compressed {
            refused = Some("stored, but its two sizes differ".to_string());
        }
        spans.push((local, data_end, entries.len()));
        entries.push(Entry {
            name,
            folder,
            refused,
            method,
            crc,
            size,
            data: data_start..data_end,
        });
        at = next;
    }
    // No two entries may share bytes: overlapping entries are how a small archive is made to
    // inflate to many times its size.
    spans.sort_unstable();
    for pair in spans.windows(2) {
        if let [(_, end_a, a), (start_b, _, b)] = pair {
            if start_b < end_a {
                let name = |i: &usize| entries.get(*i).map(|e| e.name.as_str()).unwrap_or("");
                return Err(format!(
                    "the data of {} overlap",
                    board_model::english_list(&[name(a), name(b)], board_model::Conjunction::And)
                ));
            }
        }
    }
    Ok(Archive {
        bytes: std::borrow::Cow::Borrowed(bytes),
        entries,
        total,
    })
}

impl Archive<'_> {
    fn raw(&self, entry: &Entry) -> &[u8] {
        self.bytes.get(entry.data.clone()).unwrap_or_default()
    }

    /// At most the first `most` bytes of an entry, for telling what it is. Not checked against
    /// its CRC-32.
    pub fn head(&self, entry: &Entry, most: usize) -> Result<Vec<u8>, Fail> {
        let raw = self.raw(entry);
        match entry.method {
            STORED => Ok(raw.get(..most.min(raw.len())).unwrap_or_default().to_vec()),
            _ => match miniz_oxide::inflate::decompress_to_vec_with_limit(raw, most) {
                Ok(out) => Ok(out),
                Err(e) if e.status == TINFLStatus::HasMoreOutput => {
                    let mut out = e.output;
                    out.truncate(most);
                    Ok(out)
                }
                Err(_) => Err(Fail::Damaged("its deflate data is damaged".into())),
            },
        }
    }

    /// An entry's whole data, at most `limit` bytes of it, checked against the size and the
    /// CRC-32 the central directory states.
    pub fn read(&self, entry: &Entry, limit: usize) -> Result<Vec<u8>, Fail> {
        // What it holds must be what the directory says, so it need not be inflated to know.
        if entry.size > u64::try_from(limit).unwrap_or(u64::MAX) {
            return Err(Fail::TooLarge);
        }
        let raw = self.raw(entry);
        let out = match entry.method {
            STORED if raw.len() > limit => return Err(Fail::TooLarge),
            STORED => raw.to_vec(),
            _ => match miniz_oxide::inflate::decompress_to_vec_with_limit(raw, limit) {
                Ok(out) => out,
                Err(e) if e.status == TINFLStatus::HasMoreOutput => return Err(Fail::TooLarge),
                Err(_) => return Err(Fail::Damaged("its deflate data is damaged".into())),
            },
        };
        let got = u64::try_from(out.len()).unwrap_or(u64::MAX);
        if got != entry.size {
            return Err(Fail::Damaged(format!(
                "it holds {got} bytes, the central directory says {}",
                entry.size
            )));
        }
        if crc32(&out) != entry.crc {
            return Err(Fail::Damaged(
                "its CRC-32 differs from the central directory's".into(),
            ));
        }
        Ok(out)
    }
}

/// The CRC-32 of APPNOTE 4.4.7: the common CRC-32 of ISO 3309 (reflected polynomial 0xEDB88320),
/// started and finished with all ones.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            (0..8).fold(i as u32, |c, _| {
                if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                }
            })
        })
    });
    let mut c = u32::MAX;
    for &b in data {
        let index = usize::from((c as u8) ^ b);
        c = table.get(index).copied().unwrap_or(0) ^ (c >> 8);
    }
    !c
}

/// A small ZIP writer for tests: builds archives from the repository's own CC0 files, so no
/// binary ZIP is committed.
#[cfg(test)]
pub(crate) mod write {
    use super::*;

    /// One entry to write.
    #[derive(Clone)]
    pub struct File {
        pub name: String,
        pub data: Vec<u8>,
        pub deflate: bool,
        pub flags: u16,
        /// An uncompressed size to state in place of the true one (a lying header).
        pub stated_size: Option<u32>,
    }

    impl File {
        pub fn new(name: &str, data: &[u8]) -> Self {
            Self {
                name: name.into(),
                data: data.to_vec(),
                deflate: true,
                flags: 0,
                stated_size: None,
            }
        }
    }

    /// Where each entry's local header starts, and where the central directory and the end
    /// record start, for tests that break an archive on purpose.
    pub struct Layout {
        pub locals: Vec<usize>,
        pub central: usize,
        pub end: usize,
    }

    pub fn zip(files: &[File]) -> Vec<u8> {
        zip_with_layout(files).0
    }

    pub fn zip_with_layout(files: &[File]) -> (Vec<u8>, Layout) {
        let mut out = Vec::new();
        let mut central = Vec::new();
        let mut locals = Vec::new();
        for f in files {
            let packed = if f.deflate {
                miniz_oxide::deflate::compress_to_vec(&f.data, 6)
            } else {
                f.data.clone()
            };
            let method = if f.deflate { DEFLATED } else { STORED };
            let crc = crc32(&f.data);
            let size = f.stated_size.unwrap_or(f.data.len() as u32);
            let offset = out.len() as u32;
            locals.push(out.len());
            let name = f.name.as_bytes();
            out.extend(LOCAL.to_le_bytes());
            out.extend(20u16.to_le_bytes());
            out.extend(f.flags.to_le_bytes());
            out.extend(method.to_le_bytes());
            out.extend([0u8; 4]);
            out.extend(crc.to_le_bytes());
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend(size.to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name);
            out.extend(&packed);

            central.extend(CENTRAL.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(f.flags.to_le_bytes());
            central.extend(method.to_le_bytes());
            central.extend([0u8; 4]);
            central.extend(crc.to_le_bytes());
            central.extend((packed.len() as u32).to_le_bytes());
            central.extend(size.to_le_bytes());
            central.extend((name.len() as u16).to_le_bytes());
            central.extend([0u8; 12]);
            central.extend(offset.to_le_bytes());
            central.extend(name);
        }
        let start = out.len();
        out.extend(&central);
        let end = out.len();
        out.extend(END.to_le_bytes());
        out.extend([0u8; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend((start as u32).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        (
            out,
            Layout {
                locals,
                central: start,
                end,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::write::{zip, zip_with_layout, File};
    use super::*;

    const LIMIT: u64 = 1 << 20;

    #[test]
    fn crc32_of_a_known_text() {
        // The check value of this CRC for the nine digits.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn stored_and_deflated_entries_read_back() {
        let mut stored = File::new("a/plain.txt", b"hello, plain");
        stored.deflate = false;
        let packed = File::new("a/packed.txt", &b"hello, packed ".repeat(100));
        let bytes = zip(&[stored, packed]);
        assert!(is_zip(&bytes));
        let archive = open(&bytes, 10, LIMIT).unwrap();
        assert_eq!(archive.total, 2);
        let read: Vec<Vec<u8>> = archive
            .entries
            .iter()
            .map(|e| archive.read(e, 1 << 20).unwrap())
            .collect();
        assert_eq!(read[0], b"hello, plain");
        assert_eq!(read[1], b"hello, packed ".repeat(100));
        assert_eq!(archive.head(&archive.entries[1], 5).unwrap(), b"hello");
    }

    #[test]
    fn an_empty_archive_has_no_entries() {
        let bytes = zip(&[]);
        assert!(is_zip(&bytes));
        assert!(open(&bytes, 10, LIMIT).unwrap().entries.is_empty());
    }

    #[test]
    fn inflating_stops_at_the_limit() {
        // A deflate bomb: 4 MiB of zeros packs into a few kilobytes.
        let bytes = zip(&[File::new("bomb.gbr", &vec![0u8; 4 << 20])]);
        assert!(bytes.len() < 16 << 10);
        let archive = open(&bytes, 10, u64::MAX).unwrap();
        let entry = &archive.entries[0];
        assert_eq!(archive.read(entry, 1 << 20), Err(Fail::TooLarge));
        assert_eq!(archive.head(entry, 4096).unwrap().len(), 4096);
        // With a limit below what the directory states, it is refused before inflating.
        let archive = open(&bytes, 10, 1 << 20).unwrap();
        assert!(archive.entries[0]
            .refused
            .as_deref()
            .unwrap()
            .contains("more than 1048576"));
    }

    #[test]
    fn a_damaged_entry_fails_its_crc() {
        let mut file = File::new("a.txt", b"some text here");
        file.deflate = false;
        let (mut bytes, layout) = zip_with_layout(&[file]);
        // Change one byte of the stored data.
        bytes[layout.locals[0] + LOCAL_LEN + 5] ^= 1;
        let archive = open(&bytes, 10, LIMIT).unwrap();
        assert!(matches!(
            archive.read(&archive.entries[0], 1 << 20),
            Err(Fail::Damaged(m)) if m.contains("CRC-32")
        ));
    }

    #[test]
    fn names_that_leave_the_archive_are_refused() {
        for (name, why) in [
            ("../evil.gbr", "leaves the archive"),
            ("a/../../evil.gbr", "leaves the archive"),
            ("/etc/evil.gbr", "absolute"),
            ("C:/evil.gbr", "drive letter"),
            ("a\\..\\evil.gbr", "backslash"),
            ("a//evil.gbr", "not a plain path"),
        ] {
            let bytes = zip(&[File::new(name, b"x")]);
            let archive = open(&bytes, 10, LIMIT).unwrap();
            let refused = archive.entries[0].refused.clone().unwrap();
            assert!(refused.contains(why), "{name}: {refused}");
        }
        assert_eq!(unsafe_name("Project Outputs/board.gbr"), None);
        assert_eq!(unsafe_name("Project Outputs/"), None);
    }

    #[test]
    fn encrypted_entries_are_refused() {
        let mut file = File::new("secret.gbr", b"x");
        file.flags = FLAG_ENCRYPTED;
        let archive_bytes = zip(&[file]);
        let archive = open(&archive_bytes, 10, LIMIT).unwrap();
        assert_eq!(archive.entries[0].refused.as_deref(), Some("encrypted"));
    }

    #[test]
    fn only_the_first_entries_are_looked_at() {
        let files: Vec<File> = (0..5)
            .map(|i| File::new(&format!("f{i}.txt"), b"x"))
            .collect();
        let bytes = zip(&files);
        let archive = open(&bytes, 3, LIMIT).unwrap();
        assert_eq!(archive.entries.len(), 3);
        assert_eq!(archive.total, 5);
    }

    #[test]
    fn a_truncated_central_directory_is_refused() {
        let files = [File::new("a.txt", b"aaa"), File::new("b.txt", b"bbb")];
        let (mut bytes, layout) = zip_with_layout(&files);
        // The end record says the directory is 10 bytes shorter than it is.
        let size_at = layout.end + 12;
        let size = u32_at(&bytes, size_at).unwrap() - 10;
        bytes[size_at..size_at + 4].copy_from_slice(&size.to_le_bytes());
        let e = open(&bytes, 10, LIMIT).err().unwrap();
        assert!(e.contains("cut short at entry 2 of 2"), "{e}");
        // A file cut off inside its directory has no end record left.
        let (bytes, layout) = zip_with_layout(&files);
        let e = open(&bytes[..layout.central + 50], 10, LIMIT)
            .err()
            .unwrap();
        assert!(e.contains("no end of central directory"), "{e}");
    }

    #[test]
    fn a_local_header_that_disagrees_is_refused() {
        let (mut bytes, layout) = zip_with_layout(&[File::new("a.txt", &b"abc".repeat(50))]);
        // The local header's uncompressed size, one more than the directory's.
        let at = layout.locals[0] + 22;
        let size = u32_at(&bytes, at).unwrap() + 1;
        bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
        let e = open(&bytes, 10, LIMIT).err().unwrap();
        assert!(e.contains("disagree"), "{e}");
    }

    #[test]
    fn overlapping_entries_are_refused() {
        let files = [File::new("a.txt", b"aaaa"), File::new("b.txt", b"bbbb")];
        let (mut bytes, layout) = zip_with_layout(&files);
        // The second directory entry becomes a copy of the first: the same local header, so
        // its data is the first one's.
        let len = CENTRAL_LEN + "a.txt".len();
        let first = bytes[layout.central..layout.central + len].to_vec();
        bytes[layout.central + len..layout.central + 2 * len].copy_from_slice(&first);
        let e = open(&bytes, 10, LIMIT).err().unwrap();
        assert!(e.contains("overlap"), "{e}");
    }

    #[test]
    fn a_comment_that_runs_past_the_end_is_refused() {
        let (mut bytes, layout) = zip_with_layout(&[File::new("a.txt", b"a")]);
        let at = layout.end + 20;
        bytes[at..at + 2].copy_from_slice(&40u16.to_le_bytes());
        let e = open(&bytes, 10, LIMIT).err().unwrap();
        assert!(e.contains("comment runs past the end"), "{e}");
    }

    #[test]
    fn other_methods_and_zip64_ends_are_refused() {
        let (mut bytes, layout) = zip_with_layout(&[File::new("a.txt", b"a")]);
        // Method 12 (BZIP2) in both headers.
        let local = layout.locals[0] + 8;
        bytes[local..local + 2].copy_from_slice(&12u16.to_le_bytes());
        let central = layout.central + 10;
        bytes[central..central + 2].copy_from_slice(&12u16.to_le_bytes());
        let archive = open(&bytes, 10, LIMIT).unwrap();
        assert!(archive.entries[0]
            .refused
            .as_deref()
            .unwrap()
            .contains("method 12"));
        let (mut bytes, layout) = zip_with_layout(&[File::new("a.txt", b"a")]);
        let offset = layout.end + 16;
        bytes[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let e = open(&bytes, 10, LIMIT).err().unwrap();
        assert!(e.contains("ZIP64"), "{e}");
    }
}
