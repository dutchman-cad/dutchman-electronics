//! The s-expression text KiCad writes: nested lists of atoms and quoted strings.
//!
//! From KiCad's file-format documentation ("S-Expression Format"): tokens in parentheses, strings
//! in double quotes (UTF-8), numbers in plain decimal notation. The parser is iterative and
//! bounded, so a hostile file returns an error and cannot overflow the stack or the memory.

/// The deepest nesting a file may have. Real boards go about 8 deep.
pub const MAX_DEPTH: usize = 64;
/// The most nodes (atoms, strings and lists) a file may have. A node takes 32 bytes, and a list 16
/// more for the memory that holds its nodes; a short word has no memory of its own ([`Word`]). A
/// filled zone point is four nodes and takes about 150 bytes, so a tree is at most about 200 MB
/// beside its long texts, which are no longer than the file.
pub const MAX_NODES: usize = 4_000_000;
/// Maximum bytes in one atom, quoted string, or embedded-data token.
const MAX_TOKEN_BYTES: usize = 64 << 20;

/// The most bytes of a word that is kept in its node: every number, and nearly every name that
/// KiCad writes without quotes.
const SHORT: usize = 22;

/// The text of an atom. Most nodes of a board are short numbers, and a `String` for each would
/// take more memory than all the rest of the tree.
#[derive(Clone)]
pub struct Word(Kept);

#[derive(Clone)]
enum Kept {
    Short { len: u8, text: [u8; SHORT] },
    Long(Box<str>),
}

impl Word {
    fn bytes(&self) -> &[u8] {
        match &self.0 {
            Kept::Short { len, text } => text.get(..usize::from(*len)).unwrap_or_default(),
            Kept::Long(text) => text.as_bytes(),
        }
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            // The bytes came from a text, so they are one.
            Kept::Short { .. } => std::str::from_utf8(self.bytes()).unwrap_or_default(),
            Kept::Long(text) => text,
        }
    }
}

impl From<&str> for Word {
    fn from(word: &str) -> Self {
        let mut text = [0; SHORT];
        let Ok(len) = u8::try_from(word.len()) else {
            return Word(Kept::Long(word.into()));
        };
        let Some(room) = text.get_mut(..word.len()) else {
            return Word(Kept::Long(word.into()));
        };
        room.copy_from_slice(word.as_bytes());
        Word(Kept::Short { len, text })
    }
}

impl From<String> for Word {
    fn from(word: String) -> Self {
        Word::from(word.as_str())
    }
}

impl std::ops::Deref for Word {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for Word {
    fn eq(&self, other: &Word) -> bool {
        self.bytes() == other.bytes()
    }
}

impl PartialEq<str> for Word {
    fn eq(&self, other: &str) -> bool {
        self.bytes() == other.as_bytes()
    }
}

impl std::fmt::Debug for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// One element of the text.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// An unquoted word or number: `kicad_pcb`, `1.6`, `yes`.
    Atom(Word),
    /// A quoted string, without its quotes.
    Str(String),
    /// `( ... )`: the first element is usually the token's name.
    List(Vec<Node>),
}

