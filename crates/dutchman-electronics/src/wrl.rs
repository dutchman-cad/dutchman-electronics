//! VRML97 subset derived from ISO/IEC 14772-1:1997, clauses 4, 5, 6 and Annex A.
//! ImageTexture resources use the shared downloader. Definitions reference an arena.
use crate::obj::Obj;
use std::collections::{BTreeMap, BTreeSet};

const MAX_TOKENS: usize = 1_000_000;
const MAX_DEPTH: usize = 64;

#[derive(Debug)]
enum Value<'a> {
    Numbers(Vec<f64>),
    Nodes(Vec<usize>),
    Word(&'a str),
}
#[derive(Debug)]
struct Node<'a> {
    kind: &'a str,
    fields: BTreeMap<&'a str, Value<'a>>,
}
impl Node<'_> {
    fn numbers<const N: usize>(&self, name: &str, default: [f64; N]) -> Result<[f64; N], String> {
        match self.fields.get(name) {
            None => Ok(default),
            Some(Value::Numbers(v)) => v
                .as_slice()
                .try_into()
                .map_err(|_| format!("WRL invalid {name}")),
            _ => Err(format!("WRL invalid {name}")),
        }
    }
    fn nodes(&self, name: &str) -> Result<&[usize], String> {
        match self.fields.get(name) {
            None => Ok(&[]),
            Some(Value::Nodes(v)) => Ok(v),
            _ => Err(format!("WRL invalid node field {name}")),
        }
    }
}
struct Parser<'a> {
    tokens: Vec<&'a str>,
    pos: usize,
    nodes: Vec<Node<'a>>,
    defs: BTreeMap<&'a str, usize>,
    notes: BTreeSet<String>,
    vertices: usize,
    definitions: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> &'a str {
        self.tokens.get(self.pos).copied().unwrap_or("")
    }
    fn take(&mut self) -> Result<&'a str, String> {
        let t = self
            .tokens
            .get(self.pos)
            .copied()
            .ok_or("WRL truncated input")?;
        self.pos = self.pos.saturating_add(1);
        Ok(t)
    }
    fn want(&mut self, expected: &str) -> Result<(), String> {
        if self.take()? == expected {
            Ok(())
        } else {
            Err(format!("WRL expected {expected}"))
        }
    }
    fn note(&mut self, what: String) -> Result<(), String> {
        self.notes.insert(format!("WRL: {what} omitted"));
        if self.notes.len() > 128 {
            return Err("WRL too many unsupported features".into());
        }
        Ok(())
    }
    fn balanced(&mut self) -> Result<(), String> {
        let first = self.take()?;
        let mut ends = vec![match first {
            "[" => "]",
            "{" => "}",
            _ => return Err("WRL expected block".into()),
        }];
        while let Some(end) = ends.last().copied() {
            match self.take()? {
                "[" => ends.push("]"),
                "{" => ends.push("}"),
                t @ ("}" | "]") => {
                    if t != end {
                        return Err("WRL mismatched block".into());
                    }
                    ends.pop();
                }
                _ => {}
            }
            if ends.len() > MAX_DEPTH {
                return Err("WRL nesting limit".into());
            }
        }
        Ok(())
    }
    fn prototype(&mut self) -> Result<(), String> {
        let kind = self.take()?;
        self.take()?;
        self.balanced()?;
        if kind == "PROTO" || self.peek() == "[" {
            self.balanced()?;
        } else {
            self.take()?;
        }
        self.note(format!("{kind} declaration"))
    }
    fn route(&mut self) -> Result<(), String> {
        self.want("ROUTE")?;
        self.take()?;
        self.want("TO")?;
        self.take()?;
        self.note("ROUTE animation".into())
    }
    fn node(&mut self, depth: usize) -> Result<Option<usize>, String> {
        if depth > MAX_DEPTH {
            return Err("WRL nesting limit".into());
        }
        if self.peek() == "NULL" {
            self.take()?;
            return Ok(None);
        }
        if self.peek() == "USE" {
            self.take()?;
            let name = self.take()?;
            return self
                .defs
                .get(name)
                .copied()
                .map(Some)
                .ok_or("WRL unknown or cyclic USE".into());
        }
        let name = if self.peek() == "DEF" {
            self.take()?;
            self.definitions = self.definitions.saturating_add(1);
            if self.definitions > 4096 {
                return Err("WRL DEF limit".into());
            }
            Some(self.take()?)
        } else {
            None
        };
        let kind = self.take()?;
        let supported = matches!(
            kind,
            "Transform"
                | "Group"
                | "Shape"
                | "Appearance"
                | "Material"
                | "IndexedFaceSet"
                | "Coordinate"
                | "TextureCoordinate"
                | "ImageTexture"
        );
        let mut fields = BTreeMap::new();
        if !supported {
            self.balanced()?;
            self.note(format!("node {kind}"))?;
        } else {
            self.want("{")?;
            while self.peek() != "}" {
                if matches!(self.peek(), "PROTO" | "EXTERNPROTO") {
                    self.prototype()?;
                    continue;
                }
                if self.peek() == "ROUTE" {
                    self.route()?;
                    continue;
                }
                let field = self.take()?;
                let value = self.value(depth.saturating_add(1))?;
                let kept = matches!(
                    (kind, field),
                    (
                        "Transform",
                        "translation"
                            | "rotation"
                            | "scale"
                            | "center"
                            | "scaleOrientation"
                            | "children"
                    ) | ("Group", "children")
                        | ("Shape", "geometry" | "appearance")
                        | ("Appearance", "material" | "texture")
                        | ("Material", "diffuseColor")
                        | (
                            "IndexedFaceSet",
                            "coord"
                                | "coordIndex"
                                | "ccw"
                                | "convex"
                                | "texCoord"
                                | "texCoordIndex"
                        )
                        | ("Coordinate" | "TextureCoordinate", "point")
                        | ("ImageTexture", "url" | "repeatS" | "repeatT")
                );
                if !kept {
                    self.note(format!("{kind}.{field}"))?;
                }
                if fields.insert(field, value).is_some() {
                    return Err("WRL duplicate field".into());
                }
            }
            self.want("}")?;
        }
        if kind == "Coordinate" {
            let Some(Value::Numbers(points)) = fields.get("point") else {
                return Err("WRL missing Coordinate.point".into());
            };
            if !points.len().is_multiple_of(3) {
                return Err("WRL incomplete coordinate".into());
            }
            self.vertices = self.vertices.saturating_add(points.len() / 3);
            if self.vertices > 100_000 {
                return Err("WRL exceeds 100000 vertices".into());
            }
        }
        if self.nodes.len() >= 100_000 {
            return Err("WRL node limit".into());
        }
        let id = self.nodes.len();
        self.nodes.push(Node { kind, fields });
        if let Some(name) = name {
            self.defs.insert(name, id);
        }
        Ok(Some(id))
    }
    fn value(&mut self, depth: usize) -> Result<Value<'a>, String> {
        let list = self.peek() == "[";
        if list {
            self.take()?;
        }
        let mut numbers = Vec::new();
        let mut nodes = Vec::new();
        if matches!(self.peek(), "TRUE" | "FALSE") || self.peek().starts_with('"') {
            if list {
                let first = self.peek();
                self.balanced_value_list()?;
                return Ok(Value::Word(first));
            }
            return Ok(Value::Word(self.take()?));
        }
        if number(self.peek()).is_ok() {
            while let Ok(v) = number(self.peek()) {
                if !v.is_finite() || v.abs() > 1e6 {
                    return Err("WRL invalid number".into());
                }
                self.take()?;
                numbers.push(v);
            }
            if list {
                self.want("]")?;
            }
            return Ok(Value::Numbers(numbers));
        }
        while !list || self.peek() != "]" {
            if matches!(self.peek(), "PROTO" | "EXTERNPROTO") {
                self.prototype()?;
            } else if let Some(id) = self.node(depth)? {
                nodes.push(id);
            }
            if !list {
                break;
            }
        }
        if list {
            self.want("]")?;
        }
        Ok(Value::Nodes(nodes))
    }
    fn balanced_value_list(&mut self) -> Result<(), String> {
        while self.peek().starts_with('"') {
            self.take()?;
        }
        self.want("]")
    }
    fn get(&self, id: usize) -> Result<&Node<'a>, String> {
        self.nodes
            .get(id)
            .ok_or("WRL invalid node reference".into())
    }
    fn child(&self, id: usize, field: &str) -> Result<Option<usize>, String> {
        let ids = self.get(id)?.nodes(field)?;
        if ids.len() > 1 {
            return Err("WRL multiple nodes in SFNode".into());
        }
        Ok(ids.first().copied())
    }
}

