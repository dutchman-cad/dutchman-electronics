//! Tolerance for one known flaw in OLE / Compound File Binary containers written by other
//! programs (Microsoft's public MS-CFB specification describes the layout used here).
//!
//! A container's file allocation table (FAT) has one 4-byte entry per sector. Entries for
//! sectors past the end of the file must say "free" (`0xFFFFFFFF`). Some writers fill them
//! with "end of chain" (`0xFFFFFFFE`) instead, and the `cfb` crate then refuses the file
//! ("FAT has 128 entries, but file has only 22 sectors"). Those entries point at sectors that
//! do not exist, so treating them as free changes nothing that can be read.
//!
//! It also bounds what the `cfb` crate may be made to do, from the same specification (the sections
//! are named where they are used): a file may list one FAT sector many times, and each entry of
//! 4 bytes makes the crate hold a whole sector; and the crate follows a stream's chain from its
//! start again for each part it reads. The specification's own words:
//! - [2.2, Compound File Header](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/05060311-bfce-4b12-874d-71fd4ce63aea):
//!   "DIFAT (436 bytes): This array of 32-bit integer fields contains the first 109 FAT sector
//!   locations of the compound file."
//! - [2.5.1, DIFAT sectors](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/0afa4e43-b18f-432a-9917-4f276eca7a73):
//!   "The DIFAT sectors are linked together by the last field in each DIFAT sector."
//! - [2.6.1, directory entry](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/60fe8611-66c3-496b-b70d-a504c94c9ace):
//!   the fields before "Starting Sector Location" take 116 bytes together.

use std::borrow::Cow;
use std::io::{Cursor, ErrorKind, Read};

use board_model::{ReadError, MAX_INPUT_BYTES};

const FREE: u32 = 0xFFFF_FFFF;
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
/// FAT sector numbers held in the header itself; more than this needs the DIFAT chain, which a
/// small file never has, so such files are left alone.
const HEADER_DIFAT: usize = 109;

/// The bytes of a small stream's sector (MS-CFB 2.2, "Mini Sector Shift"), and the length from
/// which a stream has whole sectors of its own ("Mini Stream Cutoff Size").
const MINI_SECTOR: u64 = 64;
const MINI_CUTOFF: u64 = 4_096;
/// The `cfb` crate reads a stream in parts of this many bytes and follows its chain for each.
const READ_PART: u64 = 8_192;
/// The most chain steps all reads of one container may take together. One stream of
/// [`MAX_INPUT_BYTES`] takes 17 thousand million, so no single stream is refused; many small
/// streams in a long mini stream are.
const MAX_CHAIN_STEPS: u64 = 20_000_000_000;
/// The most names all reads may compare: a hostile folder is a list and not a balanced tree, so
/// that finding one stream may pass every other. It allows 10,000 streams among 10,000 entries.
const MAX_NAMES_COMPARED: u64 = 100_000_000;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// The container's bytes, with "end of chain" FAT entries for sectors past the end of the file
/// set to "free". Returns the bytes unchanged (borrowed) when nothing needed changing, and how
/// many entries were changed.
pub(crate) fn normalized(bytes: &[u8]) -> (Cow<'_, [u8]>, usize) {
    match fixes(bytes) {
        Some(offsets) if !offsets.is_empty() => {
            let mut owned = bytes.to_vec();
            for at in &offsets {
                if let Some(slot) = owned.get_mut(*at..at.saturating_add(4)) {
                    slot.copy_from_slice(&FREE.to_le_bytes());
                }
            }
            (Cow::Owned(owned), offsets.len())
        }
        _ => (Cow::Borrowed(bytes), 0),
    }
}

