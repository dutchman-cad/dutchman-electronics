//! RFC 8785 (JSON Canonicalization Scheme) serialization of a JSON value tree.

use dutchman_board_core::{Refusal, RefusalKind};
use serde_json::{Number, Value};

struct Out {
    bytes: Vec<u8>,
    limit: u64,
    pretty: bool,
}

impl Out {
    fn push(&mut self, s: &str) -> Result<(), Refusal> {
        self.bytes.extend_from_slice(s.as_bytes());
        if self.bytes.len() as u64 > self.limit {
            return Err(Refusal::new(
                RefusalKind::Budget,
                "budget.max_output_bytes",
                "output is larger than the output limit",
            ));
        }
        Ok(())
    }
}

/// The ECMAScript `Number.prototype.toString` form of a finite binary64 value, as RFC 8785
/// requires. Negative zero prints as `0`.
pub fn format_f64(v: f64) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    if v == 0.0 {
        return Some("0".to_string());
    }
    let sign = if v < 0.0 { "-" } else { "" };
    // Rust prints the shortest digits that round-trip, as `d.ddde±x`.
    let sci = format!("{:e}", v.abs());
    let (mantissa, exp) = sci.split_once('e')?;
    let exp: i32 = exp.parse().ok()?;
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = i32::try_from(digits.len()).ok()?;
    let n = exp + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat(usize::try_from(n - k).ok()?))
    } else if 0 < n && n <= 21 {
        let (a, b) = digits.split_at(usize::try_from(n).ok()?);
        format!("{a}.{b}")
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat(usize::try_from(-n).ok()?))
    } else {
        let e = n - 1;
        let es = if e < 0 {
            format!("-{}", -e)
        } else {
            format!("+{e}")
        };
        if k == 1 {
            format!("{digits}e{es}")
        } else {
            let (a, b) = digits.split_at(1);
            format!("{a}.{b}e{es}")
        }
    };
    Some(format!("{sign}{body}"))
}

fn number(n: &Number) -> Option<String> {
    if let Some(u) = n.as_u64() {
        return Some(u.to_string());
    }
    if let Some(i) = n.as_i64() {
        return Some(i.to_string());
    }
    format_f64(n.as_f64()?)
}

fn string(out: &mut Out, s: &str) -> Result<(), Refusal> {
    // Most strings need no escape and go straight to the output.
    if !s.bytes().any(|b| b < 0x20 || b == b'"' || b == b'\\') {
        out.bytes.push(b'"');
        out.bytes.extend_from_slice(s.as_bytes());
        return out.push("\"");
    }
    let mut buf = String::with_capacity(s.len() + 2);
    buf.push('"');
    for c in s.chars() {
        match c {
            '"' => buf.push_str("\\\""),
            '\\' => buf.push_str("\\\\"),
            '\u{8}' => buf.push_str("\\b"),
            '\t' => buf.push_str("\\t"),
            '\n' => buf.push_str("\\n"),
            '\u{c}' => buf.push_str("\\f"),
            '\r' => buf.push_str("\\r"),
            c if (c as u32) < 0x20 => buf.push_str(&format!("\\u{:04x}", c as u32)),
            c => buf.push(c),
        }
    }
    buf.push('"');
    out.push(&buf)
}

fn value(out: &mut Out, v: &Value, depth: u32, indent: usize) -> Result<(), Refusal> {
    if depth > 256 {
        return Err(Refusal::new(
            RefusalKind::Budget,
            "budget.max_depth",
            "value is nested too deeply",
        ));
    }
    let nl = |out: &mut Out, level: usize| -> Result<(), Refusal> {
        if out.pretty {
            out.push(&format!("\n{}", "  ".repeat(level)))
        } else {
            Ok(())
        }
    };
    match v {
        Value::Null => out.push("null"),
        Value::Bool(b) => out.push(if *b { "true" } else { "false" }),
        Value::Number(n) => match number(n) {
            Some(s) => out.push(&s),
            None => Err(Refusal::new(
                RefusalKind::Invalid,
                "encode.not_finite",
                "a number is not finite",
            )),
        },
        Value::String(s) => string(out, s),
        Value::Array(items) => {
            out.push("[")?;
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(",")?;
                }
                nl(out, indent + 1)?;
                value(out, item, depth + 1, indent + 1)?;
            }
            if !items.is_empty() {
                nl(out, indent)?;
            }
            out.push("]")
        }
        Value::Object(map) => {
            // RFC 8785: members sorted by the UTF-16 code units of their names.
            let mut members: Vec<(&String, &Value)> = map.iter().collect();
            members.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push("{")?;
            for (i, (k, child)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(",")?;
                }
                nl(out, indent + 1)?;
                string(out, k)?;
                out.push(if out.pretty { ": " } else { ":" })?;
                value(out, child, depth + 1, indent + 1)?;
            }
            if !members.is_empty() {
                nl(out, indent)?;
            }
            out.push("}")
        }
    }
}

/// Canonical bytes: RFC 8785, UTF-8, no BOM, no insignificant whitespace.
pub fn canonical_bytes(v: &Value, max_output_bytes: u64) -> Result<Vec<u8>, Refusal> {
    let mut out = Out {
        bytes: Vec::new(),
        limit: max_output_bytes,
        pretty: false,
    };
    value(&mut out, v, 0, 0)?;
    Ok(out.bytes)
}

/// The same canonical key order and number form, indented for people (used for the checked-in
/// schema). Not a canonical form.
pub fn pretty_bytes(v: &Value, max_output_bytes: u64) -> Result<Vec<u8>, Refusal> {
    let mut out = Out {
        bytes: Vec::new(),
        limit: max_output_bytes,
        pretty: true,
    };
    value(&mut out, v, 0, 0)?;
    out.bytes.push(b'\n');
    Ok(out.bytes)
}
