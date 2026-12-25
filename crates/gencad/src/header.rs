//! `$HEADER`: the version, the program that wrote the file, the unit, and the origin.
use crate::{
    bad,
    text::{Line, Tally},
};
use board_model::{Point, ReadError};

/// Millimeters in an inch, the only unit our exports show.
const MM_PER_INCH: f64 = 25.4;

/// What the header says, with the conversions that the other sections need.
#[derive(Default)]
pub(crate) struct Header {
    /// The version after `GENCAD`.
    version: Option<String>,
    /// Millimeters in one unit of the file.
    scale: Option<f64>,
    /// `ORIGIN`, in the unit of the file.
    origin: Point,
    /// `DRAWING`: the name of the design file.
    pub(crate) drawing: String,
    /// `USER` begins with "KiCad", as in every export of ours. Some meanings are measured from
    /// KiCad's exports only, and are used for its files only.
    pub(crate) kicad: bool,
}

impl Header {
    pub(crate) fn record(&mut self, line: &Line, tally: &mut Tally) -> Result<(), ReadError> {
        match line.keyword() {
            "GENCAD" => self.version = Some(line.word(0)?.to_string()),
            "USER" => self.kicad = line.word(0)?.starts_with("KiCad"),
            "DRAWING" => self.drawing = line.word(0)?.to_string(),
            // KiCad 10.0.9 writes `UNITS INCH` for each of our boards, and the sizes of
            // `tests/boards` are those of the boards when a unit is 25.4 mm. We know no other word,
            // and no meaning of a number after it.
            "UNITS" => match (line.word(0)?, line.get(1)) {
                ("INCH", None) => self.scale = Some(MM_PER_INCH),
                _ => {
                    return Err(ReadError::NotYet(format!(
                        "a GenCAD file in units other than INCH (line {})",
                        line.number
                    )))
                }
            },
            "ORIGIN" => {
                self.origin = Point {
                    x: line.number(0)?,
                    y: line.number(1)?,
                }
            }
            // Bookkeeping: `REVISION " "`, but `"C1 "` for the one board of ours that has a
            // revision (`k10-all-features`), and `INTERTRACK 0` in every export of ours.
            "REVISION" if line.get(0).is_none_or(|r| r.trim().is_empty()) => {}
            "INTERTRACK" if line.get(0) == Some("0") => {}
            other => tally.unread(other, "HEADER"),
        }
        Ok(())
    }

    /// Refuses a file whose version or unit we do not know.
    pub(crate) fn check(&self) -> Result<(), ReadError> {
        match self.version.as_deref() {
            Some("1.4") => {}
            Some(_) => return Err(ReadError::NotYet("a GenCAD version other than 1.4".into())),
            None => return Err(bad("the header has no GENCAD line")),
        }
        self.scale().map(|_| ())
    }

    fn scale(&self) -> Result<f64, ReadError> {
        self.scale
            .ok_or_else(|| bad("no UNITS line before the first size"))
    }

    /// The word at `i` as a length in millimeters, or as a coordinate of a pad or a part's own
    /// frame, which `ORIGIN` does not move.
    pub(crate) fn length(&self, line: &Line, i: usize) -> Result<f64, ReadError> {
        Ok(line.number(i)? * self.scale()?)
    }

    /// The words at `i` and after it as a point of a pad's or a part's own frame.
    pub(crate) fn local(&self, line: &Line, i: usize) -> Result<Point, ReadError> {
        Ok(Point {
            x: self.length(line, i)?,
            y: self.length(line, i.saturating_add(1))?,
        })
    }

    /// The words at `i` and after it as a point of the board, in millimeters with Y up.
    ///
    /// `ORIGIN` is subtracted. Proof: `gencad-origin.stored.cad` and `gencad-origin.cad` are one
    /// board exported with KiCad's options for the drill origin and without them. The first has
    /// `ORIGIN -4.33… 4.92…` (page point (110, 125) mm) and coordinates counted from that point.
    pub(crate) fn place(&self, line: &Line, i: usize) -> Result<Point, ReadError> {
        let scale = self.scale()?;
        Ok(Point {
            x: (line.number(i)? - self.origin.x) * scale,
            y: (line.number(i.saturating_add(1))? - self.origin.y) * scale,
        })
    }

    /// The name of the design file without its folder and KiCad's ending.
    pub(crate) fn board_name(&self) -> &str {
        let name = self.drawing.rsplit(['/', '\\']).next().unwrap_or_default();
        name.strip_suffix(".kicad_pcb").unwrap_or(name)
    }
}