/// Byte offsets of the FAT entries to set free, or `None` when the header cannot be read.
fn fixes(bytes: &[u8]) -> Option<Vec<usize>> {
    let shift = u16_at(bytes, 30)?;
    if !(9..=12).contains(&shift) {
        return None;
    }
    let sector = 1usize << shift;
    let fat_sectors = usize::try_from(u32_at(bytes, 44)?).ok()?;
    if fat_sectors > HEADER_DIFAT {
        return None;
    }
    // The header fills the first sector (512 bytes, or 4096 in version 4 files), so sector `n`
    // starts at `(n + 1) * sector`. A last sector may be cut short; it still exists.
    let file_sectors = bytes.len().div_ceil(sector).saturating_sub(1);
    let per_sector = sector / 4;
    let mut out = Vec::new();
    for k in 0..fat_sectors {
        let fat = usize::try_from(u32_at(bytes, 76usize.checked_add(k.checked_mul(4)?)?)?).ok()?;
        let start = fat.checked_add(1)?.checked_mul(sector)?;
        for i in 0..per_sector {
            let index = k.checked_mul(per_sector)?.checked_add(i)?;
            let at = start.checked_add(i.checked_mul(4)?)?;
            if index >= file_sectors && u32_at(bytes, at)? == END_OF_CHAIN {
                out.push(at);
            }
        }
    }
    Some(out)
}

/// The size of a sector, and how many of them follow the header.
fn sectors(bytes: &[u8]) -> Option<(usize, usize)> {
    let shift = u16_at(bytes, 30).filter(|shift| (9..=12).contains(shift))?;
    let sector = 1usize << shift;
    Some((sector, bytes.len().div_ceil(sector).saturating_sub(1)))
}

/// The byte at which sector `number` starts.
fn sector_at(number: u32, sector: usize) -> Option<usize> {
    usize::try_from(number)
        .ok()?
        .checked_add(1)?
        .checked_mul(sector)
}

/// The FAT sectors the file lists: the 109 of the header (MS-CFB 2.2, "DIFAT"), and those of the
/// DIFAT sectors, which are linked by their last field (MS-CFB 2.5.1, "Next DIFAT Sector
/// Location"). An error when they are more than the file has sectors, since each is a sector of
/// its own; then the list is no longer than the file. `None` when the header cannot be read.
fn fat_sectors(bytes: &[u8]) -> Option<Result<Vec<u32>, ReadError>> {
    let (sector, most) = sectors(bytes)?;
    let mut listed: Vec<u32> = Vec::new();
    let mut add = |at: usize, count: usize| -> bool {
        for i in 0..count {
            let entry = i
                .checked_mul(4)
                .and_then(|i| at.checked_add(i))
                .and_then(|at| u32_at(bytes, at));
            match entry {
                Some(FREE) => {}
                Some(_) if listed.len() >= most => return false,
                Some(entry) => listed.push(entry),
                None => break,
            }
        }
        true
    };
    let refused = || {
        ReadError::Invalid(format!(
            "the container lists more sectors of its allocation table than the {most} sectors it \
             has"
        ))
    };
    if !add(76, HEADER_DIFAT) {
        return Some(Err(refused()));
    }
    let entries = (sector / 4).saturating_sub(1);
    let mut next = u32_at(bytes, 68)?;
    // Each DIFAT sector is one of the file's, so a longer chain goes round.
    for _ in 0..most {
        let Some(at) = sector_at(next, sector).filter(|at| *at < bytes.len()) else {
            break;
        };
        if !add(at, entries) {
            return Some(Err(refused()));
        }
        let last = entries.checked_mul(4).and_then(|end| at.checked_add(end));
        let Some(after) = last.and_then(|last| u32_at(bytes, last)) else {
            break;
        };
        next = after;
    }
    Some(Ok(listed))
}

