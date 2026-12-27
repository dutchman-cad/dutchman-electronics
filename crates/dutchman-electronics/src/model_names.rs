//! Which files that a conversion would replace are 3D models that the board names. Such a file may
//! be a person's own, so it stays, also with `--force`.
//!
//! A board can name one file in many ways: with `/` or `\`, in other upper and lower case, through
//! `..`, by a full path, or through a folder variable. We compare the names by their parts, the
//! same on every system. A name whose folder cannot be known counts when its end agrees: refusing
//! costs a person another `--out` folder, and replacing costs them their file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The endings of model files, in small letters.
const ENDINGS: [&str; 7] = ["step", "stp", "wrl", "wrz", "stl", "obj", "glb"];

/// A path in small letters, from the root down, the file name without its ending: a board that
/// links a mesh means the STEP file beside it too.
type Parts = Vec<String>;

/// The files to write, by the last of their parts, so that the board is looked through once
/// however many there are.
#[derive(Default)]
struct Targets {
    /// The number of the file, and where it is.
    by_stem: BTreeMap<String, Vec<(usize, Parts)>>,
    /// The folders that a relative name starts from.
    folders: Vec<Parts>,
}

/// The first of the files `written` that is there already and that the board at `board`, with the
/// content `bytes`, names as a 3D model.
pub(crate) fn named_model<'p>(
    board: &Path,
    bytes: &[u8],
    written: &[&'p Path],
) -> Option<&'p Path> {
    let mut targets = Targets::default();
    for (index, path) in written.iter().enumerate() {
        // A new file replaces nothing.
        if path.canonicalize().is_ok() {
            for form in forms(path) {
                targets.add(index, &form);
            }
        }
    }
    if targets.by_stem.is_empty() {
        return None;
    }
    let folder = std::path::absolute(board)
        .ok()
        .and_then(|b| b.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let project = crate::linked::project_root(board, &folder);
    for folder in [folder, project] {
        targets
            .folders
            .extend(forms(&folder).iter().map(|form| place(form)));
    }
    written.get(targets.find(bytes)?).copied()
}

/// A path as it is written and as it is behind symbolic links, both from the root.
fn forms(path: &Path) -> Vec<String> {
    let found: [Option<PathBuf>; 2] = [std::path::absolute(path).ok(), path.canonicalize().ok()];
    let mut forms: Vec<String> = found
        .iter()
        .flatten()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    forms.dedup();
    forms
}

/// The parts of a path from the root.
fn place(path: &str) -> Parts {
    let mut parts = Parts::new();
    for part in path.to_lowercase().split(is_separator) {
        step(&mut parts, part);
    }
    parts
}

/// A colon ends a drive or the short name of a library.
fn is_separator(c: char) -> bool {
    matches!(c, '/' | '\\' | ':')
}

/// Goes one part further; `false` when `..` leads out of the folder where the parts start.
fn step(parts: &mut Parts, part: &str) -> bool {
    match part {
        "" | "." => true,
        ".." => parts.pop().is_some(),
        _ => {
            parts.push(part.to_string());
            true
        }
    }
}

/// How a board names a file.
struct Name {
    /// From a folder that only the person's computer knows: a full path, a variable, a library.
    elsewhere: bool,
    /// How many folders up a relative name starts.
    up: usize,
    parts: Parts,
}

impl Name {
    fn read(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
        let first = text.split(['/', '\\']).next().unwrap_or_default();
        let mut name = Name {
            elsewhere: text.starts_with(['/', '\\']) || first == "~" || first.contains(':'),
            up: 0,
            parts: Parts::new(),
        };
        for (at, part) in text.split(is_separator).enumerate() {
            if at == 0 && matches!(part, "~" | "${kiprjmod}" | "$(kiprjmod)") {
                continue;
            }
            if part.contains("${") || part.contains("$(") {
                name.elsewhere = true;
                name.parts.clear();
            } else if !step(&mut name.parts, part) {
                name.up = name.up.saturating_add(1);
            }
        }
        let last = name.parts.pop()?;
        name.parts.push(last.rsplit_once('.')?.0.to_string());
        Some(name)
    }
}

impl Targets {
    fn add(&mut self, index: usize, path: &str) {
        let mut parts = place(path);
        let Some(last) = parts.pop() else {
            return;
        };
        let Some((stem, ending)) = last.rsplit_once('.') else {
            return;
        };
        if ENDINGS.contains(&ending) {
            parts.push(stem.to_string());
            let same = self.by_stem.entry(stem.to_string()).or_default();
            same.push((index, parts));
        }
    }

