//! The colors a person asks for on the command line: `--mask-color`, `--silk-color`, and
//! `--finish`. They win over what the board file says, and a note names each of them.
//! `read` also accepts `--part-text`, our choice of printed Eagle part layers.

use board_model::{Color, Note, ReadOutcome, Severity, SurfaceFinish};

/// The color names of the solder mask and silkscreen: the name, its color, how much of the copper
/// below a mask of this color hides, and whether KiCad 10 has the name for a mask.
///
/// The colors are our own picks for how such a board looks in daylight. No standard fixes them.
const NAMES: [(&str, [u8; 3], f64, bool); 8] = [
    ("green", [0x1f, 0x5f, 0x3a], 0.75, true),
    ("black", [0x14, 0x14, 0x16], 0.94, true),
    ("matte black", [0x1d, 0x1d, 0x1f], 0.96, false),
    ("blue", [0x12, 0x3f, 0x8c], 0.8, true),
    ("red", [0xa8, 0x1c, 0x1c], 0.8, true),
    ("purple", [0x4b, 0x1f, 0x6f], 0.85, true),
    ("white", [0xf0, 0xf0, 0xec], 0.92, true),
    ("yellow", [0xd9, 0xb0, 0x10], 0.85, true),
];

/// How much of the copper below a mask hides whose color is given by its numbers.
const HIDES: f64 = 0.85;

/// The finishes: the word, the process that sets the look of the pads, and KiCad's name for it.
const FINISHES: [(&str, &str, &str); 3] = [
    ("gold", "ENIG", "ENIG"),
    ("tin", "HASL", "HAL lead-free"),
    ("copper", "OSP", "OSP"),
];

/// One color as it was asked for.
#[derive(Clone, Debug, PartialEq)]
struct Chosen {
    /// A name from [`NAMES`], or `#rrggbb`.
    word: String,
    color: Color,
    /// KiCad's own name for the color of a solder mask.
    known: bool,
}

/// What was asked for. Empty: the board keeps its own look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    mask: Option<Chosen>,
    silk: Option<Chosen>,
    finish: Option<(&'static str, &'static str, &'static str)>,
    pub(crate) silk_from: Option<&'static str>,
    pub(crate) part_text: Option<&'static str>,
}

/// Choices advertised for `read --silk-from`. Absence means `auto`.
pub const SILK_FROM: [&str; 4] = ["auto", "drawing", "made", "both"];

/// Choices advertised for `read --part-text`. Absence means `names`.
pub const PART_TEXT: [&str; 3] = ["all", "names", "none"];

fn list(names: impl Iterator<Item = &'static str>) -> String {
    let names: Vec<&str> = names.collect();
    board_model::english_list(&names, board_model::Conjunction::Or)
}

/// The names that `--mask-color` and `--silk-color` take, beside `#rrggbb`.
pub fn color_names() -> Vec<&'static str> {
    NAMES.iter().map(|(name, ..)| *name).collect()
}

/// The words that `--finish` takes.
pub fn finish_names() -> Vec<&'static str> {
    FINISHES.iter().map(|(name, ..)| *name).collect()
}

fn color(flag: &str, value: Option<&str>) -> Result<Chosen, String> {
    let wanted = || {
        format!(
            "{flag} needs a color: {}, or its numbers as #rrggbb",
            color_names().join(", ")
        )
    };
    let value = value.ok_or_else(wanted)?.trim().to_ascii_lowercase();
    // `matte-black` needs no quotes in a shell.
    let name = value.replace(['-', '_'], " ");
    if let Some((word, [r, g, b], opacity, known)) = NAMES.iter().find(|n| n.0 == name) {
        return Ok(Chosen {
            word: (*word).to_string(),
            color: Color {
                r: *r,
                g: *g,
                b: *b,
                opacity: Some(*opacity),
            },
            known: *known,
        });
    }
    let digits = value.strip_prefix('#').filter(|d| d.len() == 6);
    let number = digits
        .filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|d| u32::from_str_radix(d, 16).ok())
        .ok_or_else(|| {
            let short: String = value.chars().take(40).collect();
            format!("{flag} does not know {short:?}. {}", wanted())
        })?;
    let [_, r, g, b] = number.to_be_bytes();
    Ok(Chosen {
        word: value,
        color: Color {
            r,
            g,
            b,
            opacity: Some(HIDES),
        },
        known: false,
    })
}

