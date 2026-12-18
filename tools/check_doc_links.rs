//! Check repository documentation links without network access.
//! Run with `cargo test -p board-model --test doc_links`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn documents(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read documentation directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "md")
                || path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with("README.txt"))
            {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(root).expect("repository directory") {
        let path = entry.expect("directory entry").path();
        if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
    for dir in ["docs", "crates", "tools"] {
        walk(&root.join(dir), &mut out);
    }
    out.sort();
    out
}

fn prose(text: &str) -> String {
    let mut fence = None;
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            if fence == Some(marker) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_none() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn anchors(text: &str) -> HashSet<String> {
    let mut result = HashSet::new();
    let mut counts = HashMap::new();
    for line in prose(text).lines() {
        // An HTML anchor, such as `<a id="L01"></a>`, is a link target too.
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("<a id=\"") {
            let Some((id, tail)) = after.split_once('"') else {
                break;
            };
            result.insert(id.to_owned());
            rest = tail;
        }
        let line = line.trim_start();
        if !line.starts_with('#') {
            continue;
        }
        let title = line
            .trim_start_matches('#')
            .trim()
            .trim_end_matches('#')
            .trim();
        let slug: String = title
            .to_lowercase()
            .chars()
            .filter_map(|c| {
                if c.is_alphanumeric() || c == '_' || c == '-' {
                    Some(c)
                } else if c.is_whitespace() {
                    Some('-')
                } else {
                    None
                }
            })
            .collect();
        let count = counts.entry(slug.clone()).or_insert(0);
        result.insert(if *count == 0 {
            slug
        } else {
            format!("{slug}-{count}")
        });
        *count += 1;
    }
    result
}

fn links(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let text = prose(text);
    let mut rest = text.as_str();
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        let mut depth = 0;
        let end = rest.char_indices().find_map(|(i, c)| match c {
            '(' => {
                depth += 1;
                None
            }
            ')' if depth == 0 => Some(i),
            ')' => {
                depth -= 1;
                None
            }
            _ => None,
        });
        let Some(end) = end else { break };
        let target = rest[..end].trim();
        result.push(if target.starts_with('<') {
            target
                .split('>')
                .next()
                .unwrap()
                .trim_start_matches('<')
                .to_owned()
        } else {
            target.split_whitespace().next().unwrap_or("").to_owned()
        });
        rest = &rest[end + 1..];
    }
    // Reference definitions also cover images and collapsed references.
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            if let Some((_, target)) = line.split_once("]:") {
                result.push(
                    target
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_matches(['<', '>'])
                        .to_owned(),
                );
            }
        }
    }
    result
}

fn decode(target: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = target.bytes();
    while let Some(c) = chars.next() {
        if c == b'%' {
            let hex: String = chars.by_ref().take(2).map(char::from).collect();
            bytes.push(u8::from_str_radix(&hex, 16).expect("valid URL escape"));
        } else {
            bytes.push(c);
        }
    }
    String::from_utf8(bytes).expect("UTF-8 link")
}

fn broken(root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    for file in documents(root) {
        let text = fs::read_to_string(&file).expect("UTF-8 documentation");
        for link in links(&text) {
            if link.contains(':') || link.starts_with("//") || link.is_empty() {
                continue;
            }
            let (path, anchor) = link.split_once('#').unwrap_or((&link, ""));
            let path = decode(path.split('?').next().unwrap());
            let target = if path.is_empty() {
                file.clone()
            } else if path.starts_with('/') {
                root.join(path.trim_start_matches('/'))
            } else {
                file.parent().unwrap().join(path)
            };
            let reason = if !target.exists() {
                Some("missing path")
            } else if !anchor.is_empty()
                && target.extension().is_some_and(|e| e == "md")
                && !anchors(&fs::read_to_string(&target).expect("link target"))
                    .contains(&decode(anchor))
            {
                Some("missing heading")
            } else {
                None
            };
            if let Some(reason) = reason {
                errors.push(format!(
                    "{}: {link}: {reason}",
                    file.strip_prefix(root).unwrap().display()
                ));
            }
        }
    }
    errors
}

#[test]
fn repository_documentation_links_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let errors = broken(&root);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn parses_links_and_duplicate_heading_anchors() {
    assert_eq!(
        links("[a](a.md#hi) ![b](<b c.png>) [c](a(b).md)\n[x]: ref.md\n```\n[x](ignored)\n```"),
        ["a.md#hi", "b c.png", "a(b).md", "ref.md"]
    );
    assert_eq!(
        anchors("# Hello, `world`!\n## Hello, world!\n```\n# ignored\n```"),
        HashSet::from(["hello-world".to_owned(), "hello-world-1".to_owned()])
    );
    assert_eq!(
        anchors("| <a id=\"L01\"></a>L01 | x |\n```\n<a id=\"no\"></a>\n```"),
        HashSet::from(["L01".to_owned()])
    );
    assert_eq!(decode("a%20b"), "a b");
}