impl Node {
    /// The name of a list: its first element when that is an atom.
    pub fn head(&self) -> Option<&str> {
        match self {
            Node::List(items) => match items.first() {
                Some(Node::Atom(name)) => Some(name.as_str()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether this is a list with this name.
    fn is_named(&self, name: &str) -> bool {
        match self {
            Node::List(items) => matches!(items.first(), Some(Node::Atom(head)) if head == name),
            _ => false,
        }
    }

    /// Everything in a list after its name. Empty for an atom or a string.
    pub fn args(&self) -> &[Node] {
        match self {
            Node::List(items) => items.get(1..).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// The text of an atom or a string.
    pub fn text(&self) -> Option<&str> {
        match self {
            Node::Atom(s) => Some(s.as_str()),
            Node::Str(s) => Some(s),
            Node::List(_) => None,
        }
    }

    /// The value of an atom that is a finite number.
    pub fn number(&self) -> Option<f64> {
        match self {
            Node::Atom(s) => s.parse::<f64>().ok().filter(|v| v.is_finite()),
            _ => None,
        }
    }

    /// The first list among the arguments with this name.
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.args().iter().find(|n| n.is_named(name))
    }

    /// Every list among the arguments with this name.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.args().iter().filter(move |n| n.is_named(name))
    }

    /// The `i`th argument as a number.
    pub fn num(&self, i: usize) -> Option<f64> {
        self.args().get(i).and_then(Node::number)
    }

    /// The `i`th argument as text.
    pub fn str_at(&self, i: usize) -> Option<&str> {
        self.args().get(i).and_then(Node::text)
    }

    /// The two numbers of `(name X Y)`.
    pub fn pair(&self) -> Option<(f64, f64)> {
        Some((self.num(0)?, self.num(1)?))
    }

    /// The three numbers of `(name X Y Z)`, or of `(name (xyz X Y Z))`.
    pub fn triple(&self) -> Option<[f64; 3]> {
        let node = self.child("xyz").unwrap_or(self);
        Some([node.num(0)?, node.num(1)?, node.num(2)?])
    }

    /// True when the arguments hold this bare word (`hide`, `locked`).
    pub fn has_flag(&self, word: &str) -> bool {
        self.args()
            .iter()
            .any(|n| matches!(n, Node::Atom(a) if a == word))
    }

    /// True when `(name yes)` is among the arguments, or the bare word `name` is.
    pub fn is_yes(&self, name: &str) -> bool {
        self.has_flag(name)
            || self.child(name).is_some_and(|n| {
                matches!(n.str_at(0), Some("yes") | Some("true")) || n.args().is_empty()
            })
    }
}

/// The biggest position (millimeters) in either direction: 100 meters.
pub const MAX_COORDINATE: f64 = 1e5;
/// The biggest width, size, drill or thickness (millimeters): 10 meters.
pub const MAX_SIZE: f64 = 1e4;

/// Makes every number outside the sane ranges unreadable, so the reader drops the item that holds
/// it with a note instead of building a board of absurd size. Returns how many numbers it
/// replaced. Positions are the numbers of `at`, `start`, `end`, `mid`, `center`, `xy`, `offset`
/// and `xyz`; sizes those of `width`, `size`, `drill` and `thickness`.
pub fn limit_numbers(node: &mut Node) -> usize {
    let Node::List(items) = node else { return 0 };
    let bound = match items.first() {
        Some(Node::Atom(h)) => match h.as_str() {
            "at" | "start" | "end" | "mid" | "center" | "xy" | "offset" | "xyz" => MAX_COORDINATE,
            "width" | "size" | "drill" | "thickness" => MAX_SIZE,
            _ => f64::INFINITY,
        },
        _ => f64::INFINITY,
    };
    let mut changed = 0;
    for item in items.iter_mut().skip(1) {
        match item {
            Node::Atom(s) => {
                if s.parse::<f64>().is_ok_and(|v| v.abs() > bound) {
                    *s = "nan".into();
                    changed += 1;
                }
            }
            Node::List(_) => changed += limit_numbers(item),
            Node::Str(_) => {}
        }
    }
    changed
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Parses a whole file: one top-level list.
pub fn parse(text: &str) -> Result<Node, String> {
    parse_limited(text, MAX_TOKEN_BYTES)
}

fn push_token(out: &mut String, value: char, limit: usize) -> Result<(), String> {
    if value.len_utf8() > limit.saturating_sub(out.len()) {
        return Err("s-expression token byte limit exceeded".into());
    }
    out.push(value);
    Ok(())
}

fn parse_limited(text: &str, max_token_bytes: usize) -> Result<Node, String> {
    let mut stack: Vec<Vec<Node>> = Vec::new();
    let mut done: Option<Node> = None;
    let mut nodes = 0usize;
    let mut chars = text.chars().peekable();
    // Each word is put together here, and its node keeps no more than its letters.
    let mut word = String::new();
    while let Some(c) = chars.next() {
        if is_space(c) {
            continue;
        }
        nodes += 1;
        if nodes > MAX_NODES {
            return Err("the file has too many items".into());
        }
        let node = match c {
            '(' => {
                if done.is_some() {
                    break;
                }
                if stack.len() >= MAX_DEPTH {
                    return Err("the file nests too deeply".into());
                }
                stack.push(Vec::new());
                continue;
            }
            ')' => {
                let mut items = stack.pop().ok_or("a ) with no matching (")?;
                // Growing it left room for up to as many nodes again.
                items.shrink_to_fit();
                Node::List(items)
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        None => return Err("a string is never closed".into()),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => push_token(&mut s, '\n', max_token_bytes)?,
                            Some('t') => push_token(&mut s, '\t', max_token_bytes)?,
                            Some('r') => push_token(&mut s, '\r', max_token_bytes)?,
                            Some(other) => push_token(&mut s, other, max_token_bytes)?,
                            None => return Err("a string is never closed".into()),
                        },
                        Some(other) => push_token(&mut s, other, max_token_bytes)?,
                    }
                }
                s.shrink_to_fit();
                Node::Str(s)
            }
            // KiCad writes an embedded file's data between two `|`, over several lines.
            '|' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        None => return Err("a | string is never closed".into()),
                        Some('|') => break,
                        Some(other) => push_token(&mut s, other, max_token_bytes)?,
                    }
                }
                s.shrink_to_fit();
                Node::Str(s)
            }
            first => {
                word.clear();
                push_token(&mut word, first, max_token_bytes)?;
                while let Some(&next) = chars.peek() {
                    if is_space(next) || next == '(' || next == ')' || next == '"' {
                        break;
                    }
                    push_token(&mut word, next, max_token_bytes)?;
                    chars.next();
                }
                Node::Atom(word.as_str().into())
            }
        };
        match stack.last_mut() {
            Some(parent) => parent.push(node),
            None => {
                if done.is_none() && matches!(node, Node::List(_)) {
                    done = Some(node);
                } else if done.is_none() {
                    return Err("text outside the top-level list".into());
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err("a ( is never closed".into());
    }
    done.ok_or_else(|| "no s-expression found".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_tokens_are_refused_before_tree_construction() {
        for input in [
            "(abcd)",
            "(\"abcd\")",
            "(|abcd|)",
            "(\"éé\")",
            "(😀)",
            "(|😀|)",
            r#"("\n\n\n\n")"#,
            r#"("\😀")"#,
        ] {
            assert!(parse_limited(input, 3)
                .unwrap_err()
                .contains("token byte limit"));
        }
        assert!(parse_limited("(abc)", 3).is_ok());
        assert!(parse_limited("(\"abc\")", 3).is_ok());
        assert!(parse_limited("(|abc|)", 3).is_ok());
    }

    #[test]
    fn parses_atoms_strings_and_lists() {
        let n = parse("(a 1.5 \"b c\" (d -2) yes)").unwrap();
        assert_eq!(n.head(), Some("a"));
        assert_eq!(n.num(0), Some(1.5));
        assert_eq!(n.str_at(1), Some("b c"));
        assert_eq!(n.child("d").and_then(|d| d.num(0)), Some(-2.0));
        assert!(n.has_flag("yes"));
    }

    #[test]
    fn a_word_keeps_its_text_whatever_its_length() {
        let longest = "a".repeat(SHORT);
        let longer = "b".repeat(SHORT + 1);
        // Letters of several bytes, which end within and past the room of a short word.
        let fits = "\u{e9}".repeat(SHORT / 2);
        let over = "\u{1f600}".repeat(SHORT / 4 + 1);
        for text in ["", "1.5", &longest, &longer, &fits, &over] {
            let word = Word::from(text);
            assert_eq!(word.as_str(), text);
            assert_eq!(word, *text);
            assert_eq!(word, Word::from(text.to_string()));
            assert_eq!(format!("{word:?}"), format!("{text:?}"));
            let short = matches!(word.0, Kept::Short { .. });
            assert_eq!(short, text.len() <= SHORT);
        }
        assert_ne!(Word::from("1.5"), Word::from("1.50"));
        let read = parse(&format!("({longer} {fits} 7)")).unwrap();
        assert_eq!(read.head(), Some(longer.as_str()));
        assert_eq!(read.str_at(0), Some(fits.as_str()));
        assert_eq!(read.num(1), Some(7.0));
    }

    #[test]
    fn a_node_is_small_and_a_list_holds_no_spare_room() {
        assert!(std::mem::size_of::<Node>() <= 32);
        let Node::List(items) = parse("(pts (xy 1 2) (xy 3 4) (xy 5 6) (xy 7 8))").unwrap() else {
            panic!("no list");
        };
        assert_eq!(items.capacity(), items.len());
    }

    #[test]
    fn pipe_strings_keep_their_white_space() {
        let n = parse("(data |ab\n  cd|)").unwrap();
        assert_eq!(n.str_at(0), Some("ab\n  cd"));
        assert!(parse("(data |ab").is_err());
    }

    #[test]
    fn string_escapes_are_read() {
        let n = parse(r#"(t "a\"b\\c\nd")"#).unwrap();
        assert_eq!(n.str_at(0), Some("a\"b\\c\nd"));
    }

    #[test]
    fn hostile_text_is_an_error_not_a_panic() {
        assert!(parse("").is_err());
        assert!(parse(")").is_err());
        assert!(parse("(a").is_err());
        assert!(parse("(a \"b").is_err());
        assert!(parse("text").is_err());
        let deep = "(".repeat(100_000);
        assert!(parse(&deep).is_err());
        let deep_closed = format!("{}{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
        assert!(parse(&deep_closed).is_err());
        let ok = format!("{}{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
        assert!(parse(&ok).is_ok());
    }

    #[test]
    fn numbers_beyond_the_sane_ranges_become_unreadable() {
        let mut n =
            parse("(a (at 1e300 2) (xy 5 1e6) (width 1e5) (width 0.5) (other 1e300))").unwrap();
        assert_eq!(limit_numbers(&mut n), 3);
        assert_eq!(n.child("at").and_then(Node::pair), None);
        assert_eq!(n.child("xy").and_then(Node::pair), None);
        assert_eq!(n.children("width").filter_map(|w| w.num(0)).count(), 1);
        assert_eq!(n.child("other").and_then(|o| o.num(0)), Some(1e300));
    }

    #[test]
    fn a_number_must_be_finite() {
        let n = parse("(a inf NaN 1e400 3)").unwrap();
        assert_eq!(n.num(0), None);
        assert_eq!(n.num(1), None);
        assert_eq!(n.num(2), None);
        assert_eq!(n.num(3), Some(3.0));
    }
}
