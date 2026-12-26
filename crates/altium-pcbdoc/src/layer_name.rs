//! Comparison of layer names in text properties. Layer bytes and stack IDs still identify
//! objects' layers; display names and explicit layer mappings keep their original spelling.

/// A comparison key that ignores ASCII case and spaces. We keep punctuation and non-ASCII
/// letters: an unfamiliar spelling must not turn into a known layer by guessing.
pub(crate) fn normalized(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests;
