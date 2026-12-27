//! Barcode geometry measured from our CC0 KiCad 10.0.8 probe and its STEP export.
use board_model::Contour;
use qrcodegen::{Mask, QrCode, QrCodeEcc, QrSegment, Version};

use crate::{geom::Frame, outline, sexpr::Node};

/// The most work for the barcodes of one board. Finding the shortest code for a text costs the
/// square of its length, and a symbol costs its squares.
const MAX_WORK: u64 = 200_000_000;
/// The most squares of all barcodes of one board: each dark one is kept as an area of its own. A
/// label of 20 characters has 441, the largest symbol 31,329.
const MAX_SQUARES: u64 = 100_000;
/// The work for one square of a symbol: it is tried with eight masks, and half of them become an
/// area each.
const SQUARE_WORK: u64 = 40;

/// Why a barcode past the budget is left out. It is not kept for a KiCad file either: read back
/// without the barcodes that are drawn by then, it would fit the budget and be drawn.
pub(crate) const OVER_BUDGET: &str =
    "barcode(s) omitted: the board's barcodes take more work than we allow";

/// What the barcodes of one board may still cost.
pub(crate) struct Budget {
    work: u64,
    squares: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            work: MAX_WORK,
            squares: MAX_SQUARES,
        }
    }
}

/// Takes `cost` from what is left.
fn spend(left: &mut u64, cost: u64) -> Result<(), &'static str> {
    *left = left.checked_sub(cost).ok_or(OVER_BUDGET)?;
    Ok(())
}

pub(crate) struct Barcode {
    pub frame: Frame,
    pub width: f64,
    pub knockout: bool,
    pub angle: f64,
    pub height: f64,
    pub text_height: f64,
    pub text: String,
    pub show_text: bool,
    pub modules: Vec<Contour>,
}

/// `budget` is what the barcodes read before it have left.
pub(crate) fn read(
    node: &Node,
    mirrored: bool,
    budget: &mut Budget,
) -> Result<Barcode, &'static str> {
    if node.child("type").and_then(|n| n.str_at(0)) != Some("qr") {
        return Err("barcode(s) of an unsupported kind");
    }
    let at = node.child("at").ok_or("barcode(s) without a position")?;
    let (x, y) = at.pair().ok_or("barcode(s) with unreadable position")?;
    let angle = at.num(2).ok_or("barcode(s) with unreadable rotation")?;
    let frame = Frame::new(x, y, angle);
    let (width, height) = node
        .child("size")
        .and_then(Node::pair)
        .filter(|(w, h)| {
            *w > 0.0 && *h > 0.0 && *w <= crate::sexpr::MAX_SIZE && *h <= crate::sexpr::MAX_SIZE
        })
        .ok_or("barcode(s) with unreadable size")?;
    if (width - height).abs() > 1e-6 {
        return Err("non-square QR barcode(s)");
    }
    let text = node
        .child("text")
        .and_then(|n| n.str_at(0))
        .filter(|s| !s.is_empty() && s.len() <= 4096)
        .ok_or("barcode(s) with empty or oversized text")?;
    let ecc = match node.child("ecc_level").and_then(|n| n.str_at(0)) {
        Some("L") => QrCodeEcc::Low,
        Some("M") => QrCodeEcc::Medium,
        Some("Q") => QrCodeEcc::Quartile,
        Some("H") => QrCodeEcc::High,
        _ => return Err("barcode(s) with unreadable error correction"),
    };
    let text_height = node
        .child("text_height")
        .and_then(|n| n.num(0))
        .filter(|v| *v > 0.0 && *v <= crate::sexpr::MAX_SIZE)
        .ok_or("barcode(s) with unreadable caption size")?;
    let length = text.len() as u64;
    spend(&mut budget.work, length.saturating_mul(length))?;
    let qr = encode(text, ecc)?;
    let size = qr.size();
    let side = u64::from(size.unsigned_abs());
    let squares = side.saturating_mul(side);
    spend(&mut budget.work, squares.saturating_mul(SQUARE_WORK))?;
    spend(&mut budget.squares, squares)?;
    let point = |x: f64, y: f64| frame.point(if mirrored { -x } else { x }, y);
    let mut modules = Vec::new();
    for row in 0..size {
        for col in 0..size {
            if qr.get_module(col, row) {
                let left = -width / 2.0 + f64::from(col) * width / f64::from(size);
                let top = -height / 2.0 + f64::from(row) * height / f64::from(size);
                let right = left + width / f64::from(size);
                let bottom = top + height / f64::from(size);
                modules.push(outline::polygon(&[
                    point(left, top),
                    point(right, top),
                    point(right, bottom),
                    point(left, bottom),
                ]));
            }
        }
    }
    Ok(Barcode {
        frame,
        width,
        knockout: node.is_yes("knockout"),
        angle,
        height,
        text_height,
        text: text.into(),
        show_text: !node.is_yes("hide"),
        modules,
    })
}

