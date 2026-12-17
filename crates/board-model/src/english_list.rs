//! Consistent English lists for user-facing messages.

/// The conjunction before the last item of an English list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conjunction {
    And,
    Or,
}

/// Joins items with a serial comma for three or more items.
/// An empty list produces an empty string; two items need no comma.
pub fn english_list<S: AsRef<str>>(items: &[S], conjunction: Conjunction) -> String {
    let Some((last, rest)) = items.split_last() else {
        return String::new();
    };
    let mut result = String::new();
    for (i, item) in rest.iter().enumerate() {
        if i > 0 {
            result.push_str(", ");
        }
        result.push_str(item.as_ref());
    }
    if !rest.is_empty() {
        if rest.len() > 1 {
            result.push(',');
        }
        result.push_str(match conjunction {
            Conjunction::And => " and ",
            Conjunction::Or => " or ",
        });
    }
    result.push_str(last.as_ref());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_conjunctions_and_all_list_lengths() {
        for (conjunction, word) in [(Conjunction::And, "and"), (Conjunction::Or, "or")] {
            assert_eq!(english_list::<&str>(&[], conjunction), "");
            assert_eq!(english_list(&["a"], conjunction), "a");
            assert_eq!(
                english_list(&["a", "b"], conjunction),
                format!("a {word} b")
            );
            assert_eq!(
                english_list(&["a", "b", "c"], conjunction),
                format!("a, b, {word} c")
            );
            assert_eq!(
                english_list(&["a", "b", "c", "d"], conjunction),
                format!("a, b, c, {word} d")
            );
        }
    }

    #[test]
    fn preserves_item_text() {
        let items = [
            String::from("first part"),
            String::from("café"),
            String::from("3 more"),
        ];
        assert_eq!(
            english_list(&items, Conjunction::And),
            "first part, café, and 3 more"
        );
    }
}
