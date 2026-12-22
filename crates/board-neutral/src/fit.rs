//! What each part is and whether it is fitted: the fitted state, the part's properties, and the
//! board's assembly variants.
use std::collections::{BTreeMap, BTreeSet};

use board_model as b;
use dutchman_board_model as n;

use crate::dropped;

/// The component property that holds the kind of part the source names, such as `simple_resistor`.
pub const SOURCE_KIND: &str = "source_kind";

/// Fills a component's fitted state and properties from its source placement. The reader model
/// does not separate "marked as fitted" from "no such mark", so both become fitted.
pub(crate) fn part(source: &b::Placement, out: &mut n::Component) {
    out.fitted = Some(source.fitted);
    if !source.source_kind.is_empty() {
        out.properties
            .insert(SOURCE_KIND.into(), source.source_kind.clone());
    }
}

/// The designators with their component IDs. A part without a designator cannot be named.
fn designators(board: &b::Board) -> BTreeMap<&str, String> {
    let mut found = BTreeMap::new();
    for (i, c) in board.components.iter().enumerate() {
        if !c.designator.is_empty() {
            found
                .entry(c.designator.as_str())
                .or_insert_with(|| format!("component-{i}"));
        }
    }
    found
}

/// Writes the assembly variants as overrides by component ID. What names no part of the board,
/// or contradicts an earlier statement of the same variant, gets a note at its own path.
pub(crate) fn variants(board: &b::Board, out: &mut n::Board, doc: &mut n::Document) {
    let ids = designators(board);
    for (i, variant) in board.variants.iter().enumerate() {
        let path = format!("/variants/{i}");
        let mut overrides: BTreeMap<n::Id, n::VariantOverride> = BTreeMap::new();
        let mut missing = |field: String, designator: &str| {
            dropped(
                doc,
                &format!("{path}/{field}"),
                format!("The variant names {designator:?}, which the board does not have."),
            );
        };
        for (j, designator) in variant.not_fitted.iter().enumerate() {
            match ids.get(designator.as_str()) {
                Some(id) => overrides.entry(id.clone()).or_default().fitted = Some(false),
                None => missing(format!("not_fitted/{j}"), designator),
            }
        }
        // A part in both lists is not fitted: the reader model gives that list precedence.
        let absent: BTreeSet<&String> = variant.not_fitted.iter().collect();
        let mut both = Vec::new();
        for (j, designator) in variant.fitted.iter().enumerate() {
            match ids.get(designator.as_str()) {
                Some(_) if absent.contains(designator) => both.push(j),
                Some(id) => overrides.entry(id.clone()).or_default().fitted = Some(true),
                None => missing(format!("fitted/{j}"), designator),
            }
        }
        // The last value of a part wins, as it does when a package is made for the variant.
        let mut replaced = Vec::new();
        let mut last: BTreeMap<&str, usize> = BTreeMap::new();
        for (j, value) in variant.values.iter().enumerate() {
            match ids.get(value.designator.as_str()) {
                Some(id) => {
                    replaced.extend(last.insert(value.designator.as_str(), j));
                    overrides.entry(id.clone()).or_default().value = Some(value.comment.clone());
                }
                None => missing(format!("values/{j}"), &value.designator),
            }
        }
        for j in both {
            dropped(
                doc,
                &format!("{path}/fitted/{j}"),
                "The variant lists this part as fitted and as not fitted; not fitted wins.",
            );
        }
        for j in replaced {
            dropped(
                doc,
                &format!("{path}/values/{j}"),
                "The variant gives this part another value later; the last one wins.",
            );
        }
        out.variants.insert(
            format!("variant-{i}"),
            n::Variant {
                name: (!variant.name.is_empty()).then(|| variant.name.clone()),
                attributes: BTreeMap::new(),
                source_ref: None,
                locked: None,
                overrides,
            },
        );
    }
}
