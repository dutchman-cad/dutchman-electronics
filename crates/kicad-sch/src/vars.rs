//! Fills in the text variables (`${NAME}`) of labels, names, and fields.
//!
//! The rules are what KiCad 10.0.9 wrote into its netlist for fields of our own (the schematic
//! `text-variables` of the tests): a variable may stand inside a value or inside another
//! variable's name, `\${` is a plain `${`, a missing `}` ends with the text, and a name nobody
//! knows stays as it is.

/// How many variables may stand inside one another. A variable that names itself stops here.
const MAX_DEPTH: usize = 10;
/// The longest text we make, in bytes.
pub const MAX_LEN: usize = 1 << 14;
/// The most variables one schematic may fill in, so that variables that name each other twice
/// cannot grow without end.
const MAX_STEPS: usize = 200_000;

/// What happened while texts were filled in.
#[derive(Debug, Default)]
pub struct Tally {
    steps: usize,
    /// Variables nobody knew; they stay in the text.
    pub unknown: usize,
    /// Variables left in a text because they go too deep or make it too long.
    pub cut: usize,
}

/// The text with its variables filled in by `value_of`.
pub fn expand(text: &str, value_of: &dyn Fn(&str) -> Option<String>, tally: &mut Tally) -> String {
    expand_at(text, value_of, 0, tally)
}

fn expand_at(
    text: &str,
    value_of: &dyn Fn(&str) -> Option<String>,
    depth: usize,
    tally: &mut Tally,
) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        let (inner, following) = split_at_close(after);
        if let Some(before) = before.strip_suffix('\\') {
            out.push_str(before);
            out.push_str("${");
            out.push_str(inner);
            if inner.len() < after.len() {
                out.push('}');
            }
            rest = following;
            continue;
        }
        out.push_str(before);
        rest = following;
        tally.steps = tally.steps.saturating_add(1);
        if depth >= MAX_DEPTH || tally.steps > MAX_STEPS || out.len() > MAX_LEN {
            tally.cut = tally.cut.saturating_add(1);
            push_variable(&mut out, inner);
            continue;
        }
        let name = expand_at(inner, value_of, depth.saturating_add(1), tally);
        match value_of(&name) {
            Some(value) => {
                let filled = expand_at(&value, value_of, depth.saturating_add(1), tally);
                if out.len().saturating_add(filled.len()) > MAX_LEN {
                    tally.cut = tally.cut.saturating_add(1);
                    push_variable(&mut out, &name);
                } else {
                    out.push_str(&filled);
                }
            }
            None => {
                tally.unknown = tally.unknown.saturating_add(1);
                push_variable(&mut out, &name);
            }
        }
    }
    out.push_str(rest);
    out
}

fn push_variable(out: &mut String, name: &str) {
    out.push_str("${");
    out.push_str(name);
    out.push('}');
}

/// Splits what follows a `${` at the brace that closes it. Without one, all of it is the name.
fn split_at_close(text: &str) -> (&str, &str) {
    let mut open = 1usize;
    for (i, c) in text.char_indices() {
        match c {
            '{' => open = open.saturating_add(1),
            '}' => {
                open = open.saturating_sub(1);
                if open == 0 {
                    let after = i.saturating_add(1);
                    return (
                        text.get(..i).unwrap_or(text),
                        text.get(after..).unwrap_or(""),
                    );
                }
            }
            _ => {}
        }
    }
    (text, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(text: &str) -> String {
        let value_of = |name: &str| {
            let value = match name {
                "A" => "x${B}",
                "B" => "y${C}",
                "C" => "z",
                "SELF" => "s${SELF}",
                "TWICE" => "${TWICE}${TWICE}",
                _ => return None,
            };
            Some(value.to_string())
        };
        expand(text, &value_of, &mut Tally::default())
    }

    #[test]
    fn variables_are_filled_in_as_kicad_does() {
        assert_eq!(filled("${A}"), "xyz");
        assert_eq!(filled("${X${B}}"), "${Xyz}");
        assert_eq!(filled("$ {B} ${B"), "$ {B} yz");
        assert_eq!(filled("\\${X} ${NOPE}"), "${X} ${NOPE}");
        assert_eq!(filled("plain"), "plain");
    }

    #[test]
    fn a_variable_that_names_itself_ends() {
        assert!(filled("${SELF}").ends_with("${SELF}"));
        assert!(filled("${TWICE}").len() <= MAX_LEN + 16);
    }
}
