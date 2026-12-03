//! glTF 2.0 core geometry, from the public Khronos glTF 2.0 specification
//! (registry.khronos.org/glTF/specs/2.0/glTF-2.0.html), buffers/accessors,
//! scenes/nodes, materials, base-color textures, and the GLB container.
use crate::obj::Obj;
use serde_json::Value;
use std::collections::BTreeMap;

fn number(v: &Value, k: &str) -> Result<usize, String> {
    v.get(k)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("glTF invalid {k}"))
}
fn item<'a>(v: &'a Value, k: &str, i: usize) -> Result<&'a Value, String> {
    v.get(k)
        .and_then(Value::as_array)
        .and_then(|a| a.get(i))
        .ok_or_else(|| format!("glTF invalid {k} reference"))
}
fn u32le(b: &[u8], i: usize) -> Result<u32, String> {
    let a: [u8; 4] = b
        .get(i..i.checked_add(4).ok_or("glTF offset overflow")?)
        .ok_or("truncated glTF")?
        .try_into()
        .map_err(|_| "truncated glTF")?;
    Ok(u32::from_le_bytes(a))
}
fn bounded(n: usize, max: usize) -> Result<usize, String> {
    if n > max {
        Err("glTF geometry/resource limit exceeded".into())
    } else {
        Ok(n)
    }
}
fn array<const N: usize>(v: Option<&Value>, default: [f64; N]) -> Result<[f64; N], String> {
    let Some(v) = v else { return Ok(default) };
    let a = v.as_array().ok_or("glTF invalid number array")?;
    if a.len() != N {
        return Err("glTF invalid array length".into());
    }
    let mut out = default;
    for (dst, src) in out.iter_mut().zip(a) {
        *dst = src
            .as_f64()
            .filter(|x| x.is_finite() && x.abs() <= 1e6)
            .ok_or("glTF invalid number")?;
    }
    Ok(out)
}
// Column-major affine matrices; loops have fixed bounds independent of file values.
type Matrix = [[f64; 4]; 4];
fn identity() -> Matrix {
    [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ]
}
fn multiply(a: Matrix, b: Matrix) -> Matrix {
    let mut c = [[0.; 4]; 4];
    for (j, col) in c.iter_mut().enumerate() {
        for (i, x) in col.iter_mut().enumerate() {
            *x = (0..4)
                .map(|k| {
                    a.get(k).and_then(|c| c.get(i)).copied().unwrap_or(0.)
                        * b.get(j).and_then(|c| c.get(k)).copied().unwrap_or(0.)
                })
                .sum();
        }
    }
    c
}
fn matrix(v: &Value) -> Result<Matrix, String> {
    if v.get("matrix").is_some() {
        let a = array(v.get("matrix"), [0.; 16])?;
        let mut m = [[0.; 4]; 4];
        for (col, values) in m.iter_mut().zip(a.as_chunks::<4>().0) {
            col.copy_from_slice(values);
        }
        if m[0][3] != 0. || m[1][3] != 0. || m[2][3] != 0. || m[3][3] != 1. {
            return Err("glTF matrix is not affine".into());
        }
        return Ok(m);
    }
    let [x, y, z, w] = array(v.get("rotation"), [0., 0., 0., 1.])?;
    if (x * x + y * y + z * z + w * w - 1.).abs() > 0.001 {
        return Err("glTF invalid quaternion".into());
    }
    let s = array(v.get("scale"), [1.; 3])?;
    let t = array(v.get("translation"), [0.; 3])?;
    let mut m = [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y + z * w),
            2. * (x * z - y * w),
            0.,
        ],
        [
            2. * (x * y - z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z + x * w),
            0.,
        ],
        [
            2. * (x * z + y * w),
            2. * (y * z - x * w),
            1. - 2. * (x * x + y * y),
            0.,
        ],
        [t[0], t[1], t[2], 1.],
    ];
    for (col, s) in m.iter_mut().take(3).zip(s) {
        for x in col {
            *x *= s;
        }
    }
    Ok(m)
}
fn data_uri(uri: &str) -> Result<Vec<u8>, String> {
    let (head, data) = uri.split_once(',').ok_or("glTF invalid data URI")?;
    if !head.ends_with(";base64") {
        return Err("glTF data URI must use base64".into());
    }
    bounded(data.len(), crate::download::MAX_BYTES)?;
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    let mut padding = false;
    for c in data.bytes() {
        if c == b'=' {
            padding = true;
            continue;
        }
        if padding {
            return Err("glTF invalid base64 padding".into());
        }
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("glTF invalid base64".into()),
        };
        acc = (acc << 6) | u32::from(n);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}