impl Look {
    /// Takes the value of one option. `Ok(false)` when `flag` is none of ours; the caller has then
    /// not lost a word, because `next` is not called.
    pub fn option<'a>(
        &mut self,
        flag: &str,
        next: impl FnOnce() -> Option<&'a str>,
    ) -> Result<bool, String> {
        match flag {
            "--silk-from" => {
                let value = next();
                self.silk_from = Some(
                    SILK_FROM
                        .iter()
                        .copied()
                        .find(|name| Some(*name) == value)
                        .ok_or("--silk-from needs auto, drawing, made, or both")?,
                );
            }
            "--part-text" => {
                let value = next();
                self.part_text = Some(
                    PART_TEXT
                        .iter()
                        .copied()
                        .find(|name| Some(*name) == value)
                        .ok_or("--part-text needs all, names, or none")?,
                );
            }
            "--mask-color" => self.mask = Some(color(flag, next())?),
            "--silk-color" => self.silk = Some(color(flag, next())?),
            "--finish" => {
                let value = next().map(str::to_ascii_lowercase);
                let found = FINISHES.iter().find(|f| Some(f.0) == value.as_deref());
                self.finish = Some(*found.ok_or_else(|| {
                    format!("--finish needs {}", list(FINISHES.iter().map(|f| f.0)))
                })?);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Puts the look on a board, on both sides, and says so.
    pub fn apply(&self, outcome: &mut ReadOutcome) {
        let look = &mut outcome.board.appearance;
        let mut said = Vec::new();
        if let Some(mask) = &self.mask {
            look.top_solder_mask = Some(mask.color);
            look.bottom_solder_mask = Some(mask.color);
            // The file's own view of the mask over copper has the old color.
            look.top_mask_over_copper = None;
            look.bottom_mask_over_copper = None;
            look.top_mask_over_pour = None;
            look.bottom_mask_over_pour = None;
            look.matte_mask = mask.word.starts_with("matte");
            let word = Some(mask.file_word(mask.known));
            look.color_words.top_solder_mask.clone_from(&word);
            look.color_words.bottom_solder_mask = word;
            let [top, bottom, ..] = &mut look.color_words.names_only;
            (*top, *bottom) = (mask.known, mask.known);
            said.push(format!("the solder mask is {}", mask.word));
        }
        if let Some(silk) = &self.silk {
            // The ink hides what is below it.
            let ink = Color {
                opacity: None,
                ..silk.color
            };
            look.top_silkscreen = Some(ink);
            look.bottom_silkscreen = Some(ink);
            // KiCad has no purple silkscreen.
            let known = silk.known && silk.word != "purple";
            let word = Some(silk.file_word(known));
            look.color_words.top_silkscreen.clone_from(&word);
            look.color_words.bottom_silkscreen = word;
            let [.., top, bottom] = &mut look.color_words.names_only;
            (*top, *bottom) = (known, known);
            said.push(format!("the silkscreen is {}", silk.word));
        }
        if self.mask.is_some() && self.silk.is_some() {
            // No color of the program's 3D view is left.
            look.view_colors = false;
        }
        if let Some((word, process, name)) = self.finish {
            let finish = SurfaceFinish {
                process: process.into(),
                material: name.into(),
                color: None,
                thickness: None,
            };
            look.top_finish = Some(finish.clone());
            look.bottom_finish = Some(finish);
            look.finish_names = [Some(name.to_string()), Some(name.to_string())];
            for sheet in &mut outcome.board.strata {
                sheet.finish = None;
            }
            said.push(format!("the finish of the pads is {word}"));
        }
        if !said.is_empty() {
            let said: Vec<&str> = said.iter().map(String::as_str).collect();
            outcome.notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "Look given by the user, whatever the file says: {}",
                    board_model::english_list(&said, board_model::Conjunction::And)
                ),
            });
        }
    }
}

