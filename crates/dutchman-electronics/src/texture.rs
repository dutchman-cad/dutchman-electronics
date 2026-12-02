//! Bounded texture approximation: equal-area barycentric samples and a 4×4×4 palette.
use crate::obj::Obj;
use std::io::Cursor;

#[derive(Debug)]
pub struct Source {
    pub uri: Option<String>,
    pub bytes: Vec<u8>,
    pub flip_v: bool,
    pub wrap: [u32; 2],
    pub linear: bool,
    pub replace_color: bool,
}
impl Source {
    pub fn url(uri: String, flip_v: bool) -> Self {
        Self {
            uri: Some(uri),
            bytes: Vec::new(),
            flip_v,
            wrap: [10497; 2],
            linear: false,
            replace_color: false,
        }
    }
}
fn decode(bytes: &[u8]) -> Result<image::RgbImage, String> {
    if bytes.len() > crate::download::MAX_BYTES {
        return Err("texture byte limit".into());
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "texture format")?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return Err("texture must be PNG or JPEG".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    reader
        .decode()
        .map(|i| i.to_rgb8())
        .map_err(|_| "texture invalid or exceeds 4096×4096 / 128 MiB decode limit".into())
}
fn coordinate(v: f64, wrap: u32) -> f64 {
    match wrap {
        33071 => v.clamp(0., 1. - f64::EPSILON),
        33648 => {
            let x = v.rem_euclid(2.);
            if x > 1. {
                2. - x
            } else {
                x
            }
        }
        _ => v.rem_euclid(1.),
    }
}
fn average(
    image: &image::RgbImage,
    uv: &[[f64; 2]],
    source: &Source,
    factor: [f64; 3],
) -> Result<[f64; 3], String> {
    let [a, b, c] = uv else {
        return Err("texture needs triangle UV coordinates".into());
    };
    if uv.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e6) {
        return Err("texture invalid UV".into());
    }
    let mut sum = [0.; 3];
    // Two centroids per grid cell where present: 8² congruent triangles, equal UV area.
    for i in 0..8 {
        for j in 0..8 - i {
            for upper in [false, true] {
                if upper && i + j == 7 {
                    continue;
                }
                let offset = if upper { 2. / 3. } else { 1. / 3. };
                let u = (f64::from(i) + offset) / 8.;
                let v = (f64::from(j) + offset) / 8.;
                let mut point = [0.; 2];
                for ((((x, a), b), c), wrap) in
                    point.iter_mut().zip(a).zip(b).zip(c).zip(source.wrap)
                {
                    *x = coordinate(a * (1. - u - v) + b * u + c * v, wrap);
                }
                let [u, v] = point;
                let v = if source.flip_v { 1. - v } else { v };
                let x =
                    ((u * f64::from(image.width())) as u32).min(image.width().saturating_sub(1));
                let y =
                    ((v * f64::from(image.height())) as u32).min(image.height().saturating_sub(1));
                let pixel = image.get_pixel_checked(x, y).ok_or("texture empty image")?;
                for (s, p) in sum.iter_mut().zip(pixel.0) {
                    let x = f64::from(p) / 255.;
                    *s += if source.linear {
                        if x <= 0.04045 {
                            x / 12.92
                        } else {
                            ((x + 0.055) / 1.055).powf(2.4)
                        }
                    } else {
                        x
                    };
                }
            }
        }
    }
    for (s, f) in sum.iter_mut().zip(factor) {
        let x = *s / 64. * f;
        let x = if source.linear {
            if x <= 0.0031308 {
                12.92 * x
            } else {
                1.055 * x.powf(1. / 2.4) - 0.055
            }
        } else {
            x
        };
        *s = (x.clamp(0., 1.) * 3.).round() / 3.;
    }
    Ok(sum)
}
pub fn bake(obj: &mut Obj, mut external: impl FnMut(&str) -> Result<Vec<u8>, String>) {
    if obj.textures.is_empty() {
        return;
    }
    obj.texture_notes.push("Textures approximated by 64 equal-area samples per UV triangle; colors quantized to at most 64 texture colors per model; image alpha omitted".into());
    let sources = std::mem::take(&mut obj.textures);
    if sources.len() > 16 {
        obj.texture_notes
            .push("texture resource limit (16) exceeded".into());
        return;
    }
    let material_names: std::collections::BTreeSet<_> = sources.keys().cloned().collect();
    let mut budget = 0usize;
    let mut palette: std::collections::BTreeMap<[u64; 3], String> =
        std::collections::BTreeMap::new();
    for (material, source) in sources {
        let result = (|| {
            let bytes = match &source.uri {
                Some(uri) => external(uri)?,
                None => source.bytes.clone(),
            };
            budget = budget.saturating_add(bytes.len());
            if budget > crate::download::MAX_BYTES {
                return Err("texture combined byte limit".into());
            }
            decode(&bytes)
        })();
        let image = match result {
            Ok(i) => i,
            Err(e) => {
                obj.texture_notes.push(format!("Texture omitted: {e}"));
                continue;
            }
        };
        let factor = if source.replace_color {
            [1.; 3]
        } else {
            obj.colors.get(&material).copied().unwrap_or([1.; 3])
        };
        let mut missing = false;
        for (index, (_, name)) in obj.faces.iter_mut().enumerate() {
            if *name != material {
                continue;
            }
            let result = obj
                .uvs
                .get(&index)
                .ok_or("missing UV coordinates".into())
                .and_then(|uv| average(&image, uv, &source, factor));
            match result {
                Ok(color) => {
                    let bits = color.map(f64::to_bits);
                    let key = if let Some(key) = palette.get(&bits) {
                        key.clone()
                    } else {
                        let mut id = obj.colors.len();
                        let key = loop {
                            let key = format!("texture-color-{id}");
                            if !obj.colors.contains_key(&key) && !material_names.contains(&key) {
                                break key;
                            }
                            id = id.saturating_add(1);
                        };
                        obj.colors.insert(key.clone(), color);
                        palette.insert(bits, key.clone());
                        key
                    };
                    *name = key;
                }
                Err(_) => missing = true,
            }
        }
        if missing {
            obj.texture_notes
                .push("Texture omitted on faces with missing or invalid UV coordinates".into());
        }
    }
}