fn number(word: &str) -> Result<f64, std::num::ParseFloatError> {
    let (negative, rest) = if let Some(rest) = word.strip_prefix('-') {
        (true, rest)
    } else {
        (false, word.strip_prefix('+').unwrap_or(word))
    };
    if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return Ok(f64::from(v) * if negative { -1. } else { 1. });
        }
    }
    word.parse()
}

fn lex(source: &str) -> Result<Vec<&str>, String> {
    let mut tokens = Vec::new();
    let mut iter = source.char_indices().peekable();
    while let Some((start, c)) = iter.next() {
        if c.is_whitespace() || c == ',' {
            continue;
        }
        if c == '#' {
            for (_, c) in iter.by_ref() {
                if c == '\n' || c == '\r' {
                    break;
                }
            }
            continue;
        }
        let mut end = start.saturating_add(c.len_utf8());
        if c == '"' {
            let mut escaped = false;
            let mut closed = false;
            for (i, c) in iter.by_ref() {
                end = i.saturating_add(c.len_utf8());
                if c == '"' && !escaped {
                    closed = true;
                    break;
                }
                escaped = c == '\\' && !escaped;
            }
            if !closed {
                return Err("WRL unterminated string".into());
            }
        } else if !matches!(c, '{' | '}' | '[' | ']') {
            while let Some(&(i, c)) = iter.peek() {
                if c.is_whitespace() || matches!(c, ',' | '#' | '{' | '}' | '[' | ']' | '"') {
                    break;
                }
                iter.next();
                end = i.saturating_add(c.len_utf8());
            }
        }
        if end.saturating_sub(start) > 65536 || tokens.len() >= MAX_TOKENS {
            return Err("WRL token limit".into());
        }
        tokens.push(source.get(start..end).ok_or("WRL invalid token")?);
    }
    Ok(tokens)
}

