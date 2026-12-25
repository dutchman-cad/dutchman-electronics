//! Stack-up appearance from our own boards; observed colors are in docs/kicad-colors.md.
use board_model::{Appearance, Color, ColorWords, Note, Severity, SurfaceFinish};

use crate::sexpr::Node;

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color {
        r,
        g,
        b,
        opacity: None,
    }
}

/// KiCad treats a custom channel as linear light: it scales it (0.8 for the solder mask, 1 for
/// silkscreen) and writes the sRGB encoding. Fits all 60 sweep colors in docs/kicad-colors.md
/// to the last digit.
fn kicad_channel(v: u8, scale: f64) -> u8 {
    let x = f64::from(v) / 255.0 * scale;
    let s = if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn custom(value: &str, scale: f64) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |start, end| u8::from_str_radix(hex.get(start..end)?, 16).ok();
    Some(Color {
        r: kicad_channel(byte(0, 2)?, scale),
        g: kicad_channel(byte(2, 4)?, scale),
        b: kicad_channel(byte(4, 6)?, scale),
        opacity: if hex.len() == 8 {
            Some(f64::from(byte(6, 8)?) / 255.0)
        } else {
            None
        },
    })
}

/// The color KiCad shows for one of its own color names.
fn named(value: &str, mask: bool) -> Option<[u8; 3]> {
    let key = value.to_ascii_lowercase();
    if mask {
        match key.as_str() {
            "green" => Some([0x47, 0x6f, 0x5e]),
            "red" => Some([0xc6, 0x45, 0x49]),
            "blue" => Some([0x12, 0x77, 0xbd]),
            "black" => Some([0x34; 3]),
            "white" => Some([0xe3; 3]),
            "purple" => Some([0x59, 0x12, 0x71]),
            "yellow" => Some([0xcd, 0xcd, 0]),
            _ => None,
        }
    } else {
        match key.as_str() {
            "white" => Some([0xfb; 3]),
            "black" => Some([0x3b; 3]),
            "yellow" => Some([0xe2, 0xe3, 0]),
            "red" => Some([0xdb, 0x4d, 0x51]),
            "green" => Some([0x4f, 0x7c, 0x69]),
            "blue" => Some([0x16, 0x84, 0xd1]),
            _ => None,
        }
    }
}

/// Whether a word gives no color that KiCad knows.
fn unknown(word: &str, mask: bool) -> bool {
    custom(word, 1.0).is_none() && named(word, mask).is_none()
}

fn color(value: Option<&str>, mask: bool, notes: &mut Vec<Note>) -> Color {
    let fallback = if mask { [0x50, 0x7c, 0x69] } else { [255; 3] };
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return rgb(fallback);
    };
    if let Some(c) = custom(value, if mask { 0.8 } else { 1.0 }) {
        return c;
    }
    let named = named(value, mask);
    if named.is_none() {
        let kind = if mask { "solder mask" } else { "silkscreen" };
        notes.push(Note {
            severity: Severity::Info,
            message: format!("Unknown {kind} color \"{value}\"; we use the default color"),
        });
    }
    rgb(named.unwrap_or(fallback))
}

pub fn read(root: &Node, notes: &mut Vec<Note>) -> Appearance {
    let stackup = root.child("setup").and_then(|s| s.child("stackup"));
    let word = |name| {
        stackup
            .and_then(|s| s.children("layer").find(|l| l.str_at(0) == Some(name)))
            .and_then(|l| l.child("color"))
            .and_then(|c| c.str_at(0))
    };
    let layer_color = |name, mask, notes: &mut Vec<Note>| Some(color(word(name), mask, notes));
    let stated = |name| word(name).filter(|w| !w.is_empty()).map(str::to_string);
    let finish = stackup
        .and_then(|s| s.child("copper_finish"))
        .and_then(|f| f.str_at(0))
        .map(|name| {
            // Canonical process names let the existing package finish handling choose the look.
            let process = match name.to_ascii_lowercase().as_str() {
                "enig" | "enepig" | "immersion gold" | "hard gold" => "ENIG",
                "hal snpb" | "hal lead-free" | "immersion tin" | "immersion silver"
                | "immersion nickel" => "HASL",
                "osp" | "ht_osp" | "none" => "OSP",
                _ => {
                    notes.push(Note {
                        severity: Severity::Info,
                        message: format!(
                            "Unknown copper finish \"{name}\"; we draw the pads and plating gold"
                        ),
                    });
                    "ENIG"
                }
            };
            SurfaceFinish {
                process: process.into(),
                material: name.into(),
                color: None,
                thickness: None,
            }
        });
    Appearance {
        color_words: ColorWords {
            top_solder_mask: stated("F.Mask"),
            bottom_solder_mask: stated("B.Mask"),
            top_silkscreen: stated("F.SilkS"),
            bottom_silkscreen: stated("B.SilkS"),
            names_only: [
                ("F.Mask", true),
                ("B.Mask", true),
                ("F.SilkS", false),
                ("B.SilkS", false),
            ]
            .map(|(name, mask)| stated(name).is_some_and(|w| unknown(&w, mask))),
        },
        top_solder_mask: layer_color("F.Mask", true, notes),
        bottom_solder_mask: layer_color("B.Mask", true, notes),
        top_silkscreen: layer_color("F.SilkS", false, notes),
        bottom_silkscreen: layer_color("B.SilkS", false, notes),
        finish_names: [finish.as_ref(), finish.as_ref()].map(|f| f.map(|f| f.material.clone())),
        top_finish: finish.clone(),
        bottom_finish: finish,
        top_mask_over_copper: None,
        bottom_mask_over_copper: None,
        top_mask_over_pour: None,
        bottom_mask_over_pour: None,
        board_edge: None,
        line_styles: Default::default(),
        default_colors: true,
        view_colors: false,
        matte_mask: false,
    }
}