/// How many sectors the mini stream takes, which holds the small streams: the chain from the root
/// entry, the first of the first directory sector (MS-CFB 2.2, "First Directory Sector Location",
/// and 2.6.1, "Starting Sector Location").
fn mini_stream_sectors(bytes: &[u8], fat: &[u32]) -> Option<u64> {
    let (sector, most) = sectors(bytes)?;
    let root = sector_at(u32_at(bytes, 48)?, sector)?;
    let mut at = u32_at(bytes, root.checked_add(116)?)?;
    let mut steps = 0u64;
    let most = u64::try_from(most).ok()?;
    while steps < most {
        let place = usize::try_from(at).ok()?;
        let per_sector = sector / 4;
        let Some(&table) = place.checked_div(per_sector).and_then(|i| fat.get(i)) else {
            break;
        };
        steps = steps.saturating_add(1);
        let entry = place.checked_rem(per_sector)?.checked_mul(4)?;
        let Some(next) = sector_at(table, sector)
            .and_then(|start| start.checked_add(entry))
            .and_then(|entry| u32_at(bytes, entry))
        else {
            break;
        };
        at = next;
    }
    Some(steps)
}

/// Opens a container, after a look at how much memory its allocation table would take.
pub(crate) fn open(bytes: &[u8]) -> Result<cfb::CompoundFile<Cursor<&[u8]>>, ReadError> {
    if let Some(Err(why)) = fat_sectors(bytes) {
        return Err(why);
    }
    cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| ReadError::Invalid(e.to_string()))
}

/// An open container whose reads share a limit on their work.
pub(crate) struct Opened<'a> {
    file: cfb::CompoundFile<Cursor<&'a [u8]>>,
    sector: u64,
    /// The sectors of the mini stream, passed again for each 64 bytes of a small stream.
    mini: u64,
    /// The streams and folders of the container.
    entries: u64,
    steps_left: u64,
    names_left: u64,
}

impl<'a> Opened<'a> {
    /// Opens the container for reading its streams by path.
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, ReadError> {
        let file = open(bytes)?;
        let whole = sectors(bytes);
        let fat = fat_sectors(bytes).and_then(Result::ok).unwrap_or_default();
        let all = whole.map_or(0, |(_, count)| count);
        let mini = mini_stream_sectors(bytes, &fat)
            .unwrap_or_else(|| u64::try_from(all).unwrap_or(u64::MAX));
        let entries = u64::try_from(file.walk().count()).unwrap_or(u64::MAX);
        Ok(Self {
            file,
            sector: whole.map_or(512, |(sector, _)| u64::try_from(sector).unwrap_or(512)),
            mini,
            entries,
            steps_left: MAX_CHAIN_STEPS,
            names_left: MAX_NAMES_COMPARED,
        })
    }

    /// The chain steps that a stream of `len` bytes takes.
    fn steps(&self, len: u64) -> u64 {
        if len < MINI_CUTOFF {
            return len.div_ceil(MINI_SECTOR).saturating_mul(self.mini);
        }
        let chain = len.div_ceil(self.sector.max(1));
        len.div_ceil(READ_PART).saturating_mul(chain)
    }

