//! What a part's pad and pin names say: which end is the anode, and which pad is whose color.
//! A name that says nothing (`1`, `2`) proves nothing.

use std::collections::BTreeSet;

use super::detect::color_word;
use super::{LedColor, Source};

/// One end of a light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum End {
    Anode,
    Cathode,
}

/// The names one pad goes by, each with the file that says it.
#[derive(Clone, Debug, Default)]
pub(super) struct PadNames {
    pub number: String,
    pub names: Vec<(String, Source)>,
}

fn plain_end(name: &str) -> Option<End> {
    match name {
        "A" | "AN" | "ANODE" | "+" => Some(End::Anode),
        "K" | "C" | "CATHODE" | "KATHODE" | "-" => Some(End::Cathode),
        _ => None,
    }
}

fn channel_color(name: &str) -> Option<LedColor> {
    match name {
        "R" => Some(LedColor::Red),
        "G" => Some(LedColor::Green),
        "B" => Some(LedColor::Blue),
        "W" => Some(LedColor::White),
        _ => color_word(&name.to_ascii_lowercase()),
    }
}

/// What one name says: a color, an end, or both (`RA` is the red anode, `GK` the green
/// cathode).
fn parse(name: &str) -> (Option<LedColor>, Option<End>) {
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '~' | '{' | '}' | '_' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if let Some(end) = plain_end(&name) {
        return (None, Some(end));
    }
    if let Some(color) = channel_color(&name) {
        return (Some(color), None);
    }
    let end_of = |c: char| match c {
        'A' | '+' => Some(End::Anode),
        'K' | 'C' | '-' => Some(End::Cathode),
        _ => None,
    };
    // The end after the color: "RA", "GREENK".
    let mut chars = name.chars();
    if let Some(end) = chars.next_back().and_then(end_of) {
        if let Some(color) = channel_color(chars.as_str()) {
            return (Some(color), Some(end));
        }
    }
    // The end before it: "AR", "KGREEN".
    let mut chars = name.chars();
    if let Some(end) = chars
        .next()
        .filter(|c| matches!(c, 'A' | 'K'))
        .and_then(end_of)
    {
        if let Some(color) = channel_color(chars.as_str()) {
            return (Some(color), Some(end));
        }
    }
    (None, None)
}

/// What one pad's names add up to.
#[derive(Clone, Debug, Default)]
pub(super) struct Pad {
    pub number: String,
    pub color: Option<LedColor>,
    pub end: Option<End>,
    /// The file that proves the end.
    pub end_from: Option<Source>,
    pub color_from: Option<Source>,
}

/// Reads each pad's names; `None` when two names of one pad contradict each other.
pub(super) fn read(pads: &[PadNames]) -> Option<Vec<Pad>> {
    pads.iter()
        .map(|pad| {
            let mut out = Pad {
                number: pad.number.clone(),
                ..Pad::default()
            };
            for (name, source) in &pad.names {
                let (color, end) = parse(name);
                if let Some(color) = color {
                    if out.color.is_some_and(|c| c != color) {
                        return None;
                    }
                    out.color = Some(color);
                    out.color_from.get_or_insert(*source);
                }
                if let Some(end) = end {
                    if out.end.is_some_and(|e| e != end) {
                        return None;
                    }
                    out.end = Some(end);
                    out.end_from.get_or_insert(*source);
                }
            }
            Some(out)
        })
        .collect()
}

/// One light and its two pads, when the names prove them.
#[derive(Clone, Debug, Default)]
pub(super) struct Light {
    pub color: Option<LedColor>,
    pub color_from: Option<Source>,
    pub anode: Option<String>,
    pub cathode: Option<String>,
    pub end_from: Option<Source>,
}

