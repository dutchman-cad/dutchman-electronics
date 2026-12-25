//! The nested lists of a `.lp` file: `(name value ... (name value ...) ...)`.
//!
//! Proof: every `.lp` file of `docs/librepcb/sources.md`. A value is a bare word or a quoted
//! string; `\n` and `\"` in a string are observed (texts and descriptions), and `\\` follows from
//! them.

use crate::bad;
use board_model::{Point, ReadError};
use std::borrow::Cow;

/// The deepest nesting we follow. The deepest file seen has 7 levels.
const MAX_DEPTH: usize = 32;
/// The most values and lists of one file.
const MAX_VALUES: usize = 4_000_000;
/// The largest length or turn we accept, in mm or degrees.
const MAX_NUMBER: f64 = 100_000.0;

/// One list: its name, its plain values, and the lists inside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node<'a> {
    pub name: &'a str,
    pub words: Vec<Cow<'a, str>>,
    pub lists: Vec<Node<'a>>,
}

impl<'a> Node<'a> {
    /// Every list of this name inside this one.
    pub fn all<'n>(&'n self, name: &'n str) -> impl Iterator<Item = &'n Node<'a>> {
        self.lists.iter().filter(move |n| n.name == name)
    }

    /// The first list of this name inside this one.
    pub fn child(&self, name: &str) -> Option<&Node<'a>> {
        self.lists.iter().find(|n| n.name == name)
    }

    /// The plain value at this place.
    pub fn word(&self, i: usize) -> Option<&str> {
        self.words.get(i).map(Cow::as_ref)
    }

    /// The first value of the list of this name, when there is one.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.child(name)?.word(0)
    }

    /// The first value of the list of this name.
    pub fn need(&self, name: &str) -> Result<&str, ReadError> {
        self.get(name)
            .ok_or_else(|| bad(format!("a {} has no {name}", self.name)))
    }

    /// The identifier that follows the name of a record.
    pub fn id(&self) -> Result<&str, ReadError> {
        self.word(0)
            .filter(|id| is_id(id))
            .ok_or_else(|| bad(format!("a {} has no identifier", self.name)))
    }

    pub fn number(&self, name: &str) -> Result<f64, ReadError> {
        number(self.need(name)?, name)
    }

    /// A length above zero.
    pub fn positive(&self, name: &str) -> Result<f64, ReadError> {
        let n = self.number(name)?;
        if n > 0.0 {
            Ok(n)
        } else {
            Err(bad(format!("a {} has a {name} of {n}", self.name)))
        }
    }

    /// A length of zero or more.
    pub fn length(&self, name: &str) -> Result<f64, ReadError> {
        let n = self.number(name)?;
        if n >= 0.0 {
            Ok(n)
        } else {
            Err(bad(format!("a {} has a {name} of {n}", self.name)))
        }
    }

    /// The two numbers of the list of this name.
    pub fn pair(&self, name: &str) -> Result<Point, ReadError> {
        let missing = || bad(format!("a {} has no {name}", self.name));
        let list = self.child(name).ok_or_else(missing)?;
        Ok(Point {
            x: number(list.word(0).ok_or_else(missing)?, name)?,
            y: number(list.word(1).ok_or_else(missing)?, name)?,
        })
    }

    /// `true` or `false`; `None` when the list is not there.
    pub fn flag(&self, name: &str) -> Result<Option<bool>, ReadError> {
        match self.get(name) {
            None => Ok(None),
            Some("true") => Ok(Some(true)),
            Some("false") => Ok(Some(false)),
            Some(_) => Err(bad(format!(
                "a {} has a {name} that is not true or false",
                self.name
            ))),
        }
    }
}

/// Whether a word can be an identifier. Identifiers also name folders of the library, so nothing
/// else is let through.
pub fn is_id(word: &str) -> bool {
    word.len() == 36 && word.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A number of the file, within the range we accept.
pub fn number(word: &str, what: &str) -> Result<f64, ReadError> {
    word.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && n.abs() <= MAX_NUMBER)
        .ok_or_else(|| bad(format!("a {what} is not a usable number")))
}

/// Reads one file that holds one list with the name `root`.
pub fn parse<'a>(bytes: &'a [u8], root: &str, what: &str) -> Result<Node<'a>, ReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| bad(format!("{what} is not UTF-8")))?;
    let mut parser = Parser {
        text,
        at: 0,
        values: 0,
        what,
    };
    parser.space();
    if parser.peek() != Some(b'(') {
        return Err(parser.fail("does not start with a list"));
    }
    let node = parser.list(0)?;
    parser.space();
    if parser.peek().is_some() {
        return Err(parser.fail("goes on after its list"));
    }
    if node.name != root {
        return Err(parser.fail(&format!("is not a {root}")));
    }
    Ok(node)
}

struct Parser<'a, 'w> {
    text: &'a str,
    at: usize,
    values: usize,
    what: &'w str,
}

