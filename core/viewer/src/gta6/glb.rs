//! glTF files with their materials and pictures, for the 3D views.

use crate::loader::{Loaded, limited};
use serde_json::Value;
use std::{collections::HashMap, path::Path};
use torqsmith_formats::{
    glam::Vec3,
    import,
    material::{Look, Maps},
    scene::Scene,
    texture::Image,
};

const LARGEST: u32 = 2048;

/// The JSON part and the binary part. A text file has only the first.
fn parts(data: &[u8]) -> Option<(Value, &[u8])> {
    if !data.starts_with(b"glTF") {
        return Some((serde_json::from_slice(data).ok()?, &[]));
    }
    let chunk = |start: usize| -> Option<&[u8]> {
        let length = u32::from_le_bytes(data.get(start..start + 4)?.try_into().ok()?) as usize;
        data.get(start + 8..(start + 8).checked_add(length)?)
    };
    let json = chunk(12)?;
    Some((serde_json::from_slice(json).ok()?, chunk(20 + json.len()).unwrap_or(&[])))
}

fn joined(json: &Value, binary: &[u8]) -> Vec<u8> {
    let mut text = serde_json::to_vec(json).unwrap_or_default();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend(((28 + text.len() + binary.len()) as u32).to_le_bytes());
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(text);
    out.extend((binary.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(binary);
    out
}

/// Where the picture of a texture reference lies in the list of images
fn image_of(json: &Value, reference: &Value) -> Option<usize> {
    let texture = json["textures"].get(reference["index"].as_u64()? as usize)?;
    let source = texture["source"].as_u64().or_else(|| texture["extensions"]["EXT_texture_webp"]["source"].as_u64());
    source.map(|s| s as usize)
}

fn picture(json: &Value, binary: &[u8], folder: &Path, index: usize) -> Option<Image> {
    let image = json["images"].get(index)?;
    let data = match image["uri"].as_str() {
        Some(uri) if uri.starts_with("data:") => torqsmith_formats::base64::decode(uri.split_once(',')?.1)?,
        Some(uri) => {
            let name = uri.replace("%20", " ");
            // Pictures outside the folder of the model are not read.
            if Path::new(&name).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                return None;
            }
            std::fs::read(folder.join(name)).ok()?
        }
        None => {
            let view = json["bufferViews"].get(image["bufferView"].as_u64()? as usize)?;
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            binary.get(start..start.checked_add(view["byteLength"].as_u64()? as usize)?)?.to_vec()
        }
    };
    let picture = image::load_from_memory(&data).ok()?.into_rgba8();
    Some(Image { width: picture.width(), height: picture.height(), rgba: picture.into_raw() })
}

/// glTF keeps roughness in green and metal in blue; the view wants roughness, metal and shade in red, green and blue.
fn surface(mut image: Image, roughness: f32, metal: f32) -> Image {
    for p in image.rgba.as_chunks_mut::<4>().0 {
        *p = [(p[1] as f32 * roughness) as u8, (p[2] as f32 * metal) as u8, 255, 255];
    }
    image
}

/// Opens a glTF file with its colors and pictures.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let title = crate::kit::file_name(path);
    from_data(&data, folder, &title, path)
}