/// The one pad with this end and, when `color` is given, that color.
fn only(pads: &[Pad], end: End, color: Option<LedColor>) -> Option<&Pad> {
    let mut found = pads
        .iter()
        .filter(|p| p.end == Some(end) && p.color == color);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn light(anode: &Pad, cathode: &Pad) -> Light {
    let from = [anode.end_from, cathode.end_from];
    Light {
        anode: Some(anode.number.clone()),
        cathode: Some(cathode.number.clone()),
        end_from: if from.contains(&Some(Source::Schematic)) {
            Some(Source::Schematic)
        } else {
            anode.end_from.or(cathode.end_from)
        },
        ..Light::default()
    }
}

/// The two pads of a plain LED. On a part with two pads, one proven end proves the other.
pub(super) fn single(pads: &[Pad]) -> Light {
    if let [a, b] = pads {
        let other = |end: End| match end {
            End::Anode => End::Cathode,
            End::Cathode => End::Anode,
        };
        let (anode, cathode) = match (a.end, b.end) {
            (Some(x), Some(y)) if x == y => return Light::default(),
            (Some(End::Anode), _) | (_, Some(End::Cathode)) => (a, b),
            (Some(End::Cathode), _) | (_, Some(End::Anode)) => (b, a),
            (None, None) => return Light::default(),
        };
        let mut out = light(anode, cathode);
        if a.end.is_some_and(|x| b.end == Some(other(x))) {
            return out;
        }
        out.end_from = a.end_from.or(b.end_from);
        return out;
    }
    match (only(pads, End::Anode, None), only(pads, End::Cathode, None)) {
        (Some(anode), Some(cathode)) => light(anode, cathode),
        _ => Light::default(),
    }
}

/// The lights of a part whose pins name two or more colors: a pair of pads for each color, or
/// one common pad and a pad for each color. `None` when the names do not give that.
pub(super) fn by_color(pads: &[Pad]) -> Option<Vec<Light>> {
    let colors: BTreeSet<LedColor> = pads.iter().filter_map(|p| p.color).collect();
    if colors.len() < 2 {
        return None;
    }
    let common: Vec<&Pad> = pads
        .iter()
        .filter(|p| p.color.is_none() && p.end.is_some())
        .collect();
    colors
        .into_iter()
        .map(|color| {
            let pair = (
                only(pads, End::Anode, Some(color)),
                only(pads, End::Cathode, Some(color)),
            );
            let mut out = if let (Some(anode), Some(cathode)) = pair {
                light(anode, cathode)
            } else {
                let [shared] = common.as_slice() else {
                    return None;
                };
                let mut own = pads.iter().filter(|p| p.color == Some(color));
                let own_pad = own.next()?;
                if own.next().is_some() || own_pad.end == shared.end {
                    return None;
                }
                match shared.end? {
                    End::Anode => light(shared, own_pad),
                    End::Cathode => light(own_pad, shared),
                }
            };
            out.color = Some(color);
            out.color_from = pads
                .iter()
                .find(|p| p.color == Some(color))
                .and_then(|p| p.color_from);
            Some(out)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pads(names: &[&str]) -> Vec<Pad> {
        let pads: Vec<PadNames> = names
            .iter()
            .enumerate()
            .map(|(i, name)| PadNames {
                number: i.to_string(),
                names: vec![((*name).to_string(), Source::Layout)],
            })
            .collect();
        read(&pads).unwrap()
    }

    #[test]
    fn numbers_prove_nothing_and_one_named_end_proves_the_other() {
        assert_eq!(single(&pads(&["1", "2"])).anode, None);
        assert_eq!(single(&pads(&["K", "2"])).anode.as_deref(), Some("1"));
        assert_eq!(single(&pads(&["1", "+"])).anode.as_deref(), Some("1"));
        assert_eq!(single(&pads(&["A", "A"])).anode, None);
    }

    #[test]
    fn a_common_anode_and_two_pairs() {
        let common = by_color(&pads(&["A", "R", "G", "B"])).unwrap();
        assert_eq!(common.len(), 3);
        assert!(common.iter().all(|l| l.anode.as_deref() == Some("0")));
        let pairs = by_color(&pads(&["RA", "RK", "GA", "GK"])).unwrap();
        assert_eq!(pairs[1].cathode.as_deref(), Some("3"));
        assert!(by_color(&pads(&["1", "R", "G"])).is_none());
    }
}
