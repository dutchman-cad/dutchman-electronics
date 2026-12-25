//! The saved copper of the pours: one packed text for the whole board, in `CopperPourFillsZ`.
//!
//! The specification does not name the element. Our boards `06-pour` and `12-layers` show it: the
//! text is Base64 (RFC 4648) of a deflate stream (RFC 1951) of plain text, and every number in it
//! is in the Gerber file that DipTrace exported (plan.md, "The copper of a pour").

use board_model::Point;

/// The most text the packed form may hold.
const MAX_TEXT: usize = 256 * 1024 * 1024;
/// The most points of all lines.
const MAX_POINTS: usize = 4_000_000;

/// What DipTrace draws for one pour, in the file's units.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Fill {
    /// The lines that fill the area, drawn with the pour's own pen.
    pub lines: Vec<(Point, Point)>,
    /// The edges, drawn with the same pen.
    pub edges: Vec<Vec<Point>>,
    /// The spokes to pads, each with a pen of its own.
    pub spokes: Vec<(Point, Point, f64)>,
}

/// The value of a Base64 letter.
fn six_bits(letter: u8) -> Option<u32> {
    Some(u32::from(match letter {
        b'A'..=b'Z' => letter.wrapping_sub(b'A'),
        b'a'..=b'z' => letter.wrapping_sub(b'a').wrapping_add(26),
        b'0'..=b'9' => letter.wrapping_sub(b'0').wrapping_add(52),
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0u32);
    let letters = text.bytes().filter(|b| !b.is_ascii_whitespace());
    for letter in letters.take_while(|b| *b != b'=') {
        bits = (bits << 6) | six_bits(letter)?;
        held = held.wrapping_add(6);
        if held >= 8 {
            held = held.wrapping_sub(8);
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
            bits &= (1 << held) - 1;
        }
    }
    Some(out)
}

/// The fills by the position of their pour in the file. `None` when the text is not what our
/// boards show.
pub(crate) fn unpack(packed: &str, pours: usize) -> Option<Vec<Fill>> {
    let bytes = base64(packed)?;
    let text = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, MAX_TEXT).ok()?;
    parse(std::str::from_utf8(&text).ok()?, pours)
}

fn parse(text: &str, pours: usize) -> Option<Vec<Fill>> {
    let mut fills: Vec<Fill> = Vec::new();
    fills.resize_with(pours, Fill::default);
    let mut at = None;
    let mut left = MAX_POINTS;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        let Some(kind) = words.next() else { continue };
        if kind == "F" {
            at = Some(words.next()?.parse::<usize>().ok()?);
            continue;
        }
        let fill = fills.get_mut(at?)?;
        // The edges name their island first; the lines and spokes name it after each one.
        if kind == "P" {
            words.next()?;
        }
        let count: usize = words.next()?.parse().ok()?;
        left = left.checked_sub(count)?;
        let numbers: Vec<f64> = words
            .map(|w| w.parse().ok().filter(|v: &f64| v.is_finite()))
            .collect::<Option<_>>()?;
        let each = match kind {
            "L" => 5,
            "P" => 2,
            "S" => 6,
            _ => return None,
        };
        if numbers.len() != count.checked_mul(each)? {
            return None;
        }
        let point = |x: &f64, y: &f64| Point { x: *x, y: *y };
        if kind == "P" {
            let points = numbers.chunks_exact(2).filter_map(|n| match n {
                [x, y] => Some(point(x, y)),
                _ => None,
            });
            fill.edges.push(points.collect());
            continue;
        }
        for piece in numbers.chunks_exact(each) {
            match piece {
                [x1, y1, x2, y2, _] => fill.lines.push((point(x1, y1), point(x2, y2))),
                [x1, y1, x2, y2, width, _] => {
                    fill.spokes.push((point(x1, y1), point(x2, y2), *width));
                }
                _ => return None,
            }
        }
    }
    Some(fills)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    #[test]
    fn base64_is_the_one_of_rfc_4648() {
        for (text, bytes) in [
            ("", ""),
            ("Zg==", "f"),
            ("Zm8=", "fo"),
            ("Zm9v", "foo"),
            ("Zm9v\r\nYmFy", "foobar"),
        ] {
            assert_eq!(base64(text).unwrap(), bytes.as_bytes());
        }
        assert_eq!(base64("Zm9*"), None);
    }

    #[test]
    fn a_fill_that_does_not_add_up_is_none() {
        let good = "F 1\nL 1 0 0 1 0 0\nP 0 2 0 0 1 1\nS 1 0 0 0 1 0.4 0\n";
        let fills = parse(good, 2).unwrap();
        assert_eq!(fills[0], Fill::default());
        assert_eq!((fills[1].lines.len(), fills[1].edges[0].len()), (1, 2));
        assert_eq!(fills[1].spokes[0].2, 0.4);
        for bad in [
            "F 2\nL 0\n",
            "L 0\n",
            "F 0\nL 2 0 0 1 0 0\n",
            "F 0\nQ 1 0\n",
            "F 0\nP 0 1 NaN 0\n",
            "F 0\nP 0 18446744073709551615 0 0\n",
        ] {
            assert_eq!(parse(bad, 2), None, "{bad}");
        }
        assert_eq!(unpack("AAAA", 1), None);
    }
}
