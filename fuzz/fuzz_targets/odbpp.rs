//! Complete ODB++ file maps and raw archives, without file system access. `convert` uses this same
//! read.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use board_model::ReadError;
use libfuzzer_sys::fuzz_target;
use odbpp::Tree;
use std::collections::BTreeMap;

struct Files(BTreeMap<String, Vec<u8>>);

impl Tree for Files {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match self.0.get(path) {
            Some(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            bytes => Ok(bytes.cloned()),
        }
    }

    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self
            .0
            .get(path)
            .map(|bytes| bytes.iter().take(most).copied().collect()))
    }
}

fn take<'a>(input: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let value = input.get(..size)?;
    *input = input.get(size..)?;
    Some(value)
}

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
    guard::run(|| {
        // The public command API dispatches raw tar and gzip bytes to the existing
        // bounded archive reader; ZIP is exercised too when mutations produce one.
        let _ = dutchman_electronics::read_odbpp_archive(data);
        if let Some(files) = file_map(data) {
            let _ = odbpp::find_root(files.0.keys().map(String::as_str));
            if let (Some(info), Some(matrix)) = (
                files.0.get(odbpp::INFO_PATH),
                files.0.get(odbpp::MATRIX_PATH),
            ) {
                if let Ok(job) = odbpp::read_job(info, matrix) {
                    let _ = job.layer_listing();
                    let _ = job.layer_listing_counted(&files);
                    let _ = job.read(&files);
                }
            }
        }
    });
});