    /// Reads one stream, or `None` when the file has no such stream. An error when it is damaged,
    /// or when the streams read so far leave too little of the shared work.
    pub(crate) fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, ReadError> {
        let limit = |what: &str| {
            ReadError::Invalid(format!(
                "{path}: the streams of the container take too many steps to {what}"
            ))
        };
        self.names_left = self
            .names_left
            .checked_sub(self.entries)
            .ok_or_else(|| limit("find"))?;
        let stream = match self.file.open_stream(path) {
            Ok(stream) => stream,
            // No such name, or a folder of that name.
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::InvalidInput) => {
                return Ok(None);
            }
            Err(e) => return Err(ReadError::Invalid(format!("{path}: {e}"))),
        };
        let steps = self.steps(stream.len());
        self.steps_left = self
            .steps_left
            .checked_sub(steps)
            .ok_or_else(|| limit("read"))?;
        let mut data = Vec::new();
        stream
            .take(MAX_INPUT_BYTES as u64)
            .read_to_end(&mut data)
            .map_err(|e| ReadError::Invalid(format!("{path}: {e}")))?;
        Ok(Some(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A real container from the `cfb` crate, then its spare FAT entries spoiled the way some
    /// writers spoil them.
    fn spoiled() -> (Vec<u8>, Vec<u8>) {
        let mut cf = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        cf.create_stream("/Data")
            .unwrap()
            .write_all(b"hello")
            .unwrap();
        cf.flush().unwrap();
        let good = cf.into_inner().into_inner();
        let mut bad = good.clone();
        let sector = 1usize << u16_at(&bad, 30).unwrap();
        let fat = u32_at(&bad, 76).unwrap() as usize;
        let start = (fat + 1) * sector;
        let file_sectors = bad.len().div_ceil(sector) - 1;
        for i in file_sectors..sector / 4 {
            let at = start + i * 4;
            bad[at..at + 4].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
        }
        (good, bad)
    }

    #[test]
    fn spoiled_spare_entries_are_set_free() {
        let (good, bad) = spoiled();
        assert!(cfb::CompoundFile::open(Cursor::new(&bad[..])).is_err());
        let (fixed, changed) = normalized(&bad);
        assert!(changed > 0);
        assert_eq!(fixed.as_ref(), &good[..]);
        let mut cf = cfb::CompoundFile::open(Cursor::new(fixed.as_ref())).unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut cf.open_stream("/Data").unwrap(), &mut text).unwrap();
        assert_eq!(text, "hello");
    }

    #[test]
    fn a_good_file_is_left_alone() {
        let (good, _) = spoiled();
        let (same, changed) = normalized(&good);
        assert_eq!(changed, 0);
        assert!(matches!(same, Cow::Borrowed(_)));
    }

    #[test]
    fn garbage_is_left_alone() {
        assert_eq!(normalized(b"short").1, 0);
        assert_eq!(normalized(&[0xff; 600]).1, 0);
    }

    /// One FAT sector in all 109 places of the header: a table far longer than the file. It is
    /// refused before the table is built.
    #[test]
    fn an_allocation_table_listed_again_and_again_is_refused() {
        let (mut bytes, _) = spoiled();
        let fat = u32_at(&bytes, 76).unwrap().to_le_bytes();
        for at in (76..512).step_by(4) {
            bytes[at..at + 4].copy_from_slice(&fat);
        }
        let why = open(&bytes).err().unwrap().to_string();
        assert!(why.contains("allocation table"), "{why}");
        assert!(crate::list_streams(&bytes).is_err());
    }

    /// A DIFAT sector that names itself as the next one ends, too.
    #[test]
    fn a_circle_of_allocation_table_lists_ends() {
        let (mut bytes, _) = spoiled();
        let sector = 1usize << u16_at(&bytes, 30).unwrap();
        let own = u32::try_from(bytes.len() / sector - 1).unwrap();
        let mut list = vec![0xff; sector];
        list[sector - 4..].copy_from_slice(&own.to_le_bytes());
        bytes.extend(list);
        bytes[68..72].copy_from_slice(&own.to_le_bytes());
        assert!(fat_sectors(&bytes).unwrap().is_ok());
        assert!(open(&bytes).is_err());
    }

    #[test]
    fn reads_share_their_steps_and_their_names() {
        let (good, _) = spoiled();
        let mut opened = Opened::new(&good).unwrap();
        assert_eq!(opened.mini, 1);
        // The root and the stream.
        assert_eq!(opened.entries, 2);
        assert_eq!(opened.read("/Data").unwrap().unwrap(), b"hello");
        assert_eq!(opened.read("/None").unwrap(), None);
        assert_eq!(opened.steps_left, MAX_CHAIN_STEPS - 1);
        assert_eq!(opened.names_left, MAX_NAMES_COMPARED - 4);
        // The longest stream alone is within the limit.
        opened.sector = 512;
        assert!(opened.steps(MAX_INPUT_BYTES as u64) <= MAX_CHAIN_STEPS);
        opened.steps_left = 0;
        assert!(opened.read("/Data").is_err());
        opened.names_left = 1;
        assert!(opened.read("/None").is_err());
    }
}
