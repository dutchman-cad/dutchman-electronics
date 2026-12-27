//! How the numbers of the finished board are written, so that a second conversion of a board that
//! we wrote gives the same bytes.

use crate::pad_shapes::num;
use dutchman_board_core::{Budget, BudgetExceeded, WorkMeter};

/// The most degrees of an arc that stays one arc. Rounding the points of a half circle can leave
/// it a little over 180 degrees when it is read back.
pub(super) const HALF_TURN: f64 = 180.01;

/// The most times the middle point of an arc is worked out again from the rounded points.
const TRIES: usize = 4;

/// The `(start ...)`, `(mid ...)`, or `(end ...)` whose two numbers come next.
#[derive(Clone, Copy)]
enum Key {
    Start,
    Mid,
    End,
}

/// The points of an arc read so far.
#[derive(Default)]
struct Arc {
    key: Option<Key>,
    /// The first number of a point, and where it starts in the output.
    first: Option<(f64, usize)>,
    start: Option<(f64, f64)>,
    /// The middle point, and where its two numbers start and end in the output.
    mid: Option<((f64, f64), usize, usize)>,
}

impl Arc {
    fn word(&mut self, word: &str) {
        self.first = None;
        self.key = match word {
            "start" => {
                (self.start, self.mid) = (None, None);
                Some(Key::Start)
            }
            "mid" if self.start.is_some() => Some(Key::Mid),
            "end" if self.mid.is_some() => Some(Key::End),
            _ => {
                (self.start, self.mid) = (None, None);
                None
            }
        };
    }

    /// Takes a number that starts at `at` in `output` and ends the output.
    fn number(&mut self, value: f64, at: usize, output: &mut String) {
        let Some(key) = self.key else {
            (self.start, self.mid) = (None, None);
            return;
        };
        let Some((x, from)) = self.first.take() else {
            self.first = Some((value, at));
            return;
        };
        self.key = None;
        match key {
            Key::Start => self.start = Some((x, value)),
            Key::Mid => self.mid = Some(((x, value), from, output.len())),
            Key::End => {
                let (Some(start), Some((mid, from, to))) = (self.start.take(), self.mid.take())
                else {
                    return;
                };
                let settled = settled_middle(start, mid, (x, value));
                if settled != mid && output.get(from..to).is_some() {
                    output.replace_range(from..to, &format!("{} {}", settled.0, settled.1));
                }
            }
        }
    }
}

/// The middle of the arc from `start` to `end` through `mid`.
fn middle(start: (f64, f64), mid: (f64, f64), end: (f64, f64)) -> Option<(f64, f64)> {
    // All from the start, which keeps the digits of a small arc far from the origin.
    let (bx, by) = (mid.0 - start.0, mid.1 - start.1);
    let (cx, cy) = (end.0 - start.0, end.1 - start.1);
    let double = 2.0 * (bx * cy - by * cx);
    let chord = cx.hypot(cy);
    if double == 0.0 || chord == 0.0 {
        return None;
    }
    let (b, c) = (bx * bx + by * by, cx * cx + cy * cy);
    // The center of the circle through the three points.
    let (x, y) = ((cy * b - by * c) / double, (bx * c - cx * b) / double);
    let radius = x.hypot(y);
    // The unit vector square to the chord, to the side of the arc.
    let (mut nx, mut ny) = (-cy / chord, cx / chord);
    if (bx - cx / 2.0) * nx + (by - cy / 2.0) * ny < 0.0 {
        (nx, ny) = (-nx, -ny);
    }
    let center = (x - cx / 2.0) * nx + (y - cy / 2.0) * ny;
    let height = if center >= 0.0 {
        radius + center
    } else {
        // The same as `radius + center`, without the loss of digits for a flat arc.
        chord * chord / 4.0 / (radius - center)
    };
    let found = (
        start.0 + cx / 2.0 + nx * height,
        start.1 + cy / 2.0 + ny * height,
    );
    (found.0.is_finite() && found.1.is_finite()).then_some(found)
}

/// The middle point to write for rounded points: the one that stays when it is worked out again
/// from them, as the next conversion does.
fn settled_middle(start: (f64, f64), mid: (f64, f64), end: (f64, f64)) -> (f64, f64) {
    let mut settled = mid;
    for _ in 0..TRIES {
        let Some((x, y)) = middle(start, settled, end) else {
            break;
        };
        let next = (num(x), num(y));
        if next == settled {
            break;
        }
        settled = next;
    }
    settled
}

/// A word that is a number with a decimal point.
fn decimal(word: &str) -> Option<f64> {
    let plain = |b: u8| b.is_ascii_digit() || b == b'.' || b == b'-';
    if !word.contains('.') || !word.bytes().all(plain) {
        return None;
    }
    word.parse().ok().filter(|value: &f64| value.is_finite())
}

/// Writes `word`, a part of the board file outside quotes.
fn put(word: &mut String, arc: &mut Arc, output: &mut String) {
    if word.is_empty() {
        return;
    }
    let at = output.len();
    if let Some(value) = decimal(word) {
        let value = num(value);
        output.push_str(&value.to_string());
        arc.number(value, at, output);
    } else {
        output.push_str(word);
        // A whole number is a number of a point too.
        match word.parse::<f64>() {
            Ok(value) => arc.number(value, at, output),
            Err(_) => arc.word(word),
        }
    }
    word.clear();
}

/// The board file with every number rounded to a picometer, and the middle of every arc worked
/// out from its rounded points. Quoted text stays as it is.
pub(super) fn settle(text: &str, budget: &Budget) -> Result<String, BudgetExceeded> {
    // A unit covers 64 bytes: the default permits over six gigabytes of scanning, well beyond
    // a board file. Count before allocating, including quoted text and picture data.
    WorkMeter::new(budget).spend(text.len().div_ceil(64) as u64)?;
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        text.len() as u64,
    )?;
    let mut output = String::with_capacity(text.len());
    let mut word = String::new();
    let mut arc = Arc::default();
    let (mut quoted, mut escaped) = (false, false);
    for c in text.chars() {
        if quoted {
            output.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else if c == '"' || c == '(' || c == ')' || c.is_ascii_whitespace() {
            put(&mut word, &mut arc, &mut output);
            output.push(c);
            if c == '"' {
                quoted = true;
                arc = Arc::default();
            }
        } else {
            word.push(c);
        }
    }
    put(&mut word, &mut arc, &mut output);
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        output.len() as u64,
    )?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    fn settle(text: &str) -> String {
        super::settle(text, &dutchman_board_core::Budget::default()).unwrap_or_default()
    }

    #[test]
    fn numbers_lose_the_digits_of_rounding_and_text_stays() {
        let text = "(gr_line (start -0.8499999999999943 113.99999999999999) (end 2 -0.0) \
                    (layer \"A \\\" 0.10000000000000001\"))";
        let wanted = "(gr_line (start -0.85 114) (end 2 0) \
                      (layer \"A \\\" 0.10000000000000001\"))";
        assert_eq!(settle(text), wanted);
    }

    #[test]
    fn the_middle_of_an_arc_stays_when_it_is_written_again() {
        for step in 1..200 {
            let turn = f64::from(step) * 0.031;
            let at = |a: f64| (7.3 + 1.7 * a.cos(), -4.1 + 1.7 * a.sin());
            let (s, m, e) = (at(turn), at(turn + 0.6), at(turn + 1.2));
            let text = format!(
                "(arc (start {} {}) (mid {} {}) (end {} {}))",
                s.0, s.1, m.0, m.1, e.0, e.1
            );
            let once = settle(&text);
            assert_eq!(settle(&once), once);
        }
    }
}