    /// The number of the first file that `board` names, in one pass.
    fn find(&self, board: &[u8]) -> Option<usize> {
        // No quoted text of a board goes over the end of a line, so a stray quote does no harm
        // beyond its own.
        board
            .split(|b| matches!(b, b'\n' | b'\r'))
            .find_map(|line| self.find_in_line(line))
    }

    fn find_in_line(&self, line: &[u8]) -> Option<usize> {
        let (mut start, mut quoted, mut escaped) = (0_usize, false, false);
        for (at, byte) in line.iter().enumerate() {
            if *byte == b'"' && !escaped {
                let found = self.find_in_piece(line.get(start..at)?, quoted);
                if found.is_some() {
                    return found;
                }
                start = at.saturating_add(1);
                quoted = !quoted;
            }
            escaped = *byte == b'\\' && !escaped;
        }
        self.find_in_piece(line.get(start..)?, quoted)
    }

    /// Looks at the text between two quotes: all of it as one name, and outside of quotes, where a
    /// name has no spaces, each word too.
    fn find_in_piece(&self, piece: &[u8], quoted: bool) -> Option<usize> {
        if !piece.contains(&b'.') && !piece.contains(&b'%') {
            return None;
        }
        self.named(piece).or_else(|| {
            if quoted {
                return self.named(&unescaped(piece)?);
            }
            piece
                .split(|b| b.is_ascii_whitespace() || matches!(b, b'(' | b')'))
                .find_map(|word| self.named(word))
        })
    }

    /// The number of the file that `name` may lead to.
    fn named(&self, name: &[u8]) -> Option<usize> {
        self.named_as_written(name).or_else(|| {
            // The link may name the file with percent escapes, which the converter decodes too.
            let decoded = crate::percent::decoded(std::str::from_utf8(name).ok()?)?;
            self.named_as_written(decoded.as_bytes())
        })
    }

    /// The same for a name without percent escapes, or with escapes that are its own letters.
    fn named_as_written(&self, name: &[u8]) -> Option<usize> {
        // Most texts of a board are numbers or end in no file name: those cost no more than this.
        let last = name.rsplit(|b| matches!(b, b'/' | b'\\' | b':')).next()?;
        let dot = last.iter().rposition(|b| *b == b'.')?;
        let (stem, ending) = last.split_at_checked(dot)?;
        if !ending.iter().any(u8::is_ascii_alphabetic) {
            return None;
        }
        let stem = String::from_utf8_lossy(stem).to_lowercase();
        let same = self.by_stem.get(&stem)?;
        let name = Name::read(&String::from_utf8_lossy(name))?;
        same.iter()
            .find(|(_, target)| self.may_be(&name, target))
            .map(|(index, _)| *index)
    }

    /// Whether `name` may lead to the file at `target`. The two agree in the file name already.
    fn may_be(&self, name: &Name, target: &[String]) -> bool {
        let below: Vec<&[String]> = self
            .folders
            .iter()
            .filter_map(|folder| target.strip_prefix(folder.as_slice()))
            .collect();
        // A model is looked for by its name alone beside the board and in the folder `models`.
        let searched = below.iter().any(|rest| match rest {
            [_] => true,
            [folder, _] => folder == "models",
            _ => false,
        });
        if searched {
            return true;
        }
        if !name.elsewhere {
            return self.folders.iter().any(|folder| {
                let kept = folder.len().saturating_sub(name.up);
                folder.iter().take(kept).chain(&name.parts).eq(target)
            });
        }
        // The file name and its folder must agree, or all there is of a shorter name.
        let alike = name.parts.iter().rev().zip(target.iter().rev());
        let alike = alike.take_while(|(a, b)| a == b).count();
        alike >= name.parts.len().min(2)
    }
}