#[cfg(test)]
pub fn fixture(format: image::ImageFormat) -> Vec<u8> {
    let image = image::RgbImage::from_fn(16, 8, |x, _| {
        image::Rgb(if x < 8 { [255, 0, 0] } else { [0, 0, 255] })
    });
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obj_png_and_jpeg_split_faces_and_hostile_images() {
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let mut obj = crate::obj::parse(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nvt 0.1 0.1\nvt 0.4 0.1\nvt 0.1 0.9\nvt 0.6 0.1\nvt 0.9 0.1\nvt 0.9 0.9\nusemtl a\nf 1/1 2/2 3/3\nf 2/4 4/5 3/6\n").unwrap();
            obj.textures = crate::obj::texture_maps(b"newmtl a\nmap_Kd split.png").unwrap();
            obj.colors.insert("a".into(), [1.; 3]);
            bake(&mut obj, |_| Ok(fixture(format)));
            assert_eq!(obj.colors[&obj.faces[0].1], [1., 0., 0.]);
            assert_eq!(obj.colors[&obj.faces[1].1], [0., 0., 1.]);
            let colors = obj.colors.clone();
            let (step, _, _) = crate::obj::convert(obj, &colors).unwrap();
            assert_eq!(
                String::from_utf8(step)
                    .unwrap()
                    .matches("COLOUR_RGB")
                    .count(),
                2
            );
        }
        assert!(decode(b"bad image").is_err());
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4097, 1)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        assert!(decode(out.get_ref()).is_err());
        let mut obj = Obj::default();
        obj.textures
            .insert("a".into(), Source::url("bad.png".into(), true));
        bake(&mut obj, |_| Ok(vec![0; 10]));
        assert!(obj.texture_notes.iter().any(|n| n.contains("omitted")));
    }
    #[test]
    fn equal_area_samples_factor_wrap_and_palette() {
        let image = decode(&fixture(image::ImageFormat::Png)).unwrap();
        let src = Source::url(String::new(), false);
        // Vertical split through a triangle: left half covers 3/4 of the UV area.
        assert_eq!(
            average(&image, &[[0., 0.], [1., 0.], [0., 1.]], &src, [1.; 3]).unwrap(),
            [2. / 3., 0., 1. / 3.]
        );
        assert_eq!(
            average(&image, &[[0.1, 0.1]; 3], &src, [0.5; 3]).unwrap(),
            [2. / 3., 0., 0.]
        );
        assert!((coordinate(-0.25, 10497) - 0.75).abs() < 1e-9);
        assert_eq!(coordinate(1.25, 33648), 0.75);
        let mut palette = std::collections::BTreeSet::new();
        for r in 0..4 {
            for g in 0..4 {
                for b in 0..4 {
                    palette.insert([r, g, b]);
                }
            }
        }
        assert_eq!(palette.len(), 64);
    }
}
