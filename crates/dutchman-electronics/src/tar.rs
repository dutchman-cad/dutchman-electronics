//! In-memory ustar and gzip framing (POSIX pax ustar interchange format; RFC 1952 §2.3).
use crate::zip::{crc32, Archive, Entry};
use std::borrow::Cow;

const PATH_LIMIT: usize = 4096;
/// The most bytes of all paths together: a global path names every entry after it.
const PATHS_LIMIT: usize = 64 * 1024 * 1024;
pub(crate) fn is_tar(b: &[u8]) -> bool {
    b.starts_with(&[31, 139]) || b.get(257..262) == Some(b"ustar")
}
fn field(b: &[u8], start: usize, end: usize) -> Result<&[u8], String> {
    b.get(start..end).ok_or_else(|| "truncated archive".into())
}
fn text(b: &[u8]) -> Result<String, String> {
    let end = b.iter().position(|v| *v == 0).unwrap_or(b.len());
    let s = std::str::from_utf8(field(b, 0, end)?).map_err(|_| "non-UTF-8 tar path")?;
    if s.len() > PATH_LIMIT {
        return Err("tar path too long".into());
    }
    Ok(s.to_string())
}
fn octal(b: &[u8]) -> Result<usize, String> {
    let s = std::str::from_utf8(b)
        .map_err(|_| "invalid tar number")?
        .trim_matches(['\0', ' ']);
    usize::from_str_radix(if s.is_empty() { "0" } else { s }, 8)
        .map_err(|_| "invalid or overflowing tar number".into())
}
fn word(b: &[u8]) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        b.try_into().map_err(|_| "truncated gzip word")?,
    ))
}
fn gunzip(b: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let h = field(b, 0, 10)?;
    let flags = *h.get(3).ok_or("truncated gzip")?;
    if h.get(2) != Some(&8) || flags & 0xe0 != 0 {
        return Err("unsupported gzip header".into());
    }
    let mut at = 10usize;
    if flags & 4 != 0 {
        let len = field(b, at, at.saturating_add(2))?;
        let len = usize::from(u16::from_le_bytes([
            *len.first().ok_or("gzip extra")?,
            *len.get(1).ok_or("gzip extra")?,
        ]));
        at = at
            .checked_add(2)
            .and_then(|v| v.checked_add(len))
            .ok_or("gzip extra overflow")?;
        field(b, 0, at)?;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            let rest = b.get(at..).ok_or("truncated gzip string")?;
            let n = rest
                .iter()
                .take(PATH_LIMIT + 1)
                .position(|v| *v == 0)
                .ok_or("gzip string too long or truncated")?;
            at = at
                .checked_add(n)
                .and_then(|v| v.checked_add(1))
                .ok_or("gzip header overflow")?;
        }
    }
    if flags & 2 != 0 {
        let end = at.checked_add(2).ok_or("gzip header overflow")?;
        let crc = field(b, at, end)?;
        if (crc32(field(b, 0, at)?) & 0xffff)
            != u32::from(u16::from_le_bytes([
                *crc.first().ok_or("gzip CRC")?,
                *crc.get(1).ok_or("gzip CRC")?,
            ]))
        {
            return Err("bad gzip header CRC".into());
        }
        at = end;
    }
    // Stream API reports consumed bytes, so concatenated members and trailing data are refused.
    let raw = b.get(at..).ok_or("truncated gzip")?;
    let mut state =
        miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Raw);
    let mut out = Vec::new();
    let mut consumed = 0usize;
    loop {
        let mut chunk = [0u8; 8192];
        let result = miniz_oxide::inflate::stream::inflate(
            &mut state,
            raw.get(consumed..).ok_or("gzip offset")?,
            &mut chunk,
            miniz_oxide::MZFlush::None,
        );
        consumed = consumed
            .checked_add(result.bytes_consumed)
            .ok_or("gzip offset overflow")?;
        if result.bytes_written > limit.saturating_sub(out.len()) {
            return Err("gzip exceeds inflated size limit".into());
        }
        out.extend_from_slice(field(&chunk, 0, result.bytes_written)?);
        match result.status {
            Ok(miniz_oxide::MZStatus::StreamEnd) => break,
            Ok(_) if result.bytes_consumed != 0 || result.bytes_written != 0 => {}
            _ => return Err("damaged gzip deflate stream".into()),
        }
    }
    let trailer = raw.get(consumed..).ok_or("missing gzip trailer")?;
    if trailer.len() != 8 {
        return Err("gzip trailer missing, concatenated members, or trailing data".into());
    }
    if word(field(trailer, 0, 4)?)? != crc32(&out)
        || u64::from(word(field(trailer, 4, 8)?)?) != out.len() as u64
    {
        return Err("bad gzip CRC32 or ISIZE".into());
    }
    Ok(out)
}
fn pax(data: &[u8], path: &mut Option<String>, notes: &mut Vec<String>) -> Result<(), String> {
    let mut rest = data;
    let mut other = false;
    while !rest.is_empty() {
        let space = rest
            .iter()
            .position(|v| *v == b' ')
            .ok_or("bad pax length")?;
        let n: usize = std::str::from_utf8(field(rest, 0, space)?)
            .map_err(|_| "bad pax length")?
            .parse()
            .map_err(|_| "bad pax length")?;
        if n <= space.saturating_add(1) {
            return Err("bad pax record length".into());
        }
        let record = field(rest, space.saturating_add(1), n)?;
        let record = record.strip_suffix(b"\n").ok_or("bad pax terminator")?;
        if let Some(value) = record.strip_prefix(b"path=") {
            *path = Some(text(value)?);
        } else if record.starts_with(b"size=") {
            return Err("pax size overrides are not supported".into());
        } else {
            other = true;
        }
        rest = rest.get(n..).ok_or("bad pax record")?;
    }
    // Said once for a header: its records can be as short as four bytes.
    if other {
        notes.push("pax metadata other than path".into());
    }
    Ok(())
}
pub(crate) fn open(input: &[u8], most: usize, limit: usize) -> Result<Archive<'_>, String> {
    let bytes = if input.starts_with(&[31, 139]) {
        Cow::Owned(gunzip(input, limit)?)
    } else {
        Cow::Borrowed(input)
    };
    if bytes.len() > limit {
        return Err("tar exceeds size limit".into());
    }
    let mut entries = Vec::new();
    let mut at = 0usize;
    let mut count = 0usize;
    let mut path_bytes = 0usize;
    let mut local = None;
    let mut global = None;
    loop {
        let end = at.checked_add(512).ok_or("tar offset overflow")?;
        let h = field(&bytes, at, end)?;
        if h.iter().all(|v| *v == 0) {
            let rest = bytes.get(end..).ok_or("truncated tar end")?;
            if rest.len() < 512 || rest.iter().any(|v| *v != 0) {
                return Err("invalid tar end blocks".into());
            }
            break;
        }
        count = count.checked_add(1).ok_or("tar count overflow")?;
        if count > most {
            return Err("too many tar entries".into());
        }
        if h.get(257..262) != Some(b"ustar") {
            return Err("unsupported tar header".into());
        }
        let sum: usize = h
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    usize::from(*v)
                }
            })
            .sum();
        if octal(field(h, 148, 156)?)? != sum {
            return Err("bad tar checksum".into());
        }
        let size = octal(field(h, 124, 136)?)?;
        if size > limit {
            return Err("tar entry exceeds size limit".into());
        }
        let data_end = end.checked_add(size).ok_or("tar size overflow")?;
        let data = field(&bytes, end, data_end)?;
        let padded = size.checked_add(511).ok_or("tar size overflow")? / 512 * 512;
        at = end.checked_add(padded).ok_or("tar size overflow")?;
        field(&bytes, data_end, at)?;
        let kind = *h.get(156).ok_or("tar type missing")?;
        let mut metadata = Vec::new();
        if kind == b'x' || kind == b'g' {
            pax(
                data,
                if kind == b'x' {
                    &mut local
                } else {
                    &mut global
                },
                &mut metadata,
            )?;
        } else if kind == b'L' {
            local = Some(text(data)?);
            continue;
        }
        if kind == b'x' || kind == b'g' {
            if metadata.is_empty() {
                continue;
            }
            entries.push(Entry {
                name: format!("pax header {count}"),
                folder: false,
                refused: Some(metadata.join(", ")),
                method: 0,
                crc: 0,
                size: 0,
                data: end..end,
            });
            continue;
        }
        let name = text(field(h, 0, 100)?)?;
        let prefix = if h.get(257..263) == Some(b"ustar\0") {
            text(field(h, 345, 500)?)?
        } else {
            String::new()
        };
        let name = local.take().or_else(|| global.clone()).unwrap_or_else(|| {
            if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            }
        });
        let name = name.trim_start_matches("./").to_string();
        if kind == b'5' && (name.is_empty() || name == ".") {
            continue;
        }
        if name.len() > PATH_LIMIT
            || name.starts_with('/')
            || name.contains(['\\', ':'])
            || name.split('/').any(|v| v == "..")
            || name.chars().any(char::is_control)
            || name.is_empty()
        {
            return Err("unsafe tar path".into());
        }
        path_bytes = path_bytes.saturating_add(name.len());
        if path_bytes > PATHS_LIMIT {
            return Err("tar paths too long together".into());
        }
        entries.push(Entry {
            name,
            folder: kind == b'5',
            refused: if matches!(kind, 0 | b'0' | b'5') {
                None
            } else {
                Some(format!("tar entry type {kind} is not read"))
            },
            method: 0,
            crc: crc32(data),
            size: size as u64,
            data: end..data_end,
        });
    }
    Ok(Archive {
        total: entries.len(),
        entries,
        bytes,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn tar(files: &[(&str, &[u8], u8)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data, kind) in files {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
            h[148..156].fill(b' ');
            h[156] = *kind;
            h[257..263].copy_from_slice(b"ustar\0");
            let sum: usize = h.iter().map(|v| usize::from(*v)).sum();
            h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            out.extend(h);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }
    pub(crate) fn gzip(data: &[u8]) -> Vec<u8> {
        let mut out = vec![31, 139, 8, 0, 0, 0, 0, 0, 0, 255];
        out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
        out.extend(crc32(data).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out
    }
    #[test]
    fn hostile_tar_and_gzip() {
        let good = tar(&[("a", b"abc", b'0')]);
        assert!(open(&good, 10, 4096).is_ok());
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert!(open(&bad, 10, 4096).is_err());
        assert!(open(&good[..100], 10, 4096).is_err());
        assert!(open(&good[..513], 10, 4096).is_err());
        assert!(open(&good, 0, 4096).is_err());
        for name in ["../a", "/a", "./../a"] {
            assert!(open(&tar(&[(name, b"", b'0')]), 10, 4096).is_err());
        }
        let link = tar(&[("link", b"", b'2')]);
        assert!(open(&link, 10, 4096).unwrap().entries[0].refused.is_some());
        let mut huge = good.clone();
        huge[124..136].copy_from_slice(b"77777777777\0");
        huge[148..156].fill(b' ');
        let sum: usize = huge[..512].iter().map(|v| usize::from(*v)).sum();
        huge[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        assert!(open(&huge, 10, 4096).is_err());
        let compressed = gzip(&good);
        assert!(open(&compressed, 10, 4096).is_ok());
        let mut bad = compressed.clone();
        let at = bad.len() - 8;
        bad[at] ^= 1;
        assert!(open(&bad, 10, 4096).is_err());
        assert!(open(&gzip(&vec![0; 100_000]), 10, 4096).is_err());
        let mut concat = compressed.clone();
        concat.extend(&compressed);
        assert!(open(&concat, 10, 4096).is_err());
    }
    #[test]
    fn gzip_optional_fields_are_checked() {
        let data = tar(&[("a", b"abc", b'0')]);
        let normal = gzip(&data);
        let mut header = normal[..10].to_vec();
        header[3] = 4 | 8 | 16 | 2;
        header.extend([3, 0, 1, 2, 3]);
        header.extend(b"name\0comment\0");
        header.extend((crc32(&header) as u16).to_le_bytes());
        let crc_at = header.len() - 2;
        header.extend_from_slice(&normal[10..]);
        assert!(open(&header, 10, 4096).is_ok());
        header[crc_at] ^= 1;
        assert!(open(&header, 10, 4096).is_err());
        let mut reserved = normal.clone();
        reserved[3] = 0x20;
        assert!(open(&reserved, 10, 4096).is_err());
        let mut size = normal.clone();
        let last = size.len() - 1;
        size[last] ^= 1;
        assert!(open(&size, 10, 4096).is_err());
    }

    #[test]
    fn a_gzip_is_measured_by_what_it_unpacks_to() {
        // 1 MiB of zeros packs into about a kilobyte, whose trailer says 10 bytes.
        let mut bytes = gzip(&vec![0; 1 << 20]);
        assert!(bytes.len() < 4096);
        let at = bytes.len() - 4;
        bytes[at..].copy_from_slice(&10u32.to_le_bytes());
        let why = open(&bytes, 10, 1 << 19).err().unwrap();
        assert!(why.contains("inflated size limit"), "{why}");
    }

    #[test]
    fn many_pax_records_and_global_paths_stay_small() {
        let records = b"4 x\n".repeat(50_000);
        let bytes = tar(&[("pax", &records, b'x'), ("a", b"abc", b'0')]);
        let archive = open(&bytes, 10, 1 << 20).unwrap();
        assert_eq!(
            archive.entries[0].refused.as_deref(),
            Some("pax metadata other than path")
        );
        // One global path of 4,000 bytes names every entry after it.
        let path = format!("4011 path={}\n", "p".repeat(4000));
        let mut files: Vec<(&str, &[u8], u8)> = vec![("pax", path.as_bytes(), b'g')];
        files.resize(20_000, ("a", b"", b'0'));
        let why = open(&tar(&files), 100_000, 1 << 26).err().unwrap();
        assert!(why.contains("too long together"), "{why}");
    }

    #[test]
    fn extended_paths() {
        let long = tar(&[
            ("././@LongLink", b"folder/file\0", b'L'),
            ("short", b"abc", b'0'),
        ]);
        assert_eq!(
            open(&long, 10, 4096).unwrap().entries[0].name,
            "folder/file"
        );
        for kind in *b"xg" {
            // A record's length counts the whole record: its own digits, the space, the
            // keyword, the value and the newline. "path=folder/file" gives 20.
            let bytes = tar(&[
                ("pax", b"20 path=folder/file\n", kind),
                ("short", b"abc", b'0'),
            ]);
            assert_eq!(
                open(&bytes, 10, 4096).unwrap().entries[0].name,
                "folder/file"
            );
            let short = tar(&[
                ("pax", b"19 path=folder/file\n", kind),
                ("short", b"abc", b'0'),
            ]);
            assert!(open(&short, 10, 4096).is_err());
        }
    }
}