fn from_data(data: &[u8], folder: &Path, title: &str, path: &Path) -> Result<Loaded, String> {
    let (mut json, binary) = parts(data).ok_or("The glTF file is damaged")?;
    // Several materials may share a name, so each gets its number while the objects are read.
    let materials = json["materials"].as_array().cloned().unwrap_or_default();
    let names: Vec<String> = materials.iter().enumerate().map(|(i, m)| m["name"].as_str().map_or_else(|| format!("Material {}", i + 1), str::to_owned)).collect();
    for (i, material) in json["materials"].as_array_mut().into_iter().flatten().enumerate() {
        material["name"] = format!("{i}:{}", names[i]).into();
    }
    let mut objects = import::load_gltf(&joined(&json, binary), folder).map_err(|e| e.to_string())?;
    if objects.is_empty() {
        return Err("The file has no triangles".into());
    }
    let numbers: Vec<Option<usize>> = objects.iter().map(|o| o.material.split_once(':')?.0.parse().ok()).collect();
    for (object, number) in objects.iter_mut().zip(&numbers) {
        object.material = number.and_then(|n| names.get(n).cloned()).unwrap_or_else(|| "Default".into());
    }
    let scene = Scene::from_objects(title, objects, path);
    let mut wanted: HashMap<String, Image> = HashMap::new();
    let mut read: HashMap<usize, Option<Image>> = HashMap::new();
    let mut looks = Vec::new();
    for (mesh, number) in scene.models[0].model.meshes.iter().zip(&numbers) {
        let plain = scene.look(0, mesh);
        let Some(material) = number.and_then(|n| materials.get(n)) else {
            looks.push(plain);
            continue;
        };
        let pbr = &material["pbrMetallicRoughness"];
        let number_of = |v: &Value, or: f32| v.as_f64().map_or(or, |v| v as f32);
        let factor = pbr["baseColorFactor"].as_array().map(|f| std::array::from_fn::<f32, 4, _>(|i| f.get(i).and_then(Value::as_f64).unwrap_or(1.0) as f32));
        let mode = material["alphaMode"].as_str().unwrap_or("OPAQUE");
        let (roughness, metal) = (number_of(&pbr["roughnessFactor"], 1.0), number_of(&pbr["metallicFactor"], 1.0));
        let mut take = |reference: &Value, kind: &str, change: &dyn Fn(Image) -> Image| -> Option<String> {
            let index = image_of(&json, reference)?;
            let name = format!("gltf:{kind}{index}");
            if !wanted.contains_key(&name) {
                let image = read.entry(index).or_insert_with(|| picture(&json, binary, folder, index)).clone()?;
                wanted.insert(name.clone(), change(image));
            }
            Some(name)
        };
        let color = take(&pbr["baseColorTexture"], "color", &|i| i);
        let relief = take(&material["normalTexture"], "relief", &|i| i);
        let coat = take(&pbr["metallicRoughnessTexture"], &format!("surface{roughness:.2}{metal:.2}-"), &|i| surface(i, roughness, metal));
        let glow = take(&material["emissiveTexture"], "glow", &|i| i);
        let glass = mode == "BLEND" && factor.is_some_and(|f| f[3] < 0.95);
        let described = color.is_some() || factor.is_some();
        looks.push(Look {
            color: factor.map(|f| Vec3::new(f[0], f[1], f[2])).or(plain.color.filter(|_| !described)),
            alpha: if glass { factor.map_or(0.4, |f| f[3]) } else { 1.0 },
            transparent: glass,
            car_paint: plain.car_paint && !described,
            // A picture that is cut out is drawn by its own transparency.
            badge: mode != "OPAQUE" && color.is_some() && !glass,
            maps: Maps {
                normal: relief,
                normal_strength: number_of(&material["normalTexture"]["scale"], 1.0),
                roughness: coat.is_none().then_some(roughness).filter(|_| pbr["roughnessFactor"].is_number()),
                surface: coat,
                emissive: glow,
                ..Maps::default()
            },
            diffuse_texture: color,
            ..plain
        });
    }
    let textures = wanted.into_iter().map(|(name, image)| (name.to_lowercase(), limited(image, LARGEST))).collect();
    Ok(Loaded { scene, looks: vec![looks], textures, warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gltf_file_brings_its_pictures() {
        let mut png = Vec::new();
        let red = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 10, 20, 255]));
        red.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut binary: Vec<u8> = [0f32, 0., 0., 1., 0., 0., 0., 1., 0.].iter().flat_map(|v| v.to_le_bytes()).collect();
        let start = binary.len();
        binary.extend(&png);
        let length = binary.len();
        binary.resize(length.next_multiple_of(4), 0);
        let json = serde_json::json!({
            "asset": {"version": "2.0"}, "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 1}, {"attributes": {"POSITION": 0}, "material": 0}]}],
            "materials": [{"name": "same", "pbrMetallicRoughness": {"baseColorFactor": [0.1, 0.2, 0.3, 0.4]}, "alphaMode": "BLEND"}, {"name": "same", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}], "images": [{"bufferView": 1, "mimeType": "image/png"}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}, {"buffer": 0, "byteOffset": start, "byteLength": png.len()}],
            "buffers": [{"byteLength": binary.len()}]
        });
        let loaded = from_data(&joined(&json, &binary), Path::new(""), "a.glb", Path::new("a.glb")).unwrap();
        let looks = &loaded.looks[0];
        assert_eq!(loaded.scene.models[0].model.meshes[0].material_name, "same");
        let name = looks[0].diffuse_texture.as_ref().unwrap();
        assert_eq!(loaded.textures[name][0].rgba[..3], [200, 10, 20]);
        assert!(looks[1].transparent && looks[1].diffuse_texture.is_none() && (looks[1].alpha - 0.4).abs() < 1e-6);
    }
}