fn rotate(p: [f64; 3], axis: [f64; 4], inverse: bool) -> Result<[f64; 3], String> {
    let [x, y, z, angle] = axis;
    if angle == 0.0 {
        return Ok(p);
    }
    let len = x.hypot(y).hypot(z);
    if len < 1e-12 {
        return Err("WRL zero rotation axis".into());
    }
    let [x, y, z] = [x / len, y / len, z / len];
    let (s, c) = (if inverse { -angle } else { angle }).sin_cos();
    let [a, b, d] = p;
    let dot = x * a + y * b + z * d;
    Ok([
        a * c + (y * d - z * b) * s + x * dot * (1. - c),
        b * c + (z * a - x * d) * s + y * dot * (1. - c),
        d * c + (x * b - y * a) * s + z * dot * (1. - c),
    ])
}
fn transform(mut p: [f64; 3], n: &Node<'_>) -> Result<[f64; 3], String> {
    let center = n.numbers("center", [0.; 3])?;
    let sr = n.numbers("scaleOrientation", [0., 0., 1., 0.])?;
    for (v, c) in p.iter_mut().zip(center) {
        *v -= c;
    }
    p = rotate(p, sr, true)?;
    for (v, s) in p.iter_mut().zip(n.numbers("scale", [1.; 3])?) {
        if s <= 0. {
            return Err("WRL scale must be positive".into());
        }
        *v *= s;
    }
    p = rotate(p, sr, false)?;
    p = rotate(p, n.numbers("rotation", [0., 0., 1., 0.])?, false)?;
    for ((v, c), t) in p
        .iter_mut()
        .zip(center)
        .zip(n.numbers("translation", [0.; 3])?)
    {
        *v += c + t;
    }
    if p.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
        return Err("WRL transformed position limit".into());
    }
    Ok(p)
}
struct Scene<'a, 'b> {
    parser: &'b Parser<'a>,
    out: Obj,
    visits: usize,
    corners: usize,
}
impl Scene<'_, '_> {
    fn visit(&mut self, id: usize, chain: &mut Vec<usize>) -> Result<(), String> {
        self.visits = self.visits.saturating_add(1);
        if self.visits > 100_000 || chain.len() >= MAX_DEPTH {
            return Err("WRL expanded scene limit".into());
        }
        let n = self.parser.get(id)?;
        match n.kind {
            "Transform" | "Group" => {
                chain.push(id);
                for child in n.nodes("children")? {
                    self.visit(*child, chain)?;
                }
                chain.pop();
            }
            "Shape" => self.shape(id, chain)?,
            _ => {}
        }
        Ok(())
    }
    fn shape(&mut self, id: usize, chain: &[usize]) -> Result<(), String> {
        let mut color = [0.8; 3];
        let mut texture = None;
        if let Some(app) = self.parser.child(id, "appearance")? {
            if self.parser.get(app)?.kind != "Appearance" {
                return Err("WRL invalid appearance".into());
            }
            if let Some(tex) = self.parser.child(app, "texture")? {
                let tex = self.parser.get(tex)?;
                if tex.kind == "ImageTexture" {
                    if let Some(Value::Word(url)) = tex.fields.get("url") {
                        let mut src =
                            crate::texture::Source::url(url.trim_matches('"').to_string(), true);
                        src.replace_color = true;
                        for (wrap, key) in src.wrap.iter_mut().zip(["repeatS", "repeatT"]) {
                            if matches!(tex.fields.get(key), Some(Value::Word("FALSE"))) {
                                *wrap = 33071;
                            }
                        }
                        texture = Some(src);
                    }
                }
            }
            if let Some(mat) = self.parser.child(app, "material")? {
                let mat = self.parser.get(mat)?;
                if mat.kind != "Material" {
                    return Err("WRL invalid material".into());
                }
                color = mat.numbers("diffuseColor", color)?;
                if color.iter().any(|v| !(0.0..=1.0).contains(v)) {
                    return Err("WRL invalid diffuseColor".into());
                }
            }
        }
        let Some(geo) = self.parser.child(id, "geometry")? else {
            return Ok(());
        };
        let geo = self.parser.get(geo)?;
        if geo.kind != "IndexedFaceSet" {
            return Ok(());
        }
        for field in ["convex", "ccw"] {
            if !matches!(
                geo.fields.get(field),
                None | Some(Value::Word("TRUE" | "FALSE"))
            ) {
                return Err(format!("WRL invalid {field}"));
            }
        }
        if matches!(geo.fields.get("convex"), Some(Value::Word("FALSE"))) {
            return Err("WRL non-convex IndexedFaceSet is unsupported".into());
        }
        let coord = geo.nodes("coord")?;
        if coord.len() > 1 {
            return Err("WRL multiple Coordinate nodes".into());
        }
        let Some(coord) = coord.first() else {
            return Err("WRL missing coordinates".into());
        };
        let coord = self.parser.get(*coord)?;
        if coord.kind != "Coordinate" {
            return Err("WRL invalid coordinates".into());
        }
        let Some(Value::Numbers(points)) = coord.fields.get("point") else {
            return Err("WRL missing points".into());
        };
        let Some(Value::Numbers(indices)) = geo.fields.get("coordIndex") else {
            return Err("WRL missing coordIndex".into());
        };
        let points = points.as_chunks::<3>().0;
        let material = format!("wrl-{}", self.out.colors.len());
        self.out.colors.insert(material.clone(), color);
        let textured = texture.is_some();
        if let Some(texture) = texture {
            if self.out.textures.len() >= 16 {
                return Err("WRL texture resource limit (16)".into());
            }
            self.out.textures.insert(material.clone(), texture);
        }
        let uv = self
            .parser
            .child(id, "geometry")?
            .and_then(|_| geo.nodes("texCoord").ok()?.first().copied())
            .and_then(|id| self.parser.get(id).ok())
            .and_then(|n| match n.fields.get("point") {
                Some(Value::Numbers(p)) => Some(p.as_chunks::<2>().0),
                _ => None,
            });
        let tex_indices = match geo.fields.get("texCoordIndex") {
            Some(Value::Numbers(v)) => v,
            _ => indices,
        };
        let mut face = Vec::new();
        let mut face_uv = Vec::new();
        let mut offset = 0usize;
        for &i in indices.iter().chain(std::iter::once(&-1.0)) {
            if i == -1. {
                if face.is_empty() {
                    continue;
                }
                if face.len() < 3 {
                    return Err("WRL short face".into());
                }
                if matches!(geo.fields.get("ccw"), Some(Value::Word("FALSE"))) {
                    face.reverse();
                    face_uv.reverse();
                }
                if self.out.faces.len() >= 100_000 {
                    return Err("WRL exceeds 100000 faces".into());
                }
                if textured {
                    let first = *face.first().ok_or("WRL short face")?;
                    for (k, pair) in face
                        .get(1..)
                        .ok_or("WRL short face")?
                        .windows(2)
                        .enumerate()
                    {
                        let [b, c] = pair else {
                            return Err("WRL triangle".into());
                        };
                        if face_uv.len() == face.len() {
                            if let (Some(a), Some(b), Some(c)) =
                                (face_uv.first(), face_uv.get(k + 1), face_uv.get(k + 2))
                            {
                                self.out.uvs.insert(self.out.faces.len(), vec![*a, *b, *c]);
                            }
                        }
                        if self.out.faces.len() >= 100_000 {
                            return Err("WRL triangle limit".into());
                        }
                        self.out.faces.push((vec![first, *b, *c], material.clone()));
                    }
                    face.clear();
                    face_uv.clear();
                } else {
                    self.out
                        .faces
                        .push((std::mem::take(&mut face), material.clone()));
                }
                offset = offset.saturating_add(1);
            } else {
                if i < 0. || i.fract() != 0. {
                    return Err("WRL invalid coordIndex".into());
                }
                // The numeric bound is 1e6, so this conversion cannot overflow usize.
                let mut p = *points
                    .get(i as usize)
                    .ok_or("WRL coordinate index outside list")?;
                for id in chain.iter().rev() {
                    let n = self.parser.get(*id)?;
                    if n.kind == "Transform" {
                        p = transform(p, n)?;
                    }
                }
                self.corners = self.corners.saturating_add(1);
                if face.len() >= 256 || self.corners > 600_000 {
                    return Err("WRL face corner limit".into());
                }
                if let (Some(uv), Some(i)) = (uv, tex_indices.get(offset)) {
                    if *i >= 0. && i.fract() == 0. {
                        if let Some(p) = uv.get(*i as usize) {
                            face_uv.push(*p);
                        }
                    }
                }
                offset = offset.saturating_add(1);
                face.push(p);
            }
        }
        Ok(())
    }
}