impl Chosen {
    /// The word for the new file: a name that KiCad has, as KiCad writes it, or the numbers.
    fn file_word(&self, known: bool) -> String {
        if !known {
            let Color { r, g, b, .. } = self.color;
            return format!("#{r:02X}{g:02X}{b:02X}");
        }
        let mut letters = self.word.chars();
        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(words: &[&str]) -> Result<Look, String> {
        let mut look = Look::default();
        let mut rest = words.iter().copied();
        while let Some(flag) = rest.next() {
            assert!(look.option(flag, || rest.next())?, "{flag}");
        }
        Ok(look)
    }

    #[test]
    fn part_text_accepts_only_the_advertised_choices() {
        assert_eq!(Look::default().part_text, None);
        for word in PART_TEXT {
            assert_eq!(look(&["--part-text", word]).unwrap().part_text, Some(word));
        }
        for words in [vec!["--part-text"], vec!["--part-text", "values"]] {
            assert_eq!(
                look(&words).unwrap_err(),
                "--part-text needs all, names, or none"
            );
        }
    }

    #[test]
    fn a_name_or_numbers_give_a_color() {
        let black = look(&["--mask-color", "Black"]).unwrap().mask.unwrap();
        assert_eq!((black.word.as_str(), black.known), ("black", true));
        for matte in ["matte black", "matte-black", "MATTE_BLACK"] {
            let found = look(&["--mask-color", matte]).unwrap().mask.unwrap();
            assert_eq!(found.word, "matte black");
        }
        let numbers = look(&["--silk-color", "#10aBff"]).unwrap().silk.unwrap();
        assert_eq!(numbers.word, "#10abff");
        assert_eq!(
            (numbers.color.r, numbers.color.g, numbers.color.b),
            (0x10, 0xab, 0xff)
        );
    }

    #[test]
    fn anything_else_is_refused_with_the_choices() {
        for bad in [
            "", "teal", "#12345", "#1234567", "#12345g", "101010", "#é1234",
        ] {
            let error = look(&["--mask-color", bad]).unwrap_err();
            assert!(error.contains("matte black"), "{bad}: {error}");
            assert!(error.contains("#rrggbb"), "{bad}: {error}");
        }
        assert!(look(&["--mask-color"]).is_err());
        let error = look(&["--finish", "chrome"]).unwrap_err();
        assert_eq!(error, "--finish needs gold, tin, or copper");
        let mut none = Look::default();
        assert_eq!(none.option("--mask", || panic!("not ours")), Ok(false));
    }

    #[test]
    fn a_look_wins_over_the_file_and_is_said() {
        let green = Color {
            r: 0,
            g: 255,
            b: 0,
            opacity: None,
        };
        let mut outcome = ReadOutcome::default();
        outcome.board.appearance.top_solder_mask = Some(green);
        outcome.board.appearance.top_mask_over_copper = Some(green);
        outcome.board.appearance.top_silkscreen = Some(green);
        let before = outcome.clone();
        Look::default().apply(&mut outcome);
        assert_eq!(outcome.board, before.board);
        assert!(outcome.notes.is_empty());

        look(&["--mask-color", "matte-black", "--finish", "tin"])
            .unwrap()
            .apply(&mut outcome);
        let seen = &outcome.board.appearance;
        assert_eq!(seen.top_solder_mask, seen.bottom_solder_mask);
        assert_eq!(seen.top_solder_mask.unwrap().r, 0x1d);
        assert!(seen.matte_mask);
        assert_eq!(seen.top_mask_over_copper, None);
        assert_eq!(seen.top_silkscreen, Some(green));
        assert_eq!(seen.color_words.top_solder_mask.as_deref(), Some("#1D1D1F"));
        assert_eq!(seen.top_finish.as_ref().unwrap().process, "HASL");
        assert_eq!(outcome.notes.len(), 1);
        assert_eq!(
            outcome.notes[0].message,
            "Look given by the user, whatever the file says: the solder mask is matte black and \
             the finish of the pads is tin"
        );
    }

    #[test]
    fn a_name_that_kicad_has_goes_into_the_file_as_kicad_writes_it() {
        let mut outcome = ReadOutcome::default();
        look(&["--mask-color", "purple", "--silk-color", "purple"])
            .unwrap()
            .apply(&mut outcome);
        let words = &outcome.board.appearance.color_words;
        assert_eq!(words.top_solder_mask.as_deref(), Some("Purple"));
        assert_eq!(words.top_silkscreen.as_deref(), Some("#4B1F6F"));
        assert_eq!(words.names_only, [true, true, false, false]);
    }
}
