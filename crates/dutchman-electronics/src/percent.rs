//! Percent-encoded names in links to 3D models (`my%20part.step` for `my part.step`).
//!
//! KiCad 10.0.9 does not decode them: it looks for the name as it is written, and does not find
//! `my part.step` under the link `my%20part.step`. Other programs write such links, so a link is
//! looked for as it is written first, and decoded only when no file is there.

/// The link with its escapes decoded, or `None` when that changes nothing.
///
/// Each part of the path is decoded by itself, once. A part stays as it is when it has a broken
/// escape or is not UTF-8 when decoded, and when the decoded part would be more than a plain
/// name: a folder separator, a drive, a variable, a control character, or a `.` or `..`. So a
/// decoded link never leads out of a folder that the written one stays in.
pub(crate) fn decoded(link: &str) -> Option<String> {
    if !link.contains('%') {
        return None;
    }
    let mut out = String::with_capacity(link.len());
    for piece in link.split_inclusive(['/', '\\']) {
        let end = piece
            .len()
            .saturating_sub(usize::from(piece.ends_with(['/', '\\'])));
        let (part, separator) = piece.split_at_checked(end).unwrap_or((piece, ""));
        match part_decoded(part) {
            Some(plain) => out.push_str(&plain),
            None => out.push_str(part),
        }
        out.push_str(separator);
    }
    (out != link).then_some(out)
}

fn part_decoded(part: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(part.len());
    let mut rest = part.as_bytes();
    let digit = |byte: u8| {
        char::from(byte)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    while let Some((first, after)) = rest.split_first() {
        if *first != b'%' {
            bytes.push(*first);
            rest = after;
            continue;
        }
        let [high, low, after @ ..] = after else {
            return None;
        };
        let byte = digit(*high)?.checked_mul(16)?.checked_add(digit(*low)?)?;
        // What the escape stands for must not be more than a letter of the name.
        if matches!(byte, b'/' | b'\\' | b':' | b'$') || byte.is_ascii_control() {
            return None;
        }
        bytes.push(byte);
        rest = after;
    }
    let plain = String::from_utf8(bytes).ok()?;
    let climbs = matches!(plain.trim(), "" | "." | ".." | "~");
    (!climbs && !plain.chars().any(char::is_control)).then_some(plain)
}

#[cfg(test)]
mod tests {
    use super::decoded;

    #[test]
    fn names_are_decoded_part_by_part() {
        for (link, wanted) in [
            ("my%20part.step", "my part.step"),
            ("${KIPRJMOD}/a%20b/c%2bd.step", "${KIPRJMOD}/a b/c+d.step"),
            ("shapes\\T%C3%AAte.step", "shapes\\Tête.step"),
            // Decoded once: `%25` is a percent sign, not the start of another escape.
            ("a%2520b.step", "a%20b.step"),
            // A part with a broken escape stays, and the others are decoded.
            ("a%20b/100%.step", "a b/100%.step"),
            ("a%20b/%zz%20.step", "a b/%zz%20.step"),
        ] {
            assert_eq!(decoded(link).as_deref(), Some(wanted), "{link}");
        }
    }

    #[test]
    fn a_decoded_link_stays_in_its_folder() {
        for link in [
            "part.step",
            "100%.step",
            "%2",
            "%",
            "%GG.step",
            "%+1.step",
            "..%2Fsecret.step",
            "%2e%2e/secret.step",
            ".%2E/secret.step",
            "%2Fetc%2Fsecret.step",
            "a%5c..%5csecret.step",
            "C%3Asecret.step",
            "%24{HOME}/secret.step",
            "a%00.step",
            "a%0a.step",
            // Not UTF-8, and a control character of two bytes.
            "a%ff.step",
            "a%C2%85.step",
            "%7E/secret.step",
        ] {
            assert_eq!(decoded(link), None, "{link}");
        }
    }
}
