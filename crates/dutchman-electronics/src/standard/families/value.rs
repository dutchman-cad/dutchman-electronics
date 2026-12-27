//! A generic footprint can carry the connector name in its value.
use super::{connect, Part, Standard};

impl<'a> Part<'a> {
    pub(super) fn with_name(&self, name: &str) -> Part<'a> {
        Part {
            letters: self.letters.clone(),
            footprint: name.to_ascii_lowercase(),
            led: false,
            pads: self.pads,
            drawn: self.drawn,
        }
    }
}

pub(in crate::standard) fn from_value(part: &Part<'_>, value: &str) -> Option<Standard> {
    if value.is_empty() || value.len() > 128 || !part.pads.iter().all(super::valid_pad) {
        return None;
    }
    if part.is_flat() {
        if !(4..=20).contains(&part.pads.len()) {
            return None;
        }
        let named = part.with_name(value);
        let key = named.key();
        if key.contains("microsd") {
            return super::card::socket(&named);
        }
        if part.pads.len() == 4 && (key.contains("d2pak") || key.contains("to263")) {
            return super::flat::tab(&named);
        }
    }
    if !(2..=24).contains(&part.pads.len())
        || !part.is_wired()
        || !part.pads.iter().all(|p| (0.7..=2.5).contains(&p.drill))
    {
        return None;
    }
    let name = value.to_ascii_lowercase();
    let compact: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    let count = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|word| {
            word.trim_start_matches('0')
                .strip_prefix("1x")?
                .parse::<usize>()
                .ok()
        })?;
    if !compact.contains("screwterminal") || count != part.pads.len() {
        return None;
    }
    let view = part.lined()?;
    let pitch = view.pitch()?;
    if !(2.5..=12.0).contains(&pitch)
        || !view
            .pads
            .windows(2)
            .all(|pair| matches!(pair,[a,b] if (b.x-a.x-pitch).abs()<0.1))
    {
        return None;
    }
    let named = part.with_name("screwterminal");
    Some(
        connect::terminals(&named)?
            .noting("We use the screw terminal value and assume a typical wire entry side."),
    )
}

pub(in crate::standard) fn pin_one(
    reader: &super::super::Recognizer<'_>,
    part: &board_model::Placement,
    require_unique: bool,
) -> Option<super::StdPad> {
    use board_model::CopperItem;
    let mut numbered = reader
        .pads
        .get(part.designator.as_str())?
        .iter()
        .filter(|item| {
            matches!(item,
                CopperItem::Pad { number: Some(n), .. }
                | CopperItem::PolygonPad { number: Some(n), .. } if n == "1"
            )
        });
    let pad = numbered.next()?;
    if require_unique && numbered.next().is_some() {
        return None;
    }
    Some(super::super::in_part_frame(pad, part))
}
