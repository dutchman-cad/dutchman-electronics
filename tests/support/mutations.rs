//! Reproducible hostile inputs. Only test code; no random or fuzzing dependency.
#![allow(
    dead_code,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

pub const SEED: u64 = 0x6a09_e667_f3bc_c909;

pub fn mutate(original: &[u8], case: usize) -> Vec<u8> {
    let mut state = SEED ^ (case as u64).wrapping_add(1);
    let mut below = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n.max(1) as u64) as usize
    };
    let mut bytes = original.to_vec();
    let at = below(bytes.len());
    let end = at.saturating_add(1 + below(64)).min(bytes.len());
    match case % 8 {
        0 => {
            if let Some(b) = bytes.get_mut(at) {
                *b ^= 1 << below(8);
            }
        }
        1 => bytes.truncate(at),
        2 => {
            bytes.drain(at..end);
        }
        3 => {
            let copy = bytes[at..end].to_vec();
            bytes.splice(at..at, copy);
        }
        4 => {
            bytes.splice(at..end, [0xff; 8]);
        }
        5 => {
            let value: &[u8] = match below(5) {
                0 => b"NaN",
                1 => b"inf",
                2 => b"-1e999",
                3 => b"18446744073709551615",
                _ => b"1e300",
            };
            // Replace a numeric token rather than usually breaking the surrounding syntax.
            if let Some(start) = bytes
                .iter()
                .enumerate()
                .skip(at)
                .find_map(|(i, b)| b.is_ascii_digit().then_some(i))
            {
                let end = bytes[start..]
                    .iter()
                    .position(|b| !b.is_ascii_digit())
                    .map_or(bytes.len(), |n| start + n);
                bytes.splice(start..end, value.iter().copied());
            }
        }
        6 => {
            // Duplicate or delete a complete balanced expression/JSON record.
            if let Some(start) = bytes
                .iter()
                .enumerate()
                .skip(at)
                .find_map(|(i, b)| matches!(b, b'(' | b'{').then_some(i))
            {
                let (open, close) = if bytes[start] == b'(' {
                    (b'(', b')')
                } else {
                    (b'{', b'}')
                };
                let mut depth = 0usize;
                let mut quoted = false;
                let mut escaped = false;
                let mut matched_end = None;
                for (i, &b) in bytes.iter().enumerate().skip(start) {
                    if b == b'"' && !escaped {
                        quoted = !quoted;
                    }
                    if !quoted {
                        if b == open {
                            depth += 1;
                        }
                        if b == close {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                matched_end = Some(i + 1);
                                break;
                            }
                        }
                    }
                    escaped = b == b'\\' && !escaped;
                }
                if let Some(end) = matched_end {
                    if below(2) == 0 {
                        bytes.drain(start..end);
                    } else {
                        let copy = bytes[start..end].to_vec();
                        bytes.splice(start..start, copy);
                    }
                }
            }
        }
        _ => {
            let (open, close) = if original.first() == Some(&b'[') {
                (b'[', b']')
            } else {
                (b'(', b')')
            };
            bytes = vec![open; 256];
            bytes.extend_from_slice(original);
            bytes.extend([close; 256]);
        }
    }
    bytes
}

pub fn exercise(name: &str, original: &[u8], cases: usize, mut read: impl FnMut(&[u8])) {
    eprintln!("mutation start: {name}, seed {SEED:#x}, {cases} cases");
    for case in 0..cases {
        let bytes = mutate(original, case);
        if std::env::var_os("MUTATION_TRACE").is_some() {
            eprintln!("mutation case: {name}, {case}");
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&bytes)));
        assert!(result.is_ok(), "{name}: seed {SEED:#x}, case {case}");
    }
    eprintln!("mutation complete: {name}, {cases} cases");
}

pub fn fixtures(dir: &std::path::Path, suffix: &str) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().ends_with(suffix))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no fixtures in {}", dir.display());
    paths
}