/// The text that a quoted one stands for, when it holds an escaped quote or a character by its
/// number. Escaped backslashes need nothing: two separators in a row count as one.
fn unescaped(piece: &[u8]) -> Option<Vec<u8>> {
    let special = |pair: &[u8]| matches!(pair, [b'\\', b'"' | b'u']);
    if !piece.windows(2).any(special) {
        return None;
    }
    let quoted = [&b"\""[..], piece, &b"\""[..]].concat();
    let text: String = serde_json::from_slice(&quoted).ok()?;
    Some(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a board in `/work/board` whose content is `board` names the file `target`.
    fn names(board: &str, target: &str) -> bool {
        let mut targets = Targets::default();
        targets.add(0, target);
        targets.folders.push(place("/work/board"));
        targets.find(board.as_bytes()).is_some()
    }

    #[test]
    fn a_model_is_found_however_the_board_names_it() {
        let file = "/work/board/shapes/part.step";
        for name in [
            "shapes/part.step",
            "./shapes//part.step",
            r"shapes\part.step",
            r"shapes\\part.step",
            r".\\shapes\\part.step",
            "Shapes/PART.STEP",
            r"SHAPES\\Part.Stp",
            "shapes/part.wrl",
            "shapes/old/../part.step",
            r"shapes\\old\\..\\part.step",
            "../board/shapes/part.step",
            r"..\\Board\\shapes\\part.step",
            "../../work/board/shapes/part.step",
            "${KIPRJMOD}/shapes/part.step",
            r"$(KIPRJMOD)\\shapes\\part.step",
            "${KIPRJMOD}/../board/shapes/part.step",
            "/work/board/shapes/part.step",
            "/home/someone/shapes/part.step",
            "file:///home/someone/shapes/part.step",
            "file://shapes/part.step",
            r"C:\\Boards\\Shapes\\Part.step",
            r"C:\Boards\new\..\shapes\part.step",
            r"\\\\server\\share\\shapes\\part.step",
            "~/shapes/part.step",
            "${MY_LIB}/part.step",
            "${MY_LIB}/shapes/part.step",
            "shapes:part.step",
            r"shapes\/part.step",
            r"shapes/\u0070art.step",
            "shapes/p%61rt.step",
            "${KIPRJMOD}/sh%61pes/part%2Estep",
        ] {
            let kicad = format!("(footprint \"a\"\n\t(model \"{name}\"\n\t\t(offset (xyz 0 0 0))");
            assert!(names(&kicad, file), "{name}");
            let json = format!(r#"[{{"x":1.5e3,"model_step_url":"{name}","y":2.5}}]"#);
            assert!(names(&json, file), "{name}");
        }
        // Without quotes, as older KiCad boards have it.
        assert!(names("  (model shapes/part.step", file));
        assert!(names("  (model ${KIPRJMOD}/shapes/part.wrl (at", file));
        // Other characters, and a name with a space and a quote in it.
        assert!(names(
            r#""shapes/T\u00eate.step""#,
            "/work/board/shapes/tÊte.step"
        ));
        assert!(names(
            r#""shapes/my 2\" part.step""#,
            "/work/board/shapes/my 2\" part.step"
        ));
        // Outside of the board's folder, and on Windows.
        assert!(names(r#""../lib/part.step""#, "/work/lib/part.step"));
        assert!(names(r#""D:\\lib\\part.step""#, r"\\?\D:\Lib\part.step"));
    }

    #[test]
    fn a_name_that_only_looks_alike_is_another_file() {
        let file = "/work/board/shapes/part.step";
        for name in [
            "shapes/xpart.step",
            r"shapes\\xpart.step",
            "shapes/part2.step",
            "shapes/part.v2.step",
            "shapes/my part.step",
            "shapes/part",
            "shapes/part.",
            "part.step",
            "xshapes/part.step",
            "old/shapes/part.step",
            "shapes/old/part.step",
            "../shapes/part.step",
            r"..\\shapes\\part.step",
            "shapes/../part.step",
            "/usr/lib/other/part.step",
            r"C:\\part.step",
            "lib:part.step",
            "shapes%2Fpart.step",
            "shapes/part%.step",
        ] {
            assert!(!names(&format!("(model \"{name}\""), file), "{name}");
        }
        // Only a model file is one.
        assert!(!names(
            r#""shapes/part.step""#,
            "/work/board/shapes/part.json"
        ));
    }

    #[test]
    fn beside_the_board_and_in_models_the_name_alone_counts() {
        let board = r#"(model "lib:part.step")"#;
        for file in [
            "/work/board/part.step",
            "/work/board/Models/part.step",
            "/work/board/models/PART.STP",
        ] {
            assert!(names(board, file), "{file}");
        }
        for file in [
            "/work/board/xpart.step",
            "/work/board/models/xpart.step",
            "/work/board/out/models/part.step",
            "/work/other/part.step",
        ] {
            assert!(!names(board, file), "{file}");
        }
    }

    /// As many files as a conversion writes, against a board with many names: one look at the
    /// board has to do for all of them.
    #[test]
    fn many_files_are_looked_for_together() {
        let mut targets = Targets::default();
        targets.folders.push(place("/work/board"));
        for i in 0..4096 {
            targets.add(i, &format!("/work/board/3dmodels/part-{i}.step"));
        }
        let mut board: String = (0..100_000)
            .map(|i| format!("(at {i}.5 2.5) (model \"3dmodels/other-{i}.step\")\n"))
            .collect();
        assert_eq!(targets.find(board.as_bytes()), None);
        board.push_str(r#"(model "3dmodels\\PART-4000.step")"#);
        assert_eq!(targets.find(board.as_bytes()), Some(4000));
    }
}