impl<'a> Parser<'a, '_> {
    fn fail(&self, why: &str) -> ReadError {
        bad(format!("{} {why} (at byte {})", self.what, self.at))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn step(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn space(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.step();
        }
    }

    fn count(&mut self) -> Result<(), ReadError> {
        self.values = self.values.saturating_add(1);
        if self.values > MAX_VALUES {
            return Err(self.fail("holds too many values"));
        }
        Ok(())
    }

    /// The text between two places. Both lie beside an ASCII byte, so they are char boundaries.
    fn slice(&self, from: usize, to: usize) -> Result<&'a str, ReadError> {
        self.text
            .get(from..to)
            .ok_or_else(|| self.fail("is cut in a letter"))
    }

    fn bare(&mut self) -> Result<&'a str, ReadError> {
        let from = self.at;
        while self
            .peek()
            .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'(' | b')' | b'"'))
        {
            self.step();
        }
        self.slice(from, self.at)
    }

    /// A quoted string; `at` is on its opening quote.
    fn quoted(&mut self) -> Result<Cow<'a, str>, ReadError> {
        self.step();
        let mut from = self.at;
        let mut built: Option<String> = None;
        loop {
            match self.peek() {
                None => return Err(self.fail("ends inside a string")),
                Some(b'"') => {
                    let rest = self.slice(from, self.at)?;
                    self.step();
                    return Ok(match built {
                        Some(mut s) => {
                            s.push_str(rest);
                            Cow::Owned(s)
                        }
                        None => Cow::Borrowed(rest),
                    });
                }
                Some(b'\\') => {
                    let before = self.slice(from, self.at)?;
                    let s = built.get_or_insert_with(String::new);
                    s.push_str(before);
                    self.step();
                    // Any other letter keeps its backslash, so nothing is lost silently.
                    match self.peek() {
                        Some(b'n') => s.push('\n'),
                        Some(b'"') => s.push('"'),
                        Some(b'\\') => s.push('\\'),
                        _ => {
                            s.push('\\');
                            from = self.at;
                            continue;
                        }
                    }
                    self.step();
                    from = self.at;
                }
                Some(_) => self.step(),
            }
        }
    }

    /// One list; `at` is on its opening parenthesis.
    fn list(&mut self, depth: usize) -> Result<Node<'a>, ReadError> {
        if depth >= MAX_DEPTH {
            return Err(self.fail("is nested too deeply"));
        }
        self.count()?;
        self.step();
        self.space();
        let name = self.bare()?;
        if name.is_empty() {
            return Err(self.fail("has a list without a name"));
        }
        let mut node = Node {
            name,
            ..Node::default()
        };
        loop {
            self.space();
            match self.peek() {
                None => return Err(self.fail("ends inside a list")),
                Some(b')') => {
                    self.step();
                    return Ok(node);
                }
                Some(b'(') => node.lists.push(self.list(depth.saturating_add(1))?),
                Some(b'"') => {
                    self.count()?;
                    let word = self.quoted()?;
                    node.words.push(word);
                }
                Some(_) => {
                    self.count()?;
                    let word = self.bare()?;
                    node.words.push(Cow::Borrowed(word));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn words_strings_and_lists() {
        let text = b"(a one \"two words\" (b 1.5 -2) (c \"x\\ny \\\"q\\\" \\\\\")\n (b 3 4))\n";
        let n = parse(text, "a", "the file").unwrap();
        assert_eq!(n.word(0), Some("one"));
        assert_eq!(n.word(1), Some("two words"));
        assert_eq!(n.pair("b").unwrap(), Point { x: 1.5, y: -2.0 });
        assert_eq!(n.all("b").count(), 2);
        assert_eq!(n.get("c"), Some("x\ny \"q\" \\"));
    }

    #[test]
    fn damaged_files_are_refused() {
        for text in [
            "", "a", "(", "()", "(a", "(a \"b", "(a \"b\\", "(a) (b)", "(b)", "(a (b)", "(\"a\")",
        ] {
            assert!(parse(text.as_bytes(), "a", "the file").is_err(), "{text}");
        }
        assert!(parse(&[b'(', 0xff, b')'], "a", "the file").is_err());
        let deep = format!("{}{}", "(a ".repeat(40), ")".repeat(40));
        assert!(parse(deep.as_bytes(), "a", "the file").is_err());
    }

    #[test]
    fn numbers_and_identifiers_are_bounded() {
        assert!(number("1e99", "size").is_err());
        assert!(number("nan", "size").is_err());
        assert!(number("inf", "size").is_err());
        assert_eq!(number("-0.25", "size").unwrap(), -0.25);
        assert!(is_id("00000000-0000-4000-8000-000000000001"));
        assert!(!is_id("../../../../../../../../etc/passwd/x"));
        assert!(!is_id("none"));
    }
}
