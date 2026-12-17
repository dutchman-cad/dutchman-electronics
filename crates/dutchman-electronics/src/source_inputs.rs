//! Local compiler inputs for Sync. No package downloads or network resolution.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 10_000;
const MAX_DEPTH: usize = 64;

/// Whether a file is JSON by its extension, whatever its case (`BOARD.JSON` on a Windows or macOS
/// disk is the same file as `board.json`).
fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

fn portable(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(crate) fn relative(root: &Path, path: &Path) -> String {
    let a: Vec<_> = root.components().collect();
    let b: Vec<_> = path.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in a.iter().skip(common) {
        out.push("..");
    }
    for c in b.iter().skip(common) {
        out.push(c.as_os_str());
    }
    portable(&out)
}

fn resolve(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return std::fs::canonicalize(path).ok();
    }
    for ext in ["tsx", "ts", "jsx", "js", "json"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".{ext}"));
        let p = PathBuf::from(name);
        if p.is_file() {
            return std::fs::canonicalize(p).ok();
        }
    }
    for ext in ["tsx", "ts", "jsx", "js", "json"] {
        let p = path.join(format!("index.{ext}"));
        if p.is_file() {
            return std::fs::canonicalize(p).ok();
        }
    }
    None
}

// Tokenize just enough JavaScript to ignore comments and collect import/export/require
// specifiers. Strings are kept as tokens; punctuation separates identifiers.
fn tokens(source: &str) -> Vec<String> {
    let mut chars = source.chars().peekable();
    let mut result = Vec::new();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else if c == '\'' || c == '"' || c == '`' {
            let mut s = String::from("\"");
            while let Some(d) = chars.next() {
                if d == c {
                    break;
                }
                if d == '\\' {
                    if let Some(e) = chars.next() {
                        s.push(e);
                    }
                } else {
                    s.push(d);
                }
            }
            result.push(s);
        } else if c.is_alphanumeric() || c == '_' || c == '$' {
            let mut s = c.to_string();
            while chars
                .peek()
                .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
            {
                if let Some(d) = chars.next() {
                    s.push(d);
                }
            }
            result.push(s);
        } else if !c.is_whitespace() {
            result.push(c.to_string());
        }
    }
    result
}

fn imports(source: &str) -> Result<Vec<String>, String> {
    let ts = tokens(source);
    let mut result = Vec::new();
    for (i, t) in ts.iter().enumerate() {
        if matches!(t.as_str(), "import" | "from" | "require") {
            let mut next = ts.iter().skip(i.saturating_add(1));
            if let Some(n) = next.next() {
                if t == "from" && n == "(" {
                    continue;
                }
                let n = if n == "(" {
                    let value = next.next().map(String::as_str).unwrap_or("");
                    if !value.starts_with('"') || value.contains("${") {
                        return Err("computed import/require cannot be tracked completely; use a literal local import or link built Circuit JSON".into());
                    }
                    value
                } else {
                    n
                };
                if let Some(s) = n.strip_prefix('"') {
                    result.push(s.into());
                }
            }
        }
    }
    Ok(result)
}

