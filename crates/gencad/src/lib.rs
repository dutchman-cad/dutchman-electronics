//! GenCAD 1.4 reader (`.cad`, plain text), a format that many layout programs export.
//!
//! What it knows of the format comes only from exports of our own CC0 boards, made with KiCad
//! 10.0.9 run as a program: the pairs in `tests/boards`, and the measurements in
//! `docs/gencad/format-notes.md`. What no export of ours shows stays unread, with a counted note.
mod geometry;
mod header;
mod layers;
mod nets;
mod outline;
mod pads;
mod parts;
mod text;
mod tracks;

use board_model::{
    Detection, InputFormat, LayerListing, ReadError, ReadOutcome, Severity, MAX_INPUT_BYTES,
};
use header::Header;
use layers::Layers;
use std::borrow::Cow;
use text::{each_record, Line, Tally};

/// The largest file, in bytes. The text is held once more as words while it is read.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// The most pieces of drawings looked at while they are joined into contours.
const MAX_JOIN_TESTS: usize = 50_000_000;

/// The most bytes of names that are copied to the copper and the parts.
const MAX_COPIED_BYTES: usize = 64 * 1024 * 1024;

/// The GenCAD 1.4 format.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gencad;

fn bad(why: impl Into<String>) -> ReadError {
    ReadError::Invalid(why.into())
}

/// A limit on work or on copies, spent while the work is done, so that a small file whose records
/// multiply each other is refused early.
struct Budget {
    left: usize,
    /// What to say when nothing is left.
    over: &'static str,
}

impl Budget {
    fn new(most: usize, over: &'static str) -> Self {
        Self { left: most, over }
    }

    fn spend(&mut self, n: usize) -> Result<(), ReadError> {
        self.left = self.left.checked_sub(n).ok_or_else(|| bad(self.over))?;
        Ok(())
    }

    /// A copy of a name, which spends its bytes.
    fn copy(&mut self, name: &str) -> Result<String, ReadError> {
        self.spend(name.len())?;
        Ok(name.to_string())
    }
}

impl InputFormat for Gencad {
    fn id(&self) -> &'static str {
        "gencad"
    }

    fn name(&self) -> &'static str {
        "GenCAD 1.4 (.cad)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["cad"]
    }

    /// Several programs name other files `.cad`, so the name alone never claims a file: its first
    /// lines do, `$HEADER` and then a `GENCAD` line in that section.
    fn detect(&self, head: &[u8], _: Option<&str>) -> Detection {
        const FIRST_LINES: usize = 32;
        const FIRST_BYTES: usize = 4096;
        let head = head.get(..head.len().min(FIRST_BYTES)).unwrap_or(head);
        let text = String::from_utf8_lossy(head);
        let mut lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(FIRST_LINES);
        let header = lines.next() == Some("$HEADER")
            && lines
                .take_while(|l| !l.starts_with('$'))
                .any(|l| l.split_whitespace().next() == Some("GENCAD"));
        if header {
            Detection::Yes
        } else {
            Detection::No
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read(bytes).map(|(out, _)| out)
    }

    fn lists_layers(&self) -> bool {
        true
    }

    fn layers(&self, bytes: &[u8]) -> Result<Vec<LayerListing>, ReadError> {
        read(bytes).map(|(_, layers)| layers)
    }
}

/// The records of a file, by section.
#[derive(Default)]
struct File {
    header: Header,
    outline: outline::Drawing,
    pads: pads::Records,
    nets: nets::Nets,
    parts: parts::Records,
    tracks: tracks::Records,
}

impl File {
    fn record(&mut self, section: &str, line: &Line, tally: &mut Tally) -> Result<(), ReadError> {
        match section {
            "HEADER" => self.header.record(line, tally),
            "BOARD" => self.outline.record(&self.header, line, tally),
            "PADS" => self.pads.pad(&self.header, line, tally),
            "PADSTACKS" => self.pads.padstack(&self.header, line, tally),
            "SHAPES" => self.parts.shape(&self.header, line, tally),
            "COMPONENTS" => self.parts.component(&self.header, line, tally),
            "DEVICES" => self.parts.device(line, tally),
            "SIGNALS" => self.nets.record(line, tally),
            "TRACKS" => self.tracks.track(&self.header, line, tally),
            "ROUTES" => self.tracks.route(&self.header, line, tally),
            other => {
                tally.unread(line.keyword(), other);
                Ok(())
            }
        }
    }
}

fn read(bytes: &[u8]) -> Result<(ReadOutcome, Vec<LayerListing>), ReadError> {
    if bytes.len() > MAX_BYTES.min(MAX_INPUT_BYTES) {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let mut tally = Tally::default();
    let text = String::from_utf8_lossy(bytes);
    if matches!(text, Cow::Owned(_)) {
        tally.add(
            Severity::Warning,
            "file(s) with names that are not UTF-8 text: each byte we cannot read shows as \u{fffd}",
            1,
        );
    }
    let mut file = File::default();
    each_record(
        text.trim_start_matches('\u{feff}'),
        &mut tally,
        |section, line, tally| file.record(section, line, tally),
    )?;
    file.header.check()?;
    let mut out = ReadOutcome::default();
    out.board.name = file.header.board_name().to_string();
    let mut joins = Budget::new(
        MAX_JOIN_TESTS,
        "the drawings have too many pieces at one point",
    );
    out.board.outline = file.outline.finish(&mut joins, &mut tally)?;
    let pads = file.pads.finish(&file.header, &mut joins, &mut tally)?;
    let names = pads
        .stacks()
        .flat_map(|s| s.layers.iter().map(String::as_str))
        .chain(file.tracks.layers());
    let mut layers = Layers::new(&file.header, names, &mut out.board, &mut tally);
    let mut names = Budget::new(MAX_COPIED_BYTES, "names are copied too many times");
    // Copper before the first `ROUTE` has no net that we know.
    let unnamed = file.tracks.unnamed;
    file.tracks.finish(
        &file.header,
        &pads,
        &layers,
        &mut out.board,
        &mut names,
        &mut tally,
    )?;
    file.parts.finish(
        &file.header,
        &pads,
        &mut file.nets,
        &mut layers,
        &mut out.board,
        &mut names,
        &mut tally,
    )?;
    let nets_known = file.nets.finish(&out.board, &mut tally);
    // KiCad 10.0.9 names each pin and route that is on a net, and says of the routes that are on
    // none (`k10-copper-nets`). Of another program we do not know that.
    out.board.nets_stated = file.header.kicad && nets_known && !unnamed;
    tally.add(
        Severity::Info,
        "GenCAD file(s): copper pours, silkscreen, solder mask, paste, and the thickness are not \
         in the file, so they are omitted",
        1,
    );
    let listed = layers::listing(&mut out.board);
    out.notes.extend(tally.into_notes());
    Ok((out, listed))
}
