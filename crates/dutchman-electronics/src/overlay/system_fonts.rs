//! Local font discovery. We never export these files into a package.
use board_model::TextFont;
use std::io::Read;
use std::path::{Path, PathBuf};
use ttf_parser::Face;

/// Injectable roots; an empty list disables all system access.
#[derive(Clone, Default)]
pub struct SystemFonts {
    pub roots: Vec<PathBuf>,
}

impl SystemFonts {
    /// Native font folders, unless explicitly disabled for a reproducible run.
    pub fn native() -> Self {
        Self::from_environment(std::env::consts::OS, |key| std::env::var_os(key))
    }
    fn from_environment(os: &str, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Self {
        if env("DUTCHMAN_ELECTRONICS_SYSTEM_FONTS").is_some_and(|s| s == "none") {
            return Self::default();
        }
        let mut roots = Vec::new();
        let home = env("HOME").map(PathBuf::from);
        match os {
            "windows" => {
                if let Some(w) = env("WINDIR") {
                    roots.push(PathBuf::from(w).join("Fonts"));
                }
                if let Some(l) = env("LOCALAPPDATA") {
                    roots.push(
                        PathBuf::from(l)
                            .join("Microsoft")
                            .join("Windows")
                            .join("Fonts"),
                    );
                }
            }
            "macos" => {
                roots.extend([
                    PathBuf::from("/Library/Fonts"),
                    PathBuf::from("/System/Library/Fonts"),
                ]);
                if let Some(h) = home {
                    roots.push(h.join("Library").join("Fonts"));
                }
            }
            _ => {
                roots.extend([
                    PathBuf::from("/usr/share/fonts"),
                    PathBuf::from("/usr/local/share/fonts"),
                ]);
                if let Some(h) = home {
                    roots.extend([
                        h.join(".local").join("share").join("fonts"),
                        h.join(".fonts"),
                    ]);
                }
            }
        }
        Self { roots }
    }
    pub(super) fn find(&self, wanted: &TextFont) -> Option<LocalFace> {
        let TextFont::TrueType { name, bold, italic } = wanted else {
            return None;
        };
        let mut pending: Vec<_> = self
            .roots
            .iter()
            .take(32)
            .map(|p| (p.clone(), 0usize))
            .collect();
        let mut seen = 0usize;
        while let Some((dir, depth)) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut entries: Vec<_> = entries
                .take(20_000usize.saturating_sub(seen))
                .filter_map(Result::ok)
                .collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                seen = seen.saturating_add(1);
                if seen >= 20_000 {
                    return None;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() && depth < 6 {
                    pending.push((entry.path(), depth.saturating_add(1)));
                }
                if !kind.is_file() {
                    continue;
                }
                let path = entry.path();
                if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    ["ttf", "otf", "ttc"]
                        .iter()
                        .any(|x| e.eq_ignore_ascii_case(x))
                }) {
                    continue;
                }
                let Some(data) = read(&path) else {
                    continue;
                };
                for index in 0..ttf_parser::fonts_in_collection(&data).unwrap_or(1).min(64) {
                    let Ok(face) = Face::parse(&data, index) else {
                        continue;
                    };
                    let styles: Vec<_> = face
                        .names()
                        .into_iter()
                        .take(512)
                        .filter(|n| [2, 17].contains(&n.name_id))
                        .filter_map(|n| n.to_string())
                        .map(|s| s.to_ascii_lowercase())
                        .collect();
                    let face_bold = face.is_bold() || styles.iter().any(|s| s.contains("bold"));
                    let face_italic = face.is_italic()
                        || styles
                            .iter()
                            .any(|s| s.contains("italic") || s.contains("oblique"));
                    if face_bold != *bold || face_italic != *italic {
                        continue;
                    }
                    let found = face.names().into_iter().take(512).any(|n| {
                        [1, 4, 16].contains(&n.name_id)
                            && n.to_string().is_some_and(|s| s.eq_ignore_ascii_case(name))
                    });
                    if found {
                        return Some(LocalFace { path, data, index });
                    }
                }
            }
        }
        None
    }
}
fn read(path: &Path) -> Option<Vec<u8>> {
    const MAX: u64 = 16 << 20;
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX).then_some(bytes)
}
pub(super) struct LocalFace {
    pub path: PathBuf,
    pub data: Vec<u8>,
    pub index: u32,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn wanted(bold: bool, italic: bool) -> TextFont {
        TextFont::TrueType {
            name: "IBM Plex Sans".into(),
            bold,
            italic,
        }
    }
    #[test]
    fn local_families_styles_and_disabled_lookup() {
        let dir = std::env::temp_dir().join(format!("dutchman-fonts-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/social/fonts");
        for name in ["IBMPlexSans-Regular.ttf", "IBMPlexSans-SemiBold.ttf"] {
            std::fs::copy(source.join(name), dir.join("nested").join(name)).unwrap();
        }
        std::fs::write(dir.join("broken.ttf"), b"garbage").unwrap();
        let search = SystemFonts {
            roots: vec![dir.clone()],
        };
        let regular = search.find(&wanted(false, false)).unwrap();
        assert!(regular.path.ends_with("IBMPlexSans-Regular.ttf"));
        let bold = search.find(&wanted(true, false)).unwrap();
        assert!(bold.path.ends_with("IBMPlexSans-SemiBold.ttf"));
        assert!(search.find(&wanted(false, true)).is_none());
        assert!(SystemFonts::default().find(&wanted(false, false)).is_none());
        let missing = TextFont::TrueType {
            name: "A family we did not install".into(),
            bold: false,
            italic: false,
        };
        assert!(search.find(&missing).is_none());
        let off = SystemFonts::from_environment("linux", |key| {
            (key == "DUTCHMAN_ELECTRONICS_SYSTEM_FONTS").then(|| "none".into())
        });
        assert!(off.roots.is_empty());
        let windows = SystemFonts::from_environment("windows", |key| match key {
            "WINDIR" => Some("system".into()),
            "LOCALAPPDATA" => Some("user".into()),
            _ => None,
        });
        assert_eq!(
            windows.roots,
            vec![
                PathBuf::from("system").join("Fonts"),
                PathBuf::from("user")
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts")
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