pub fn parse(bytes: &[u8]) -> Result<(Obj, Vec<String>), String> {
    if bytes.len() > crate::download::MAX_BYTES {
        return Err("WRL byte limit".into());
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err("WRL gzip (.wrz) is unsupported; no inflate dependency is enabled".into());
    }
    let source = std::str::from_utf8(bytes).map_err(|_| "WRL is not UTF-8")?;
    let header = source.split(['\r', '\n']).next().unwrap_or_default();
    if !header
        .strip_prefix("#VRML V2.0 utf8")
        .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', '\t']))
    {
        return Err("WRL requires VRML97 header".into());
    }
    let mut p = Parser {
        tokens: lex(source)?,
        pos: 0,
        nodes: Vec::new(),
        defs: BTreeMap::new(),
        notes: BTreeSet::new(),
        vertices: 0,
        definitions: 0,
    };
    let mut roots = Vec::new();
    while !p.peek().is_empty() {
        if matches!(p.peek(), "PROTO" | "EXTERNPROTO") {
            p.prototype()?;
        } else if p.peek() == "ROUTE" {
            p.route()?;
        } else if let Some(id) = p.node(0)? {
            roots.push(id);
        }
    }
    let mut scene = Scene {
        parser: &p,
        visits: 0,
        corners: 0,
        out: Obj {
            faces: Vec::new(),
            libraries: Vec::new(),
            skipped: 0,
            colors: BTreeMap::new(),
            ..Default::default()
        },
    };
    for id in roots {
        scene.visit(id, &mut Vec::new())?;
    }
    if scene.out.faces.is_empty() {
        return Err("WRL has no supported faces".into());
    }
    Ok((scene.out, p.notes.into_iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    const TRIANGLE: &str = "Shape { appearance Appearance { material DEF red Material { diffuseColor 1 0 0 transparency 0.25 } } geometry DEF tri IndexedFaceSet { coord DEF pts Coordinate { point [0 0 0, 1 0 0, 0 1 0] } coordIndex [0 1 2 -1] } }";
    fn read(body: &str) -> Result<(Obj, Vec<String>), String> {
        parse(format!("#VRML V2.0 utf8\n{body}").as_bytes())
    }
    #[test]
    fn image_texture_split_faces() {
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let (mut obj,_) = read(r#"Shape { appearance Appearance { texture ImageTexture { url ["split.png"] repeatS FALSE } } geometry IndexedFaceSet { coord Coordinate { point [0 0 0,1 0 0,0 1 0,1 1 0] } coordIndex [0 1 2 -1 1 3 2 -1] texCoord TextureCoordinate { point [0.1 0.1,0.4 0.1,0.1 0.9,0.6 0.1,0.9 0.1,0.9 0.9] } texCoordIndex [0 1 2 -1 3 4 5 -1] } }"#).unwrap();
            crate::texture::bake(&mut obj, |_| Ok(crate::texture::fixture(format)));
            assert_eq!(obj.colors[&obj.faces[0].1], [1., 0., 0.]);
            assert_eq!(obj.colors[&obj.faces[1].1], [0., 0., 1.]);
        }
    }
    #[test]
    fn nested_transforms_reuse_and_colors() {
        // Inner center (1,0,0), SR=90deg, scale (2,3,1): (0,0,0) -> (-2,0,0).
        // Outer Rz=90deg then translation (10,20,30): -> (10,18,30).
        let body = format!("Transform {{ translation 10 20 30 rotation 0 0 1 1.5707963267948966 children Group {{ children Transform {{ center 1 0 0 scale 2 3 1 scaleOrientation 0 0 1 1.5707963267948966 children [ {TRIANGLE} Shape {{ appearance Appearance {{ material USE red }} geometry USE tri }} Shape {{ geometry IndexedFaceSet {{ coord USE pts coordIndex [0 1 2] ccw FALSE }} }} ] }} }} }}");
        let (obj, notes) = read(&body).unwrap();
        assert_eq!(obj.faces.len(), 3);
        for (actual, expected) in
            obj.faces[0]
                .0
                .iter()
                .zip([[10., 18., 30.], [10., 21., 30.], [8., 18., 30.]])
        {
            for (a, b) in actual.iter().zip(expected) {
                assert!((a - b).abs() < 0.001, "{actual:?}");
            }
        }
        assert_eq!(obj.faces[0].0, obj.faces[1].0);
        assert_eq!(obj.faces[2].0[2], obj.faces[0].0[0]);
        assert_eq!(obj.colors["wrl-0"], [1., 0., 0.]);
        assert_eq!(obj.colors["wrl-1"], [1., 0., 0.]);
        assert!(notes.iter().any(|n| n.contains("transparency")));
        let (step, _, _) =
            crate::obj::convert(obj, &BTreeMap::from([("wrl-0".into(), [1., 0., 0.])])).unwrap();
        assert!(String::from_utf8(step).unwrap().contains("COLOUR_RGB"));
    }
    #[test]
    fn reused_group_and_lexical_forms() {
        let body = format!("# comment with braces {{ }}\nDEF group Group {{ children {TRIANGLE} }} Transform {{ translation 2e0 0 0 children USE group }}");
        let (obj, _) = read(&body.replace("[0 1 2 -1]", "[0x0 +0X1 2 -1]")).unwrap();
        assert_eq!(obj.faces.len(), 2);
        assert_eq!(obj.faces[1].0[0], [2., 0., 0.]);
        let quoted =
            format!(r#"WorldInfo {{ title "braces {{ # [ escaped \" quote" }} {TRIANGLE}"#);
        assert!(read(&quoted).is_ok());
        assert!(parse(format!("#VRML V2.0 utf8 optional comment\r{TRIANGLE}").as_bytes()).is_ok());
        assert!(parse(format!("#VRML V2.0 utf8invalid\n{TRIANGLE}").as_bytes()).is_err());
    }
    #[test]
    fn vertex_and_face_corner_limits() {
        let points = "0 0 0 ".repeat(100_001);
        assert!(read(&format!("Coordinate {{ point [{points}] }}"))
            .unwrap_err()
            .contains("100000 vertices"));
        let indices = "0 ".repeat(257);
        let body = format!("Shape {{ geometry IndexedFaceSet {{ coord Coordinate {{ point [0 0 0] }} coordIndex [{indices}] }} }}");
        assert!(read(&body).unwrap_err().contains("corner limit"));
        assert!(read(&body.replace(&indices, "0 0.5 0")).is_err());
    }
    #[test]
    fn unsupported_features_are_named_without_opening_urls() {
        let body = format!(
            r#"PROTO P [ field SFVec3f size 1 1 1 ] {{ Box {{}} }}
            EXTERNPROTO E [] ["https://never.test/e.wrl"]
            Group {{ children [ Inline {{ url ["https://never.test/a.wrl"] }}
            Shape {{ geometry Box {{}} }} IndexedLineSet {{}} PointSet {{}} Cylinder {{}} Sphere {{}} Cone {{}}
            {TRIANGLE} Shape {{ appearance Appearance {{ texture ImageTexture {{ url "never.png" }} }}
            geometry IndexedFaceSet {{ coord USE pts coordIndex [0 1 2] normal Normal {{ vector [0 0 1] }} texCoord TextureCoordinate {{ point [0 0] }} }} }} ] }}"#
        );
        let (obj, notes) = read(&body).unwrap();
        assert_eq!(obj.faces.len(), 2);
        for feature in [
            "PROTO",
            "EXTERNPROTO",
            "Inline",
            "Box",
            "Cylinder",
            "Sphere",
            "Cone",
            "IndexedLineSet",
            "PointSet",
            "normal",
        ] {
            assert!(
                notes.iter().any(|n| n.contains(feature)),
                "{feature}: {notes:?}"
            );
        }
    }
    #[test]
    fn hostile_truncated_and_expanding_inputs_are_errors() {
        for body in ["Shape {", "USE missing", "DEF cycle Group { children USE cycle }", "Coordinate { point [NaN 0 0] }", "Coordinate { point [0 0] }", "Shape { geometry IndexedFaceSet { coord Coordinate { point [0 0 0] } coordIndex [999 0 0] } }", "Shape { geometry Box { ] }", "Inline { url [\"unterminated] }"] {
            assert!(read(body).is_err(),"{body}");
        }
        let deep = format!(
            "{}{}{}",
            "Group { children [".repeat(66),
            TRIANGLE,
            "] }".repeat(66)
        );
        assert!(read(&deep).is_err());
        let mut expansion = format!("DEF a0 Group {{ children {TRIANGLE} }}");
        for i in 1..19 {
            expansion.push_str(&format!(
                "DEF a{i} Group {{ children [ USE a{} USE a{} ] }}",
                i - 1,
                i - 1
            ));
        }
        assert!(read(&expansion).is_err());
        let defs: String = (0..4097).map(|i| format!("DEF a{i} Group {{}} ")).collect();
        assert!(lex(&"x ".repeat(MAX_TOKENS + 1)).is_err());
        assert!(read(&defs).unwrap_err().contains("DEF limit"));
        assert!(parse(&[0x1f, 0x8b, 0]).unwrap_err().contains("gzip"));
        for end in 0..TRIANGLE.len() {
            assert!(read(&TRIANGLE[..end]).is_err());
        }
    }
}
