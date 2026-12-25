//! Complete LibrePCB projects as file maps and as raw archives, without file system access.
#![no_main]

use board_model::ReadError;
use libfuzzer_sys::fuzz_target;
use librepcb::Tree;
use std::collections::BTreeMap;

struct Files(BTreeMap<String, Vec<u8>>);

impl Tree for Files {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match self.0.get(path) {
            Some(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            bytes => Ok(bytes.cloned()),
        }
    }
}

fn take<'a>(input: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let value = input.get(..size)?;
    *input = input.get(size..)?;
    Some(value)
}

/// The same framing as the `odbpp` target's.
fn file_map(mut input: &[u8]) -> Option<Files> {
    let count = u16::from_le_bytes(take(&mut input, 2)?.try_into().ok()?);
    if count > 1024 {
        return None;
    }
    let mut files = BTreeMap::new();
    for _ in 0..count {
        let name_len = u16::from_le_bytes(take(&mut input, 2)?.try_into().ok()?);
        let size = u32::from_le_bytes(take(&mut input, 4)?.try_into().ok()?);
        let name = String::from_utf8_lossy(take(&mut input, usize::from(name_len))?).into_owned();
        let bytes = take(&mut input, usize::try_from(size).ok()?)?.to_vec();
        files.insert(name, bytes);
    }
    Some(Files(files))
}

fuzz_target!(|data: &[u8]| {
    let _ = dutchman_electronics::read_librepcb_archive(data, None);
    if let Some(files) = file_map(data) {
        if let Ok(paths) = librepcb::board_paths(&files) {
            for path in paths.iter().take(4) {
                let _ = librepcb::read_project(&files, Some(path));
            }
        }
        let _ = librepcb::layers(&files, None);
    }
});
