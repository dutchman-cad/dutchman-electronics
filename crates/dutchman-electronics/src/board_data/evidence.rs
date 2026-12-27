//! Where the neutral placement's names and values came from.
use super::{detect::Words, Source};
use board_model::Placement;

#[derive(Clone, Copy, Default)]
pub(super) enum Evidence {
    #[default]
    Layout,
    Ipc2581,
    Fritzing,
    Tscircuit,
}

impl Evidence {
    pub fn for_format(format: &str) -> Self {
        match format {
            "ipc2581" => Self::Ipc2581,
            "fritzing" => Self::Fritzing,
            "tscircuit_circuit_json" => Self::Tscircuit,
            _ => Self::Layout,
        }
    }

    pub fn value_source(self) -> Source {
        match self {
            Self::Ipc2581 => Source::PartsList,
            _ => Source::Layout,
        }
    }

    pub fn words(self, part: &Placement) -> Words<'_> {
        let mut words = Words {
            names: vec![&part.footprint],
            values: vec![&part.comment],
            ..Words::default()
        };
        match self {
            Self::Tscircuit => words.names.push(&part.source_kind),
            Self::Fritzing => words.values.extend(
                part.properties
                    .iter()
                    .filter(|(name, _)| name.eq_ignore_ascii_case("value"))
                    .map(|(_, value)| value.as_str()),
            ),
            _ => {}
        }
        words.colors.extend(
            part.properties
                .iter()
                .filter(|(name, _)| {
                    let name = name.to_ascii_lowercase();
                    name.contains("color") || name.contains("colour")
                })
                .map(|(_, value)| value.as_str()),
        );
        words
    }

    // IPC-2581 keeps the package name in the layout and the value and fields in the BOM.
    pub fn color_source(self, mut words: Words<'_>, proves: impl Fn(&Words<'_>) -> bool) -> Source {
        if !proves(&words) {
            return Source::Schematic;
        }
        if matches!(self, Self::Ipc2581) {
            words.values.clear();
            words.colors.clear();
            if !proves(&words) {
                return Source::PartsList;
            }
        }
        Source::Layout
    }
}