fn accessor(
    root: &Value,
    buffers: &[Vec<u8>],
    i: usize,
    positions: bool,
) -> Result<Vec<Vec<f64>>, String> {
    let a = item(root, "accessors", i)?;
    if a.get("sparse").is_some() {
        return Err("glTF sparse accessor unsupported".into());
    }
    let count = bounded(
        number(a, "count")?,
        if positions { 100_000 } else { 300_000 },
    )?;
    let kind = number(a, "componentType")?;
    let (width, n) =
        if positions && kind == 5126 && matches!(a["type"].as_str(), Some("VEC3" | "VEC2")) {
            (4, if a["type"] == "VEC2" { 2 } else { 3 })
        } else if !positions && a["type"] == "SCALAR" {
            (
                match kind {
                    5121 => 1,
                    5123 => 2,
                    5125 => 4,
                    _ => return Err("glTF invalid index type".into()),
                },
                1,
            )
        } else {
            return Err("glTF positions must be float VEC3".into());
        };
    let view = item(root, "bufferViews", number(a, "bufferView")?)?;
    let buf = buffers
        .get(number(view, "buffer")?)
        .ok_or("glTF invalid buffer")?;
    let start = view
        .get("byteOffset")
        .map_or(Ok(0), |_| number(view, "byteOffset"))?;
    let end = start
        .checked_add(number(view, "byteLength")?)
        .ok_or("glTF offset overflow")?;
    let data = buf
        .get(start..end)
        .ok_or("glTF buffer view outside buffer")?;
    let offset = a
        .get("byteOffset")
        .map_or(Ok(0), |_| number(a, "byteOffset"))?;
    let stride = view
        .get("byteStride")
        .map_or(Ok(width * n), |_| number(view, "byteStride"))?;
    if stride < width * n || stride > 252 {
        return Err("glTF invalid stride".into());
    }
    let mut out = Vec::new();
    for i in 0..count {
        let mut row = Vec::new();
        for c in 0..n {
            let pos = i
                .checked_mul(stride)
                .and_then(|x| x.checked_add(offset))
                .and_then(|x| x.checked_add(c * width))
                .ok_or("glTF offset overflow")?;
            let b = data
                .get(pos..pos.checked_add(width).ok_or("glTF overflow")?)
                .ok_or("truncated glTF accessor")?;
            let x = if positions {
                f64::from(f32::from_bits(u32le(b, 0)?))
            } else {
                match b {
                    [a] => f64::from(*a),
                    [a, b] => f64::from(u16::from_le_bytes([*a, *b])),
                    _ => f64::from(u32le(b, 0)?),
                }
            };
            if !x.is_finite() || x.abs() > 1e6 && positions {
                return Err("glTF invalid position".into());
            }
            row.push(x);
        }
        out.push(row);
    }
    Ok(out)
}
pub fn parse(
    bytes: &[u8],
    mut external: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Obj, String> {
    bounded(bytes.len(), crate::download::MAX_BYTES)?;
    let mut bin = None;
    let mut skipped = 0usize;
    let json = if bytes.starts_with(b"glTF") {
        if u32le(bytes, 4)? != 2 || usize::try_from(u32le(bytes, 8)?).ok() != Some(bytes.len()) {
            return Err("glTF invalid GLB header".into());
        }
        let mut pos = 12usize;
        let mut json = None;
        while pos < bytes.len() {
            let len = usize::try_from(u32le(bytes, pos)?).map_err(|_| "glTF chunk size")?;
            let kind = u32le(bytes, pos.checked_add(4).ok_or("glTF overflow")?)?;
            pos = pos.checked_add(8).ok_or("glTF overflow")?;
            let end = pos.checked_add(len).ok_or("glTF overflow")?;
            let chunk = bytes.get(pos..end).ok_or("truncated GLB chunk")?;
            if !len.is_multiple_of(4) {
                return Err("GLB chunk alignment".into());
            }
            match kind {
                0x4e4f534a if json.is_none() && pos == 20 => json = Some(chunk),
                0x004e4942 if bin.is_none() => bin = Some(chunk),
                _ => skipped = skipped.saturating_add(1),
            }
            pos = end;
        }
        json.ok_or("GLB missing JSON chunk")?
    } else {
        bytes
    };
    board_model::input_limits::check_json(json).map_err(|e| e.to_string())?;
    let root: Value = serde_json::from_slice(json).map_err(|_| "invalid glTF JSON")?;
    if root
        .get("asset")
        .and_then(|a| a.get("version"))
        .and_then(Value::as_str)
        != Some("2.0")
    {
        return Err("glTF version must be 2.0".into());
    }
    if root
        .get("extensionsRequired")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return Err("glTF required extensions unsupported (including Draco/meshopt)".into());
    }
    for key in ["animations", "skins", "extensionsUsed"] {
        if root
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
        {
            skipped += 1;
        }
    }
    let mut buffers = Vec::new();
    let mut budget = 0usize;
    for (i, b) in root
        .get("buffers")
        .and_then(Value::as_array)
        .ok_or("glTF missing buffers")?
        .iter()
        .enumerate()
    {
        bounded(i, 15)?;
        let data = match b.get("uri").and_then(Value::as_str) {
            Some(uri) if uri.starts_with("data:") => data_uri(uri)?,
            Some(uri) => external(uri)?,
            None if i == 0 => bin.ok_or("GLB missing binary buffer")?.to_vec(),
            _ => return Err("glTF buffer has no URI".into()),
        };
        budget = budget.saturating_add(data.len());
        bounded(budget, crate::download::MAX_BYTES)?;
        let len = number(b, "byteLength")?;
        if data.len() < len {
            return Err("truncated glTF buffer".into());
        }
        buffers.push(data.get(..len).ok_or("glTF buffer length")?.to_vec());
    }
    let mut out = Obj {
        faces: Vec::new(),
        libraries: Vec::new(),
        skipped,
        colors: BTreeMap::new(),
        ..Default::default()
    };
    let scene = item(
        &root,
        "scenes",
        root.get("scene")
            .map_or(Ok(0), |_| number(&root, "scene"))?,
    )?;
    let roots = scene
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or("glTF scene missing nodes")?;
    bounded(roots.len(), 100_000)?;
    let mut stack = Vec::new();
    for n in roots {
        stack.push((
            n.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("glTF invalid node")?,
            identity(),
            0,
        ));
    }
    bounded(stack.len(), 100_000)?;
    let mut visits = 0;
    let mut vertices = 0usize;
    let mut primitives = 0usize;
    while let Some((i, parent, depth)) = stack.pop() {
        visits += 1;
        bounded(visits, 100_000)?;
        bounded(depth, 128)?;
        let node = item(&root, "nodes", i)?;
        let world = multiply(parent, matrix(node)?);
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for n in children {
                bounded(stack.len(), 100_000)?;
                stack.push((
                    n.as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or("glTF invalid child")?,
                    world,
                    depth + 1,
                ));
            }
        }
        if node.get("skin").is_some() {
            out.skipped += 1;
        }
        let Some(_) = node.get("mesh") else { continue };
        let mesh = item(&root, "meshes", number(node, "mesh")?)?;
        for primitive in mesh
            .get("primitives")
            .and_then(Value::as_array)
            .ok_or("glTF missing primitives")?
        {
            primitives += 1;
            bounded(primitives, 100_000)?;
            if primitive.get("mode").is_some() && number(primitive, "mode")? != 4 {
                out.skipped += 1;
                continue;
            }
            let p = accessor(
                &root,
                &buffers,
                number(&primitive["attributes"], "POSITION")?,
                true,
            )?;
            vertices = vertices.saturating_add(p.len());
            bounded(vertices, 100_000)?;
            let indices = if primitive.get("indices").is_some() {
                accessor(&root, &buffers, number(primitive, "indices")?, false)?
                    .iter()
                    .map(|v| {
                        v.first()
                            .copied()
                            .ok_or("glTF empty index")
                            .map(|v| v as usize)
                    })
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                (0..p.len()).collect()
            };
            if !indices.len().is_multiple_of(3) {
                return Err("glTF incomplete triangle".into());
            }
            let name = out.colors.len().to_string();
            let mut texture_uv = None;
            if let Some(m) = primitive
                .get("material")
                .and_then(Value::as_u64)
                .and_then(|i| item(&root, "materials", i as usize).ok())
            {
                if let Some(info) = m
                    .get("pbrMetallicRoughness")
                    .and_then(|p| p.get("baseColorTexture"))
                {
                    let result = (|| -> Result<_, String> {
                        bounded(out.textures.len() + 1, 16)?;
                        if info.get("extensions").is_some() {
                            return Err("texture extensions unsupported".into());
                        }
                        let tex = item(&root, "textures", number(info, "index")?)?;
                        let image = item(&root, "images", number(tex, "source")?)?;
                        let mut source = crate::texture::Source::url(String::new(), false);
                        source.linear = true;
                        source.uri = image.get("uri").and_then(Value::as_str).map(str::to_string);
                        if let Some(uri) = source.uri.as_deref().filter(|s| s.starts_with("data:"))
                        {
                            budget = budget.saturating_add(uri.len());
                            bounded(budget, crate::download::MAX_BYTES)?;
                            source.bytes = data_uri(uri)?;
                            source.uri = None;
                        } else if source.uri.is_none() {
                            let view = item(&root, "bufferViews", number(image, "bufferView")?)?;
                            let start = view
                                .get("byteOffset")
                                .map_or(Ok(0), |_| number(view, "byteOffset"))?;
                            let end = start
                                .checked_add(number(view, "byteLength")?)
                                .ok_or("image overflow")?;
                            budget = budget.saturating_add(end.saturating_sub(start));
                            bounded(budget, crate::download::MAX_BYTES)?;
                            source.bytes = buffers
                                .get(number(view, "buffer")?)
                                .and_then(|b| b.get(start..end))
                                .ok_or("image buffer range")?
                                .to_vec();
                        }
                        if let Some(i) = tex.get("sampler").and_then(Value::as_u64) {
                            let sampler = item(&root, "samplers", i as usize)?;
                            for (dst, key) in source.wrap.iter_mut().zip(["wrapS", "wrapT"]) {
                                *dst = sampler.get(key).and_then(Value::as_u64).unwrap_or(10497)
                                    as u32;
                                if !matches!(*dst, 10497 | 33071 | 33648) {
                                    return Err("texture sampler wrap".into());
                                }
                            }
                        }
                        let set = info.get("texCoord").and_then(Value::as_u64).unwrap_or(0);
                        let uv = accessor(
                            &root,
                            &buffers,
                            number(&primitive["attributes"], &format!("TEXCOORD_{set}"))?,
                            true,
                        )?;
                        Ok((source, uv))
                    })();
                    match result {
                        Ok((source, uv)) => {
                            if out.textures.len() < 16 {
                                out.textures.insert(name.clone(), source);
                                texture_uv = Some(uv);
                            } else {
                                out.texture_notes.push("texture resource limit (16)".into());
                            }
                        }
                        Err(e) => out.texture_notes.push(format!("Texture omitted: {e}")),
                    }
                }
            }
            let mut color = [0.7; 3];
            if primitive.get("material").is_some() {
                let m = item(&root, "materials", number(primitive, "material")?)?;
                let factor = array(
                    m.get("pbrMetallicRoughness")
                        .and_then(|p| p.get("baseColorFactor")),
                    [1.; 4],
                )?;
                if factor.iter().any(|x| !(0.0..=1.0).contains(x)) {
                    return Err("glTF invalid color".into());
                }
                color.copy_from_slice(&factor[..3]);
                if factor[3] != 1. || m.get("alphaMode").is_some_and(|x| x != "OPAQUE") {
                    out.skipped += 1;
                }
            }
            if primitive.get("targets").is_some()
                || primitive["attributes"].get("COLOR_0").is_some()
            {
                out.skipped += 1;
            }
            out.colors.insert(name.clone(), color);
            for tri in indices.as_chunks::<3>().0 {
                bounded(out.faces.len() + 1, 100_000)?;
                let mut corners = Vec::new();
                for i in tri {
                    let v = p.get(*i).ok_or("glTF index outside positions")?;
                    let mut point = [0.; 3];
                    for (j, x) in point.iter_mut().enumerate() {
                        *x = world.get(3).and_then(|c| c.get(j)).copied().unwrap_or(0.)
                            + (0..3)
                                .map(|k| {
                                    world.get(k).and_then(|c| c.get(j)).copied().unwrap_or(0.)
                                        * v.get(k).copied().unwrap_or(0.)
                                })
                                .sum::<f64>();
                        if !x.is_finite() || x.abs() > 1e6 {
                            return Err("glTF transformed position exceeds limit".into());
                        }
                    }
                    corners.push(point);
                }
                if let Some(uv) = &texture_uv {
                    let coords = tri
                        .iter()
                        .map(|i| {
                            uv.get(*i)
                                .and_then(|v| v.as_slice().try_into().ok())
                                .ok_or("invalid texture UV")
                        })
                        .collect::<Result<Vec<[f64; 2]>, _>>();
                    if let Ok(coords) = coords {
                        out.uvs.insert(out.faces.len(), coords);
                    }
                }
                out.faces.push((corners, name.clone()));
            }
        }
    }
    if out.faces.is_empty() {
        return Err("glTF has no supported triangles".into());
    }
    if root
        .get("textures")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
        && out.textures.is_empty()
    {
        out.skipped += 1;
    }
    crate::texture::bake(&mut out, &mut external);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn cube(kind: usize) -> (Value, Vec<u8>) {
        let mut b = Vec::new();
        for p in [
            [0f32, 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ] {
            for x in p {
                b.extend(x.to_le_bytes());
            }
        }
        let indices = [
            0u32, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2,
            7, 6, 3, 0, 4, 3, 4, 7,
        ];
        for x in indices {
            match kind {
                5121 => b.push(x as u8),
                5123 => b.extend((x as u16).to_le_bytes()),
                _ => b.extend(x.to_le_bytes()),
            }
        }
        let j = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":b.len(),"uri":"cube.bin"}],"bufferViews":[{"buffer":0,"byteLength":96},{"buffer":0,"byteOffset":96,"byteLength":b.len()-96}],"accessors":[{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3"},{"bufferView":1,"componentType":kind,"count":36,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1,"material":0}]}],"materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1,0,0,1]}}],"nodes":[{"children":[1],"translation":[2,3,4]},{"mesh":0,"scale":[2,2,2]}],"scenes":[{"nodes":[0]}]});
        (j, b)
    }
    fn glb(j: &Value, b: &[u8]) -> Vec<u8> {
        let mut j = j.clone();
        j["buffers"][0].as_object_mut().unwrap().remove("uri");
        let mut json = serde_json::to_vec(&j).unwrap();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut bin = b.to_vec();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut out = b"glTF".to_vec();
        for x in [
            2,
            (28 + json.len() + bin.len()) as u32,
            json.len() as u32,
            0x4e4f534a,
        ] {
            out.extend(x.to_le_bytes());
        }
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004e4942u32.to_le_bytes());
        out.extend(bin);
        out
    }
    #[test]
    fn repeated_empty_primitives_share_a_work_budget() {
        let mut root: Value =
            serde_json::from_slice(include_bytes!("../tests/fixtures/hostile/tiny.gltf")).unwrap();
        // 101 instances of 1,000 unsupported primitives perform no vertex work.
        // The vertex budget alone cannot bound this traversal.
        root["scenes"][0]["nodes"] = serde_json::json!(vec![0; 101]);
        root["meshes"][0]["primitives"] =
            serde_json::json!(vec![serde_json::json!({"mode":1}); 1000]);
        let error = parse(&serde_json::to_vec(&root).unwrap(), |_| {
            Err("offline".into())
        })
        .unwrap_err();
        assert!(error.contains("resource limit"), "{error}");
    }

    #[test]
    fn embedded_glb_and_external_gltf_textures() {
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let (mut j, mut b) = cube(5121);
            let start = b.len();
            for uv in [
                [0.1f32, 0.1],
                [0.4, 0.1],
                [0.1, 0.9],
                [0.6, 0.1],
                [0.9, 0.1],
                [0.9, 0.9],
                [0.6, 0.9],
                [0.9, 0.9],
            ] {
                for x in uv {
                    b.extend(x.to_le_bytes());
                }
            }
            j["bufferViews"]
                .as_array_mut()
                .unwrap()
                .push(json!({"buffer":0,"byteOffset":start,"byteLength":64}));
            j["accessors"]
                .as_array_mut()
                .unwrap()
                .push(json!({"bufferView":2,"componentType":5126,"count":8,"type":"VEC2"}));
            j["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(2);
            j["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"] = json!([1, 1, 1, 1]);
            j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":0});
            j["textures"] = json!([{"source":0}]);
            j["images"] = json!([{"uri":"split.png"}]);
            j["buffers"][0]["byteLength"] = json!(b.len());
            let image = crate::texture::fixture(format);
            let obj = parse(&serde_json::to_vec(&j).unwrap(), |uri| {
                Ok(if uri == "cube.bin" {
                    b.clone()
                } else {
                    image.clone()
                })
            })
            .unwrap();
            assert_eq!(obj.colors[&obj.faces[0].1], [1., 0., 0.]);
            assert_eq!(obj.colors[&obj.faces[2].1], [0., 0., 1.]);
            let start = b.len();
            b.extend(&image);
            j["bufferViews"]
                .as_array_mut()
                .unwrap()
                .push(json!({"buffer":0,"byteOffset":start,"byteLength":image.len()}));
            j["images"] = json!([{"bufferView":3,"mimeType": if format == image::ImageFormat::Png { "image/png" } else { "image/jpeg" }}]);
            j["buffers"][0]["byteLength"] = json!(b.len());
            let obj = parse(&glb(&j, &b), |_| panic!("embedded only")).unwrap();
            assert_eq!(obj.colors[&obj.faces[0].1], [1., 0., 0.]);
            assert_eq!(obj.colors[&obj.faces[2].1], [0., 0., 1.]);
        }
    }
    #[test]
    fn colored_cube_node_hierarchy_all_index_widths_and_glb() {
        for kind in [5121, 5123, 5125] {
            let (j, b) = cube(kind);
            let bytes = glb(&j, &b);
            for obj in [
                parse(&serde_json::to_vec(&j).unwrap(), |_| Ok(b.clone())).unwrap(),
                parse(&bytes, |_| Err("no external buffers".into())).unwrap(),
            ] {
                assert_eq!(obj.faces.len(), 12);
                assert_eq!(obj.colors.values().next(), Some(&[1., 0., 0.]));
                for axis in 0..3 {
                    let min = obj
                        .faces
                        .iter()
                        .flat_map(|f| &f.0)
                        .map(|p| p[axis])
                        .fold(f64::INFINITY, f64::min);
                    let max = obj
                        .faces
                        .iter()
                        .flat_map(|f| &f.0)
                        .map(|p| p[axis])
                        .fold(f64::NEG_INFINITY, f64::max);
                    assert!((min - (axis + 2) as f64).abs() < 0.001);
                    assert!((max - (axis + 4) as f64).abs() < 0.001);
                }
                let colors = obj.colors.clone();
                let (_, open, missing) = crate::obj::convert(obj, &colors).unwrap();
                assert_eq!((open, missing), (0, 0));
            }
            for cut in [0, 4, 12, 20, bytes.len() - 1] {
                assert!(parse(&bytes[..cut], |_| Err("off".into())).is_err());
            }
        }
    }
    #[test]
    fn nonindexed_embedded_positions_matrix_and_unsupported_records() {
        // Nine zero float components form a degenerate but syntactically valid triangle.
        let j = json!({"asset":{"version":"2.0"},"buffers":[{"uri":format!("data:application/octet-stream;base64,{}","A".repeat(48)),"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}},{"mode":1}]}],"nodes":[{"mesh":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,5,6,7,1]}],"scenes":[{"nodes":[0]}],"textures":[{}]});
        let obj = parse(&serde_json::to_vec(&j).unwrap(), |_| {
            panic!("embedded only")
        })
        .unwrap();
        assert_eq!(obj.faces[0].0[0], [5., 6., 7.]);
        assert_eq!(obj.skipped, 2);
        let mut bad = j.clone();
        bad["accessors"][0]["sparse"] = json!({});
        assert!(parse(&serde_json::to_vec(&bad).unwrap(), |_| Ok(vec![]))
            .unwrap_err()
            .contains("sparse"));
        bad = j.clone();
        bad["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
        assert!(parse(&serde_json::to_vec(&bad).unwrap(), |_| Ok(vec![]))
            .unwrap_err()
            .contains("required extensions"));
        bad = j.clone();
        bad["nodes"][0]["children"] = json!([0]);
        assert!(parse(&serde_json::to_vec(&bad).unwrap(), |_| Ok(vec![])).is_err());
        bad = j;
        bad["accessors"][0]["count"] = json!(u64::MAX);
        assert!(parse(&serde_json::to_vec(&bad).unwrap(), |_| Ok(vec![])).is_err());
    }
    #[test]
    fn quaternion_rotation_and_stl_cube() {
        let (mut j, b) = cube(5121);
        j["nodes"][1]["rotation"] = json!([
            0.,
            0.,
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2
        ]);
        let obj = parse(&serde_json::to_vec(&j).unwrap(), |_| Ok(b.clone())).unwrap();
        let min_x = obj
            .faces
            .iter()
            .flat_map(|f| &f.0)
            .map(|p| p[0])
            .fold(f64::INFINITY, f64::min);
        assert!(min_x.abs() < 0.001); // Parent x=2, then a 2 mm cube turned 90 degrees.
        let mut stl = String::from("solid cube\n");
        for (corners, _) in obj.faces {
            stl.push_str("facet normal 0 0 0\nouter loop\n");
            for p in corners {
                stl.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            stl.push_str("endloop\nendfacet\n");
        }
        stl.push_str("endsolid cube");
        let obj = crate::stl::parse(stl.as_bytes()).unwrap();
        assert_eq!(obj.faces.len(), 12);
        let colors = obj.colors.clone();
        assert_eq!(crate::obj::convert(obj, &colors).unwrap().1, 0);
    }
}
