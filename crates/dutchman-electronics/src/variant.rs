//! Applies assembly choices before model resolution and text drawing.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{Board, LayerKind, Note, Severity};

pub(crate) fn apply(board: &mut Board, choice: Option<&str>) -> Result<Vec<Note>, String> {
    let names: Vec<_> = board.variants.iter().map(|v| v.name.as_str()).collect();
    let variant = choice
        .map(|name| {
            board
                .variants
                .iter()
                .find(|v| v.name == name)
                .ok_or_else(|| {
                    let available = if names.is_empty() {
                        "the board has none".to_string()
                    } else {
                        format!("available variants: {}", names.join(", "))
                    };
                    format!("unknown variant {name:?}; {available}")
                })
        })
        .transpose()?;
    let mut notes = Vec::new();
    let mut say = |severity, message| notes.push(Note { severity, message });
    let designators: BTreeSet<_> = board.components.iter().map(|p| &p.designator).collect();
    for variant in &board.variants {
        let missing: BTreeSet<_> = variant
            .not_fitted
            .iter()
            .chain(&variant.fitted)
            .chain(variant.values.iter().map(|v| &v.designator))
            .filter(|d| !designators.contains(d))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            say(
                Severity::Warning,
                format!(
                    "variant \"{}\" names {} that the board does not have",
                    variant.name,
                    missing.into_iter().collect::<Vec<_>>().join(", ")
                ),
            );
        }
    }
    if choice.is_none() && !names.is_empty() {
        say(
            Severity::Info,
            format!(
                "Available variants: {}; the base design was converted",
                names.join(", ")
            ),
        );
    }
    if variant.is_none() && board.components.iter().all(|p| p.fitted) {
        return Ok(notes);
    }
    let not_fitted: BTreeSet<_> = variant.into_iter().flat_map(|v| &v.not_fitted).collect();
    let fitted: BTreeSet<_> = variant.into_iter().flat_map(|v| &v.fitted).collect();
    let conflicts: Vec<_> = not_fitted
        .intersection(&fitted)
        .map(|s| s.as_str())
        .collect();
    if !conflicts.is_empty() {
        say(
            Severity::Warning,
            format!(
                "Variant {} lists parts as both fitted and not fitted; not fitted wins: {}",
                choice.unwrap_or_default(),
                conflicts.join(", ")
            ),
        );
    }
    let values: BTreeMap<_, _> = variant
        .into_iter()
        .flat_map(|v| &v.values)
        .map(|v| (&v.designator, &v.comment))
        .collect();
    let mut omitted = Vec::new();
    let mut stale = BTreeSet::new();
    let mut mapping = Vec::with_capacity(board.components.len());
    let mut next = 0usize;
    for (index, part) in board.components.iter_mut().enumerate() {
        let absent = not_fitted.contains(&part.designator)
            || (!part.fitted && !fitted.contains(&part.designator));
        if absent {
            omitted.push(part.designator.clone());
            mapping.push(None);
            continue;
        }
        mapping.push(Some(next));
        next = next.saturating_add(1);
        if let Some(value) = values
            .get(&part.designator)
            .filter(|v| **v != &part.comment)
        {
            // We use this heuristic only where text was expanded before apply (KiCad
            // today). We retain and report the base value; unresolved references follow
            // the new comment later. Short or numeric comments are too ambiguous.
            if board.texts.iter().any(|t| {
                t.component == Some(index)
                    && board
                        .layers
                        .get(t.layer)
                        .is_some_and(|l| l.kind == LayerKind::Silkscreen)
                    && part.comment.chars().count() >= 2
                    && !part.comment.chars().all(|c| c.is_ascii_digit())
                    && t.content.contains(&part.comment)
            }) {
                stale.insert(part.designator.clone());
            }
            part.comment.clone_from(value);
        }
    }
    board.texts.retain_mut(|text| {
        let Some(old) = text.component else {
            return true;
        };
        let new = mapping.get(old).copied().flatten();
        if new.is_none() {
            return false;
        }
        text.component = new;
        true
    });
    let mut indices = mapping.into_iter();
    board
        .components
        .retain(|_| indices.next().flatten().is_some());
    if !omitted.is_empty() {
        let context = choice.map_or_else(
            || "(do not populate)".to_string(),
            |v| format!("in variant {v:?}"),
        );
        say(
            Severity::Info,
            format!("Not fitted {context}: {}", omitted.join(", ")),
        );
    }
    if !stale.is_empty() {
        say(
            Severity::Info,
            format!(
                "Drawn silkscreen text keeps the base value for: {}",
                stale.into_iter().collect::<Vec<_>>().join(", ")
            ),
        );
    }
    Ok(notes)
}