// Our independent polygon probes distinguish segmentation from mask selection.
// Versions 1..9, 10..26, and 27..40 have different character-count widths.
fn encode(text: &str, ecc: QrCodeEcc) -> Result<QrCode, &'static str> {
    for (min, max, widths) in [
        (1, 9, [10, 9, 8]),
        (10, 26, [12, 11, 16]),
        (27, 40, [14, 13, 16]),
    ] {
        let segments = segments(text, widths)?;
        if let Ok(qr) = QrCode::encode_segments_advanced(
            &segments,
            ecc,
            Version::new(min),
            Version::new(max),
            Some(Mask::new(0)),
            false,
        ) {
            let version = qr.version();
            let mut best = qr;
            let mut penalty = mask_penalty(&best);
            for mask in 1..8 {
                let candidate = QrCode::encode_segments_advanced(
                    &segments,
                    ecc,
                    version,
                    version,
                    Some(Mask::new(mask)),
                    false,
                )
                .map_err(|_| "barcode(s) whose text cannot fit in a QR symbol")?;
                let score = mask_penalty(&candidate);
                if score < penalty {
                    best = candidate;
                    penalty = score;
                }
            }
            return Ok(best);
        }
    }
    Err("barcode(s) whose text cannot fit in a QR symbol")
}

fn segments(text: &str, widths: [usize; 3]) -> Result<Vec<QrSegment>, &'static str> {
    // At most 4096 input bytes; costs and traversal are bounded by that limit.
    let bytes = text.as_bytes();
    let mut paths = vec![(usize::MAX, 0, 4); bytes.len() + 1];
    if let Some(first) = paths.first_mut() {
        first.0 = 0;
    }
    let mut numeric_start = 0;
    let mut alpha_start = 0;
    for end in 1..=bytes.len() {
        let byte = bytes.get(end - 1).ok_or("unreadable QR segment")?;
        if !byte.is_ascii_digit() {
            numeric_start = end;
        }
        if !b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:".contains(byte) {
            alpha_start = end;
        }
        let mut best = (usize::MAX, 0, 4);
        for start in 0..end {
            let prior = paths.get(start).ok_or("unreadable QR segment")?.0;
            let len = end - start;
            for (mode, width) in [4, 2, 1].into_iter().zip(widths.into_iter().rev()) {
                let cost = match mode {
                    1 if start >= numeric_start => (len * 10).div_ceil(3),
                    2 if start >= alpha_start => (len * 11).div_ceil(2),
                    4 => len * 8,
                    _ => continue,
                };
                if len >= (1 << width) {
                    continue;
                }
                let total = prior.saturating_add(4 + width + cost);
                if total < best.0 || (total == best.0 && mode == 1 && best.2 != 1) {
                    best = (total, start, mode);
                }
            }
        }
        *paths.get_mut(end).ok_or("unreadable QR segment")? = best;
    }
    let mut result = Vec::new();
    let mut end = bytes.len();
    while end > 0 {
        let &(_, start, mode) = paths.get(end).ok_or("unreadable QR segment")?;
        if start >= end {
            return Err("unreadable QR segment");
        }
        let part = bytes.get(start..end).ok_or("unreadable QR segment")?;
        let segment = match mode {
            1 => QrSegment::make_numeric(
                std::str::from_utf8(part).map_err(|_| "unreadable QR segment")?,
            ),
            2 => QrSegment::make_alphanumeric(
                std::str::from_utf8(part).map_err(|_| "unreadable QR segment")?,
            ),
            _ => QrSegment::make_bytes(part),
        };
        result.push(segment);
        end = start;
    }
    result.reverse();
    Ok(result)
}

