//! Barcode geometry measured from our CC0 KiCad 10.0.8 probe and its STEP export.
use board_model::Contour;
use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};

use crate::{geom::Frame, outline, sexpr::Node};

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

pub(crate) fn read(node: &Node, mirrored: bool) -> Result<Barcode, &'static str> {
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
    let segments = QrSegment::make_segments(text);
    let qr =
        QrCode::encode_segments_advanced(&segments, ecc, Version::MIN, Version::MAX, None, false)
            .map_err(|_| "barcode(s) whose text cannot fit in a QR symbol")?;
    let size = qr.size();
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

#[cfg(test)]
mod tests {
    use super::*;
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