#[cfg(all(test, feature = "altium"))]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use board_model::{InputFormat, Variant};

    fn board() -> Board {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/variants-project");
        let mut board = altium_pcbdoc::Altium
            .read(&std::fs::read(path.join("variants-board.PcbDoc")).unwrap())
            .unwrap()
            .board;
        let project = altium_pcbdoc::project::read(
            &std::fs::read(path.join("variants-project.PrjPcb")).unwrap(),
        )
        .unwrap();
        board.variants = project.variants;
        // The test board shows designators; add a comment reference to exercise drawing
        // with the same placement and the documented R1 value.
        let r1 = board
            .components
            .iter()
            .position(|p| p.designator == "R1")
            .unwrap();
        let mut comment = board
            .texts
            .iter()
            .find(|t| t.component == Some(r1))
            .unwrap()
            .clone();
        comment.content = ".Comment".into();
        board.texts.push(comment);
        board
    }

    #[test]
    fn alt_changes_the_comment_before_special_strings_are_drawn() {
        let mut b = board();
        apply(&mut b, Some("Alt")).unwrap();
        assert_eq!(
            b.components
                .iter()
                .find(|p| p.designator == "R1")
                .unwrap()
                .comment,
            "22k"
        );
        altium_pcbdoc::special_strings::resolve_texts(&mut b, &[]);
        assert!(b.texts.iter().any(|t| t.content == "22k"));
    }

    #[test]
    fn omitted_silk_is_removed_and_remaining_owners_are_remapped() {
        let mut b = board();
        // Put R1 first to exercise remapping when the first component is omitted.
        if b.components.first().unwrap().designator != "R1" {
            b.components.swap(0, 1);
            for text in &mut b.texts {
                text.component = text.component.map(|i| if i == 0 { 1 } else { 0 });
            }
        }
        b.variants.push(Variant {
            name: "First out".into(),
            not_fitted: vec!["R1".into()],
            fitted: vec!["R1".into()],
            ..Variant::default()
        });
        let notes = apply(&mut b, Some("First out")).unwrap();
        assert!(notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains("not fitted wins: R1")));
        assert_eq!(b.components.len(), 1);
        assert_eq!(b.components[0].designator, "R2");
        altium_pcbdoc::special_strings::resolve_texts(&mut b, &[]);
        assert!(b
            .texts
            .iter()
            .any(|t| t.content == "R2" && t.component == Some(0)));
        assert!(!b
            .texts
            .iter()
            .any(|t| t.content == "R1" || t.content == "10k"));
    }

    #[test]
    fn already_expanded_silk_keeps_its_value_with_one_note() {
        let mut b = board();
        altium_pcbdoc::special_strings::resolve_texts(&mut b, &[]);
        let notes = apply(&mut b, Some("Alt")).unwrap();
        assert!(b.texts.iter().any(|t| t.content == "10k"));
        assert_eq!(
            notes
                .iter()
                .filter(|n| n.message == "Drawn silkscreen text keeps the base value for: R1")
                .count(),
            1
        );
    }

    #[test]
    fn no_variants_gives_a_clear_error_and_base_is_unchanged() {
        let mut b = board();
        b.variants.clear();
        let original = b.clone();
        assert!(apply(&mut b, None).unwrap().is_empty());
        assert_eq!(b, original);
        assert_eq!(
            apply(&mut b, Some("Lite")).unwrap_err(),
            "unknown variant \"Lite\"; the board has none"
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod shared_tests {
    use super::*;
    use board_model::{Variant, VariantValue};

    #[test]
    fn every_variant_warns_once_for_all_missing_designators() {
        for choice in [None, Some("Missing")] {
            let mut board = Board {
                variants: vec![
                    Variant {
                        name: "Missing".into(),
                        not_fitted: vec!["R9".into(), "R9".into()],
                        fitted: vec!["R8".into(), "R9".into()],
                        values: vec![VariantValue {
                            designator: "R7".into(),
                            comment: "22k".into(),
                        }],
                    },
                    Variant {
                        name: "Other".into(),
                        not_fitted: vec!["R6".into()],
                        ..Variant::default()
                    },
                ],
                ..Board::default()
            };
            let notes = apply(&mut board, choice).unwrap();
            let warnings: Vec<_> = notes
                .iter()
                .filter(|n| n.severity == Severity::Warning)
                .map(|n| n.message.as_str())
                .filter(|s| s.starts_with("variant "))
                .collect();
            assert_eq!(
                warnings,
                [
                    "variant \"Missing\" names R7, R8, R9 that the board does not have",
                    "variant \"Other\" names R6 that the board does not have",
                ]
            );
        }
    }

    #[cfg(feature = "kicad")]
    fn kicad_board() -> Board {
        use board_model::InputFormat;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/boards/k10-dnp.kicad_pcb");
        kicad_pcb::KiCad
            .read(&std::fs::read(path).unwrap())
            .unwrap()
            .board
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn dnp_texts_on_all_layers_are_removed_and_other_owners_are_remapped() {
        let mut board = kicad_board();
        // Give a do-not-populate part one text on a silkscreen layer and one elsewhere, so both
        // kinds of owned text are exercised whatever the fixture itself holds.
        let dnp = board.components.iter().position(|p| !p.fitted).unwrap();
        let silk = board
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Silkscreen)
            .unwrap();
        let other = board
            .layers
            .iter()
            .position(|l| l.kind != LayerKind::Silkscreen)
            .unwrap();
        let template = board.texts[0].clone();
        for layer in [silk, other] {
            let mut text = template.clone();
            text.layer = layer;
            text.component = Some(dnp);
            board.texts.push(text);
        }
        let expected: Vec<_> = board
            .texts
            .iter()
            .filter(|t| t.component.is_none_or(|i| board.components[i].fitted))
            .map(|t| {
                (
                    t.clone(),
                    t.component.map(|i| board.components[i].designator.clone()),
                )
            })
            .collect();
        let omitted: Vec<_> = board
            .texts
            .iter()
            .filter(|t| t.component.is_some_and(|i| !board.components[i].fitted))
            .collect();
        assert!(omitted
            .iter()
            .any(|t| board.layers[t.layer].kind == LayerKind::Silkscreen));
        assert!(omitted
            .iter()
            .any(|t| board.layers[t.layer].kind != LayerKind::Silkscreen));
        apply(&mut board, None).unwrap();
        assert_eq!(board.texts.len(), expected.len());
        for (actual, (mut text, owner)) in board.texts.iter().zip(expected) {
            text.component = owner.map(|name| {
                board
                    .components
                    .iter()
                    .position(|p| p.designator == name)
                    .unwrap()
            });
            assert_eq!(actual, &text);
        }
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn short_and_numeric_comments_do_not_trigger_the_expanded_text_heuristic() {
        for comment in ["", "R", "1", "123", "10k"] {
            let mut board = kicad_board();
            // A part that stays fitted, so it is still there after `apply`.
            let at = board.components.iter().position(|p| p.fitted).unwrap();
            let name = board.components[at].designator.clone();
            board.components[at].comment = comment.into();
            let silk = board
                .layers
                .iter()
                .position(|l| l.kind == LayerKind::Silkscreen)
                .unwrap();
            let mut text = board.texts[0].clone();
            text.layer = silk;
            text.component = Some(at);
            text.content = format!("{name} {comment}");
            board.texts.push(text);
            board.variants = vec![Variant {
                name: "Change".into(),
                values: vec![VariantValue {
                    designator: name.clone(),
                    comment: "22k".into(),
                }],
                ..Variant::default()
            }];
            let notes = apply(&mut board, Some("Change")).unwrap();
            let expected = format!("Drawn silkscreen text keeps the base value for: {name}");
            assert_eq!(
                notes.iter().any(|n| n.message == expected),
                comment == "10k"
            );
            let part = board
                .components
                .iter()
                .find(|p| p.designator == name)
                .unwrap();
            assert_eq!(part.comment, "22k");
        }
    }
}
