//! Explicit courtyard destinations keep drawings without assigning a physical board role.
use crate::{Layer, LayerMap, Side};
use std::collections::BTreeSet;

impl LayerMap {
    /// The side an explicit courtyard destination gives, or `None` for another role. The inner
    /// `None` means that the user assigned no side; we do not guess one from the layer name.
    pub fn courtyard_side(role: &str) -> Option<Option<Side>> {
        match role {
            "courtyard" => Some(None),
            "courtyard-top" => Some(Some(Side::Top)),
            "courtyard-bottom" => Some(Some(Side::Bottom)),
            _ => None,
        }
    }

    /// Layers whose mapping explicitly keeps their artwork as a courtyard. We consult the source
    /// layers so exact-name and purpose entries have the same precedence as other destinations.
    pub fn retained_drawings(&self, layers: &[Layer]) -> BTreeSet<usize> {
        layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| self.role_of(layer).and_then(Self::courtyard_side).is_some())
            .map(|(index, _)| index)
            .collect()
    }
}