fn mask_penalty(qr: &QrCode) -> i32 {
    let n = qr.size();
    let mut score = 0;
    let mut dark = 0;
    for y in 0..n {
        for x in 0..n {
            let c = qr.get_module(x, y);
            dark += i32::from(c);
            if x + 1 < n
                && y + 1 < n
                && c == qr.get_module(x + 1, y)
                && c == qr.get_module(x, y + 1)
                && c == qr.get_module(x + 1, y + 1)
            {
                score += 3;
            }
        }
    }
    for transpose in [false, true] {
        for a in 0..n {
            let cell = |b| {
                if transpose {
                    qr.get_module(a, b)
                } else {
                    qr.get_module(b, a)
                }
            };
            let mut run = 0;
            let mut last = false;
            for b in 0..n {
                let c = cell(b);
                if c == last {
                    run += 1;
                } else {
                    if run >= 5 {
                        score += run - 2;
                    }
                    run = 1;
                    last = c;
                }
                // A unit-width 1:1:3:1:1 pattern counts once when either side
                // has four white cells. Cells beyond the symbol are white.
                if b + 7 <= n
                    && (0..7).all(|i| cell(b + i) == matches!(i, 0 | 2 | 3 | 4 | 6))
                    && ((1..=4).all(|i| !cell(b - i)) || (7..11).all(|i| !cell(b + i)))
                {
                    score += 40;
                }
            }
            if run >= 5 {
                score += run - 2;
            }
        }
    }
    score + (dark * 20 - n * n * 10).abs() / (n * n) * 10
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoded_probe_metadata_separates_segments_version_ecc_and_mask() {
        let samples: serde_json::Value =
            serde_json::from_str(include_str!("../tests/boards/k10-qr-encoder.matrices.json"))
                .unwrap();
        for sample in samples.as_array().unwrap() {
            let ecc = match sample["ecc"].as_str().unwrap() {
                "L" => QrCodeEcc::Low,
                "M" => QrCodeEcc::Medium,
                "Q" => QrCodeEcc::Quartile,
                _ => QrCodeEcc::High,
            };
            let text = sample["text"].as_str().unwrap();
            let qr = encode(text, ecc).unwrap();
            assert_eq!(
                u64::from(qr.version().value()),
                sample["version"].as_u64().unwrap()
            );
            assert_eq!(qr.error_correction_level(), ecc);
            assert_eq!(
                u64::from(qr.mask().value()),
                sample["mask"].as_u64().unwrap()
            );
            let measured: Vec<_> = sample["segments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    let text = s[1].as_str().unwrap();
                    match s[0].as_u64().unwrap() {
                        1 => QrSegment::make_numeric(text),
                        2 => QrSegment::make_alphanumeric(text),
                        _ => QrSegment::make_bytes(text.as_bytes()),
                    }
                })
                .collect();
            assert!(segments(text, [10, 9, 8]).unwrap() == measured, "{text}");
        }
    }

    #[test]
    fn long_barcodes_stop_at_the_work_limit_and_short_ones_do_not() {
        let node = |text: &str| {
            let text = format!(
                "(barcode (type qr) (at 1 1 0) (size 5 5) (text \"{text}\") (ecc_level L)
                 (text_height 1))"
            );
            crate::sexpr::parse(&text).unwrap()
        };
        let mut left = Budget::default();
        // Too long for any symbol, which only the search shows.
        let long = node(&"a".repeat(4_000));
        assert_eq!(
            read(&long, false, &mut left).err(),
            Some("barcode(s) whose text cannot fit in a QR symbol")
        );
        assert_eq!(left.work, MAX_WORK - 16_000_000);
        left.work = 15_999_999;
        assert!(read(&long, false, &mut left)
            .err()
            .is_some_and(|e| e.contains("omitted")));
        // A label of 20 characters still fits in what is left, and a board full of them would.
        assert!(read(&node("ABC-0123456789-XYZ-1"), false, &mut left).is_ok());
        assert!((15_999_999 - left.work) * 5_000 < MAX_WORK);
        assert_eq!(left.squares, MAX_SQUARES - 441);
        // The squares of the largest symbols run out long before the work does.
        let mut left = Budget::default();
        let largest = node(&"A".repeat(4_080));
        let read = (0..10)
            .filter(|_| read(&largest, false, &mut left).is_ok())
            .count();
        assert_eq!(read, 3);
        assert!(left.work > 0);
    }

    #[test]
    fn automatic_mask_and_ecc_match_the_independent_step_sample() {
        let qr = QrCode::encode_segments_advanced(
            &QrSegment::make_segments("CC0"),
            QrCodeEcc::Low,
            Version::MIN,
            Version::MAX,
            None,
            false,
        )
        .unwrap();
        assert_eq!(qr.size(), 21);
        assert_eq!(qr.error_correction_level(), QrCodeEcc::Low);
        assert_eq!(qr.mask().value(), 0);
        for (y, row) in include_str!("../tests/boards/k10-dims-tables.qr.txt")
            .lines()
            .enumerate()
        {
            for (x, bit) in row.bytes().enumerate() {
                assert_eq!(qr.get_module(x as i32, y as i32), bit == b'1', "{x},{y}");
            }
        }
    }
}
