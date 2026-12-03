//! Allocation-free resource checks before constructing a JSON value tree.
use crate::{ReadError, MAX_INPUT_BYTES};

/// Maximum JSON nesting and lexical values, including object keys.
pub const MAX_JSON_DEPTH: usize = 64;
pub const MAX_JSON_VALUES: usize = 2_000_000;

/// Bounds allocation and recursive destruction before a JSON parser allocates its tree.
/// This is a resource check, not a JSON validator; the format's parser validates syntax.
pub fn check_json(bytes: &[u8]) -> Result<(), ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    check(bytes, MAX_JSON_DEPTH, MAX_JSON_VALUES)
}

fn check(bytes: &[u8], max_depth: usize, max_values: usize) -> Result<(), ReadError> {
    let (mut depth, mut values) = (0usize, 0usize);
    let (mut quoted, mut escaped, mut atom) = (false, false, false);
    for &b in bytes {
        if quoted {
            if b == b'"' && !escaped {
                quoted = false;
            }
            escaped = b == b'\\' && !escaped;
            continue;
        }
        match b {
            b'"' => {
                quoted = true;
                atom = false;
                values += 1;
            }
            b'[' | b'{' => {
                depth += 1;
                values += 1;
                atom = false;
            }
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                atom = false;
            }
            b',' | b':' | b' ' | b'\n' | b'\r' | b'\t' => atom = false,
            _ => {
                if !atom {
                    values += 1;
                    atom = true;
                }
            }
        }
        if depth > max_depth || values > max_values {
            return Err(ReadError::Invalid(
                "JSON nesting/value resource limit exceeded".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_before_tree_allocation_and_ignores_quoted_delimiters() {
        assert!(check(br#"[0,0,0]"#, 1, 4).is_ok());
        assert!(check(br#"[0,0,0]"#, 1, 3).is_err());
        assert!(check(br#"[[[]]]"#, 2, 10).is_err());
        assert!(check(br#"{"x":"[\"{\\"}"#, 1, 3).is_ok());
        assert!(check_json(&vec![b'['; MAX_JSON_DEPTH + 1]).is_err());
    }
}