struct Inputs {
    root: PathBuf,
    files: BTreeMap<PathBuf, &'static str>,
    aliases: Vec<(String, PathBuf)>,
    libraries: BTreeMap<String, (PathBuf, PathBuf)>,
    budget: usize,
    workspace_names: BTreeSet<String>,
}
impl Inputs {
    fn add(&mut self, path: PathBuf, role: &'static str) -> Result<(), String> {
        if self.files.len() >= MAX_FILES {
            return Err("too many source inputs".into());
        }
        self.files.entry(path).or_insert(role);
        Ok(())
    }
    fn json(&mut self, path: &Path, role: &'static str) -> Result<Value, String> {
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        self.add(path.clone(), role)?;
        serde_json::from_str(&jsonc(
            &String::from_utf8(self.read(&path)?).map_err(|e| e.to_string())?,
        ))
        .map_err(|e| format!("{}: {e}", path.display()))
    }
    fn read(&mut self, path: &Path) -> Result<Vec<u8>, String> {
        let data = crate::package::read_file(path)?;
        self.budget = self
            .budget
            .checked_sub(data.len())
            .ok_or("source input byte budget exceeded")?;
        Ok(data)
    }
    fn config(&mut self, path: &Path, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("tsconfig extends depth exceeded".into());
        }
        let v = self.json(path, "package")?;
        let dir = path.parent().unwrap_or(&self.root).to_path_buf();
        if let Some(parent) = field(&v, "extends").as_str() {
            let base = resolve(&dir.join(parent)).ok_or("cannot resolve tsconfig extends")?;
            self.config(&base, depth.saturating_add(1))?;
        }
        let base = dir.join(
            field(field(&v, "compilerOptions"), "baseUrl")
                .as_str()
                .unwrap_or("."),
        );
        if let Some(paths) = field(field(&v, "compilerOptions"), "paths").as_object() {
            for (key, values) in paths {
                for value in values
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    self.aliases.push((key.clone(), base.join(value)));
                }
            }
        }
        Ok(())
    }
    fn package(
        &mut self,
        dir: &Path,
        depth: usize,
        seen: &mut BTreeSet<PathBuf>,
    ) -> Result<(), String> {
        let dir = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
        if !seen.insert(dir.clone()) {
            return Ok(());
        }
        if depth > MAX_DEPTH {
            return Err("local package depth exceeded".into());
        }
        let v = self.json(&dir.join("package.json"), "package")?;
        if let Some(name) = field(&v, "name").as_str() {
            let main = field(&v, "source")
                .as_str()
                .or_else(|| field(&v, "module").as_str())
                .or_else(|| field(&v, "main").as_str())
                .or_else(|| field(field(&v, "exports"), ".").as_str())
                .unwrap_or("index");
            self.libraries
                .insert(name.into(), (dir.clone(), dir.join(main)));
        }
        if let Some(paths) = field(&v, "paths").as_object() {
            for (name, target) in paths {
                for target in target
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    self.aliases.push((name.clone(), dir.join(target)));
                }
            }
        }
        let workspaces = field(&v, "workspaces")
            .as_array()
            .or_else(|| field(field(&v, "workspaces"), "packages").as_array());
        for pattern in workspaces.into_iter().flatten().filter_map(Value::as_str) {
            let mut dirs = vec![dir.clone()];
            for part in pattern.split('/') {
                if part == "*" {
                    let mut expanded = Vec::new();
                    for root in dirs {
                        for entry in std::fs::read_dir(root)
                            .map_err(|e| e.to_string())?
                            .take(MAX_FILES.saturating_add(1))
                        {
                            let entry = entry.map_err(|e| e.to_string())?;
                            if expanded.len() >= MAX_FILES {
                                return Err("too many workspace folders".into());
                            }
                            if entry.path().is_dir() {
                                expanded.push(entry.path());
                            }
                        }
                    }
                    dirs = expanded;
                } else {
                    dirs = dirs.into_iter().map(|d| d.join(part)).collect();
                }
            }
            for workspace in dirs {
                if workspace.join("package.json").is_file() {
                    self.package(&workspace, depth.saturating_add(1), seen)?;
                }
            }
        }
        for group in ["dependencies", "devDependencies", "optionalDependencies"] {
            if let Some(deps) = field(&v, group).as_object() {
                for (name, version) in deps {
                    let Some(spec) = version.as_str() else {
                        continue;
                    };
                    let local = spec
                        .strip_prefix("file:")
                        .or_else(|| spec.strip_prefix("link:"))
                        .or_else(|| {
                            spec.strip_prefix("workspace:")
                                .filter(|s| s.starts_with('.'))
                        });
                    if let Some(local) = local {
                        let target = dir.join(local);
                        self.package(&target, depth.saturating_add(1), seen)?;
                        let target = std::fs::canonicalize(target).map_err(|e| e.to_string())?;
                        let p = self.json(&target.join("package.json"), "package")?;
                        let main = field(&p, "source")
                            .as_str()
                            .or_else(|| field(&p, "module").as_str())
                            .or_else(|| field(&p, "main").as_str())
                            .unwrap_or("index");
                        self.libraries
                            .insert(name.clone(), (target.clone(), target.join(main)));
                    } else if spec.starts_with("workspace:") && !self.libraries.contains_key(name) {
                        self.workspace_names.insert(name.clone());
                        // The project root stays the nearest package.json, but workspace
                        // definitions and sibling packages may live above it.
                        for ancestor in dir.ancestors().skip(1).take(MAX_DEPTH) {
                            let manifest = ancestor.join("package.json");
                            if !manifest.is_file() {
                                continue;
                            }
                            let parent = self.json(&manifest, "package")?;
                            if field(&parent, "workspaces").is_array()
                                || field(field(&parent, "workspaces"), "packages").is_array()
                            {
                                self.package(ancestor, depth.saturating_add(1), seen)?;
                                break;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn visit(
        &mut self,
        path: PathBuf,
        role: &'static str,
        depth: usize,
        seen: &mut BTreeSet<PathBuf>,
    ) -> Result<(), String> {
        if !seen.insert(path.clone()) {
            return Ok(());
        }
        if depth > MAX_DEPTH {
            return Err("source import depth exceeded".into());
        }
        self.add(path.clone(), role)?;
        if is_json(&path) {
            return Ok(());
        }
        let source = String::from_utf8(self.read(&path)?).map_err(|e| e.to_string())?;
        for name in imports(&source)? {
            let name = name.replace('\\', "/");
            let mut candidates = Vec::new();
            if name.starts_with('.') {
                candidates.push(path.parent().unwrap_or(&self.root).join(&name));
            }
            for (alias, target) in &self.aliases {
                if let Some((prefix, suffix)) = alias.split_once('*') {
                    if let Some(middle) = name
                        .strip_prefix(prefix)
                        .and_then(|s| s.strip_suffix(suffix))
                    {
                        candidates.push(PathBuf::from(portable(target).replace('*', middle)));
                    }
                } else if alias == &name {
                    candidates.push(target.clone());
                }
            }
            for (package, (root, main)) in &self.libraries {
                if name == *package {
                    candidates.push(main.clone());
                } else if let Some(suffix) = name.strip_prefix(&format!("{package}/")) {
                    candidates.push(root.join(suffix));
                }
            }
            if candidates.is_empty() {
                if self
                    .workspace_names
                    .iter()
                    .any(|p| name == *p || name.starts_with(&format!("{p}/")))
                {
                    return Err(format!(
                        "workspace import {name} has no local source mapping"
                    ));
                }
                continue;
            } // Registry package: lockfile owns it.
            let imported = candidates.iter().find_map(|p| resolve(p)).ok_or_else(|| {
                format!("cannot resolve local import {name} from {}", path.display())
            })?;
            self.visit(imported, "import", depth.saturating_add(1), seen)?;
        }
        Ok(())
    }
}

pub fn collect(entry: &Path) -> Result<Vec<Value>, String> {
    let entry = std::fs::canonicalize(entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let folder = entry.parent().ok_or("entry has no folder")?;
    let root = folder
        .ancestors()
        .find(|p| p.join("package.json").is_file())
        .unwrap_or(folder)
        .to_path_buf();
    let mut inputs = Inputs {
        root: root.clone(),
        files: BTreeMap::new(),
        aliases: Vec::new(),
        libraries: BTreeMap::new(),
        budget: board_model::MAX_INPUT_BYTES,
        workspace_names: BTreeSet::new(),
    };
    if crate::extension_of(&entry).as_deref() == Some("circuit.json") {
        inputs.add(entry, "circuit-json")?;
    } else {
        let package = root.join("package.json");
        if package.is_file() {
            inputs.package(&root, 0, &mut BTreeSet::new())?;
        }
        for lock in [
            "bun.lock",
            "bun.lockb",
            "package-lock.json",
            "yarn.lock",
            "pnpm-lock.yaml",
        ] {
            let path = root.join(lock);
            if path.is_file() {
                inputs.add(path, "lockfile")?;
            }
        }
        let config = root.join("tsconfig.json");
        if config.is_file() {
            inputs.config(&config, 0)?;
        }
        inputs.visit(entry, "entry", 0, &mut BTreeSet::new())?;
    }
    let mut result = Vec::new();
    for (path, role) in inputs.files.clone() {
        let bytes = inputs.read(&path)?;
        let mut row = json!({"path": relative(&root, &path), "sha256": format!("{:x}", Sha256::digest(&bytes)), "role": role});
        if !path.starts_with(&root) {
            if let Some(map) = row.as_object_mut() {
                map.insert("outside_project".into(), json!(true));
            }
        }
        result.push(row);
    }
    result.sort_by_key(|v| field(v, "path").as_str().unwrap_or("").to_string());
    Ok(result)
}

/// Fingerprint only the saved Circuit JSON, relative to the linked board's project.
#[cfg(feature = "tscircuit")]
pub(crate) fn circuit_json(entry: &Path, saved: &Path) -> Result<Vec<Value>, String> {
    let root = project_root(entry)?;
    let bytes = crate::package::read_file(saved)?;
    Ok(vec![
        json!({"path": relative(&root, saved), "sha256": format!("{:x}", Sha256::digest(&bytes)), "role": "circuit-json"}),
    ])
}

/// Shared project root for source tracking and tsci build output.
#[cfg(feature = "tscircuit")]
pub(crate) fn project_root(entry: &Path) -> Result<PathBuf, String> {
    let entry = std::fs::canonicalize(entry).map_err(|e| e.to_string())?;
    let dir = entry.parent().ok_or("entry has no folder")?;
    Ok(dir
        .ancestors()
        .find(|p| p.join("package.json").is_file())
        .unwrap_or(dir)
        .to_path_buf())
}

// tsconfig accepts comments and trailing commas. Preserve strings while removing both.
fn jsonc(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    if c == '\\' {
                        if let Some(c) = chars.next() {
                            out.push(c);
                        }
                    } else if c == '"' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push(c);
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                }
                out.push(' ');
            }
            ',' => {
                let next = chars.clone().find(|c| !c.is_whitespace());
                if !matches!(next, Some('}' | ']')) {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_recognized_in_any_case() {
        assert!(is_json(Path::new("a/board.json")));
        assert!(is_json(Path::new("a/BOARD.JSON")));
        assert!(!is_json(Path::new("a/board.json5")));
        assert!(!is_json(Path::new("a/json")));
    }

    #[test]
    fn portable_paths_use_forward_slashes() {
        assert_eq!(portable(Path::new("a\\b\\c.tsx")), "a/b/c.tsx");
        assert_eq!(portable(Path::new("a/b/c.tsx")), "a/b/c.tsx");
    }
    #[test]
    fn workspace_siblings_are_outside_the_nearest_package_root(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-sync-workspaces-{}", std::process::id()));
        std::fs::create_dir_all(root.join("packages/one"))?;
        std::fs::create_dir_all(root.join("packages/two"))?;
        std::fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"]}"#,
        )?;
        std::fs::write(
            root.join("packages/one/package.json"),
            r#"{"name":"one","dependencies":{"two":"workspace:*"}}"#,
        )?;
        std::fs::write(
            root.join("packages/two/package.json"),
            r#"{"name":"two","main":"index.ts"}"#,
        )?;
        std::fs::write(root.join("packages/two/index.ts"), "export const two = 2")?;
        let entry = root.join("packages/one/entry.tsx");
        std::fs::write(&entry, "import {two} from 'two'")?;
        let rows = collect(&entry)?;
        assert!(rows
            .iter()
            .any(|r| r["path"] == "../two/index.ts" && r["outside_project"] == true));
        assert!(rows
            .iter()
            .any(|r| r["path"] == "../../package.json" && r["outside_project"] == true));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn computed_imports_are_refused_instead_of_omitted() {
        assert!(imports("const x = import(path)").is_err());
        assert!(imports("const x = require(path)").is_err());
        assert!(imports("const x = Array.from([1, 2])").unwrap().is_empty());
        assert_eq!(
            imports("// import('ignored')\nexport { x } from './a'; const y = import('./b')")
                .unwrap(),
            vec!["./a", "./b"]
        );
    }
    #[test]
    fn imported_files_outside_paths_and_hash_changes() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-sync-{}", std::process::id()));
        let project = root.join("project");
        std::fs::create_dir_all(project.join("sub"))?;
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tscircuit-json/tests/boards");
        for file in ["package.json", "entry.tsx", "sub/component.tsx"] {
            std::fs::copy(fixtures.join("sync-project").join(file), project.join(file))?;
        }
        std::fs::copy(fixtures.join("outside.ts"), root.join("outside.ts"))?;
        let before = collect(&project.join("entry.tsx"))?;
        assert_eq!(before.len(), 4);
        assert!(before
            .iter()
            .any(|i| field(i, "path") == "../outside.ts" && field(i, "outside_project") == true));
        assert!(before
            .iter()
            .any(|i| field(i, "path") == "sub/component.tsx" && field(i, "role") == "import"));
        std::fs::write(
            project.join("sub/component.tsx"),
            "export const Component = 2",
        )?;
        let after = collect(&project.join("entry.tsx"))?;
        let hash = |rows: &[Value]| {
            rows.iter()
                .find(|i| field(i, "path") == "sub/component.tsx")
                .map(|i| field(i, "sha256").clone())
        };
        assert_ne!(hash(&before), hash(&after));
        assert!(before
            .iter()
            .all(|i| !Path::new(field(i, "path").as_str().unwrap()).is_absolute()));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn aliases_indexes_jsonc_and_local_packages_are_transitive(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-sync-alias-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src/child"))?;
        std::fs::create_dir_all(root.join("packages/local"))?;
        std::fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"],"dependencies":{"local":"workspace:*"}}"#,
        )?;
        std::fs::write(
            root.join("packages/local/package.json"),
            r#"{"name":"local","main":"index.ts"}"#,
        )?;
        std::fs::write(
            root.join("packages/local/index.ts"),
            "export const local = 1",
        )?;
        std::fs::write(root.join("tsconfig.json"), "{ // comment\n \"compilerOptions\": {\"baseUrl\":\".\",\"paths\":{\"@/*\":[\"src/*\"],},},}")?;
        std::fs::write(
            root.join("entry.tsx"),
            "import { x } from '@/child'; import {local} from 'local';",
        )?;
        std::fs::write(
            root.join("src/child/index.ts"),
            "export { data } from './data.json'",
        )?;
        std::fs::write(root.join("src/child/data.json"), "{}")?;
        let rows = collect(&root.join("entry.tsx"))?;
        for path in [
            "entry.tsx",
            "tsconfig.json",
            "package.json",
            "src/child/index.ts",
            "src/child/data.json",
            "packages/local/index.ts",
            "packages/local/package.json",
        ] {
            assert!(
                rows.iter().any(|row| row["path"] == path),
                "{path}: {rows:?}"
            );
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn json_has_only_itself_and_paths_use_slashes() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tscircuit-json/tests/boards/outline-only.circuit.json");
        let rows = collect(&path)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["path"], "outline-only.circuit.json");
        assert_eq!(rows[0]["role"], "circuit-json");
        assert_eq!(
            portable(Path::new(r"sub\component.tsx")),
            "sub/component.tsx"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        Ok(())
    }
}
