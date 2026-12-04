//! Explicit layer roles, resolved against the board's own layer table.
use crate::{Layer, LayerKind, Note, ReadError, Severity, Side};

/// Repeatable board-layer name and role pairs. Later entries win.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerMap(pub Vec<(String, String)>);

impl LayerMap {
    /// Parses one `layer = role` entry, bounding user-controlled allocations.
    pub fn push(&mut self, entry: &str) -> Result<(), String> {
        let (name, role) = entry.split_once('=').ok_or("expected layer = role")?;
        let (name, role) = (name.trim(), role.trim());
        if name.is_empty() || name.len() > 1024 || role.len() > 1024 || self.0.len() >= 1024 {
            return Err("layer mapping exceeds the name or entry limit".into());
        }
        if role_kind(role).is_none() && !role.strip_prefix("copper-").is_some_and(|s| !s.is_empty())
        {
            return Err(format!("unknown layer role {role}"));
        }
        self.0.push((name.into(), role.into()));
        Ok(())
    }

    /// Parses a small UTF-8 file with one entry per line; blank lines and `#` comments are allowed.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 64 * 1024 {
            return Err("layer map exceeds 65536 bytes".into());
        }
        let mut map = Self::default();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            map.push(line)?;
        }
        Ok(map)
    }

    /// Resolves every override before objects are read. Copper numbers are one-based stack order.
    pub fn resolve(
        &self,
        layers: &[Layer],
        notes: &mut Vec<Note>,
    ) -> Result<Vec<(usize, Layer)>, ReadError> {
        if self.0.len() > 1024 {
            return Err(ReadError::Invalid("too many layer mappings".into()));
        }
        let mut resolved: Vec<(usize, Layer)> = Vec::new();
        for (name, role) in &self.0 {
            let source = layers.iter().position(|l| l.name == *name).ok_or_else(|| {
                ReadError::Invalid(format!("layer mapping: no layer named {name}"))
            })?;
            let original = layers
                .get(source)
                .ok_or_else(|| ReadError::Invalid("missing mapped layer".into()))?;
            let mut target = original.clone();
            if let Some(copper) = role.strip_prefix("copper-") {
                let mut candidates: Vec<_> = layers
                    .iter()
                    .filter(|l| {
                        matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                            && l.position.is_some()
                    })
                    .collect();
                candidates.sort_by(|a, b| {
                    a.position
                        .map_or(0.0, |p| p.depth)
                        .total_cmp(&b.position.map_or(0.0, |p| p.depth))
                });
                let found = match copper.parse::<usize>() {
                    Ok(n) => n.checked_sub(1).and_then(|i| candidates.get(i).copied()),
                    Err(_) => layers.iter().find(|l| {
                        l.name == copper && matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    }),
                }
                .ok_or_else(|| {
                    ReadError::Invalid(format!("layer mapping: no copper layer {copper}"))
                })?;
                target.kind = LayerKind::Copper;
                target.side = found.side;
                target.position = found.position;
                if !matches!(original.kind, LayerKind::Copper | LayerKind::Plane) {
                    notes.push(Note { severity: Severity::Info, message: format!("{name} mapped to copper geometry with no net, no plating and no mask opening (mapping)") });
                }
            } else {
                let (kind, side) = role_kind(role)
                    .ok_or_else(|| ReadError::Invalid(format!("unknown layer role {role}")))?;
                target.kind = kind;
                target.side = side;
                target.position = None;
            }
            let description = match role.as_str() {
                "silkscreen-top" => "top silkscreen",
                "silkscreen-bottom" => "bottom silkscreen",
                "none" => "switched off",
                "mechanical" => "mechanical (left out)",
                other => other,
            };
            notes.push(Note {
                severity: Severity::Info,
                message: format!("{name} drawn as {description} (mapping)"),
            });
            resolved.retain(|(i, _)| *i != source);
            resolved.push((source, target));
        }
        Ok(resolved)
    }
}

fn role_kind(role: &str) -> Option<(LayerKind, Option<Side>)> {
    Some(match role {
        "silkscreen-top" => (LayerKind::Silkscreen, Some(Side::Top)),
        "silkscreen-bottom" => (LayerKind::Silkscreen, Some(Side::Bottom)),
        "mask-top" => (LayerKind::SolderMask, Some(Side::Top)),
        "mask-bottom" => (LayerKind::SolderMask, Some(Side::Bottom)),
        "paste-top" => (LayerKind::Paste, Some(Side::Top)),
        "paste-bottom" => (LayerKind::Paste, Some(Side::Bottom)),
        "mechanical" | "none" => (LayerKind::Other, None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_resolves_last_override() {
        assert!(LayerMap::parse("bad").is_err());
        assert!(LayerMap::parse("User.1=bad").is_err());
        let map = LayerMap::parse("# art\nUser.1=silkscreen-top\nUser.1=none").unwrap();
        let layer = Layer {
            name: "User.1".into(),
            kind: LayerKind::Other,
            side: None,
            position: None,
        };
        let mut notes = Vec::new();
        let result = map.resolve(&[layer], &mut notes).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].1.kind, LayerKind::Other);
        assert_eq!(notes.len(), 2);
        assert!(map.resolve(&[], &mut notes).is_err());
    }
}
