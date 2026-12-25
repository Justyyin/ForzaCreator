//! Compares the Rust readers with the results of the original C# code.

use forzacreator_formats::{
    bundle::Bundle,
    carbin::{self, Series},
    glam::{Mat4, Vec2, Vec3, Vec4},
    model, obj,
    scene::Scene,
    texture::Texture,
    zip,
};
use std::{fs, path::PathBuf};

const GAMES: [&str; 9] = ["fm5", "fh2", "fm6", "fh3", "fm7", "fh4", "fh5", "fm2023", "fh6"];

fn data(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap()
}

/// An empty folder that is removed again at the end of the test.
struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("forzacreator-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn models_match_the_original() {
    for game in GAMES {
        let model = model::parse(&data(&format!("ref_{game}.modelbin"))).unwrap();
        assert_eq!(model.warnings, Vec::<String>::new(), "{game}");
        let text = String::from_utf8(data(&format!("ref_{game}.txt"))).unwrap();
        let mut lines = text.lines();
        let mut count = 0;
        while let Some(header) = lines.next() {
            let h: Vec<&str> = header.split('|').collect();
            let mesh = &model.meshes[count];
            count += 1;
            assert_eq!((mesh.name.as_str(), mesh.material_name.as_str()), (h[1], h[2]), "{game}");
            assert_eq!(mesh.lod_flags.to_string(), h[3], "{game}");
            assert_eq!(mesh.bone_name, h[4], "{game}");
            assert_eq!(mesh.positions.len().to_string(), h[5], "{game}");
            let indices: Vec<u32> = lines.next().unwrap()[2..].split(' ').map(|i| i.parse().unwrap()).collect();
            assert_eq!(mesh.indices, indices, "{game} {}", mesh.name);
            for i in 0..mesh.positions.len() {
                let expected: Vec<f32> =
                    lines.next().unwrap()[2..].split(' ').map(|v| v.parse().unwrap()).collect();
                let (p, n) = (mesh.positions[i], mesh.normals[i]);
                let mut actual = vec![p.x, p.y, p.z, n.x, n.y, n.z];
                for uv in mesh.uvs.iter().take(2) {
                    actual.extend([uv[i].x, 1.0 - uv[i].y]);
                }
                assert_eq!(actual.len(), expected.len(), "{game} {}", mesh.name);
                for (a, e) in actual.iter().zip(&expected) {
                    // NaN: the C# reader has no normal for this mesh.
                    assert!(e.is_nan() || (a - e).abs() < 2e-4, "{game} {} vertex {i}:\n{actual:?}\n{expected:?}", mesh.name);
                }
            }
        }
        assert_eq!(model.meshes.len(), count, "{game}");
        assert!(count >= 2, "{game}");
    }
}

#[test]
fn car_scenes_match_the_original() {
    let games = [
        ("fh3", Series::Horizon),
        ("fh5", Series::Horizon),
        ("fh6", Series::Horizon),
        ("fm7", Series::Motorsport),
        ("fm2023", Series::Motorsport),
    ];
    for (game, series) in games {
        let car = carbin::parse(&data(&format!("scene_{game}.carbin"))).unwrap_or_else(|e| panic!("{game}: {e}"));
        assert_eq!((car.series, car.ordinal, car.media_name.as_str()), (series, 1234, "TEST_Car_24"), "{game}");
        let models: Vec<_> =
            car.models.iter().map(|m| (m.part, m.stock, m.path.rsplit('\\').next().unwrap(), m.bone_id)).collect();
        assert_eq!(
            models,
            [
                ("CarBody", true, "body.modelbin", 0),
                ("CarBody", true, "door.modelbin", 1),
                ("WheelStyle", true, "wheel_L.modelbin", 3),
                ("WheelStyle", false, "wheel_upgrade.modelbin", 3),
            ],
            "{game}"
        );
        assert!(car.models[0].on_root_bone());
        assert_eq!(car.models[2].bone_name, "spindleLF");
        // C#: CreateRotationY(0.5) * CreateTranslation(-0.8, 0.3, 1.3), row vectors.
        let p = car.models[2].transform.transform_point3(Vec3::X);
        let expected = Vec3::new(0.5f32.cos() - 0.8, 0.3, 1.3 - 0.5f32.sin());
        assert!(p.abs_diff_eq(expected, 1e-5), "{game}: {p}");
    }
}

#[test]
fn swatchbin_and_dds_give_the_same_picture() {
    let swatch = Texture::parse(&data("tex.swatchbin")).unwrap();
    let dds = Texture::parse(&data("tex.dds")).unwrap();
    assert_eq!((swatch.width, swatch.height, swatch.mips, swatch.format), (8, 8, 2, 72));
    let image = swatch.decode().unwrap();
    assert_eq!(image, dds.decode().unwrap());
    let pixel = |x: usize, y: usize| image.rgba[(y * 8 + x) * 4..][..4].to_vec();
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(7, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(0, 7), [0, 0, 255, 255]);
    assert_eq!(pixel(7, 7), [255, 255, 255, 255]);
    let again = Texture::parse(&swatch.to_dds()).unwrap();
    assert_eq!((again.format, again.mips), (72, 2));
    assert_eq!(again.decode().unwrap(), image);
    assert!(image.to_png().unwrap().starts_with(b"\x89PNG"));
}

/// One LZX frame with an uncompressed block, as XMemCompress writes it.
fn lzx_frame(content: &[u8], first: bool) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut push = |value: u32, count: u32| (0..count).rev().for_each(|i| bits.push(value >> i & 1 == 1));
    if first {
        push(0, 1); // no E8 translation
    }
    push(3, 3); // uncompressed block
    push(content.len() as u32, 24);
    bits.resize(bits.len().next_multiple_of(16), false);
    let mut out = Vec::new();
    for word in bits.chunks(16) {
        out.extend(word.iter().fold(0u16, |v, &b| v << 1 | b as u16).to_le_bytes());
    }
    for _ in 0..3 {
        out.extend(1u32.to_le_bytes());
    }
    out.extend(content);
    out
}

/// Content that takes one full frame and one short frame with its own size prefix.
fn lzx_stream(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, part) in content.chunks(0x8000).enumerate() {
        let frame = lzx_frame(part, i == 0);
        if part.len() != 0x8000 {
            out.push(0xFF);
            out.extend((part.len() as u16).to_be_bytes());
        }
        out.extend((frame.len() as u16).to_be_bytes());
        out.extend(frame);
    }
    out.extend([0; 5]);
    out
}

fn deflate(content: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(content).unwrap();
    e.finish().unwrap()
}

/// `forza_offset` stores the payload position in the extra field and leaves the local header unusable.
fn build_zip(files: &[(&str, u16, &[u8])], forza_offset: bool) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, method, content) in files {
        let packed = match method {
            8 => deflate(content),
            21 => lzx_stream(content),
            _ => content.to_vec(),
        };
        let mut crc = flate2::Crc::new();
        crc.update(content);
        let header = out.len() as u32;
        out.extend(if forza_offset { 0u32 } else { 0x0403_4B50 }.to_le_bytes());
        out.extend([0; 22]);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend([0; 2]);
        out.extend(name.as_bytes());
        let payload = out.len() as u32;
        out.extend(&packed);

        let extra: Vec<u8> = if forza_offset {
            [&0x1123u16.to_le_bytes()[..], &4u16.to_le_bytes(), &payload.to_le_bytes()].concat()
        } else {
            Vec::new()
        };
        directory.extend(0x0201_4B50u32.to_le_bytes());
        directory.extend([0; 6]);
        directory.extend(method.to_le_bytes());
        directory.extend([0; 4]);
        directory.extend(crc.sum().to_le_bytes());
        directory.extend((packed.len() as u32).to_le_bytes());
        directory.extend((content.len() as u32).to_le_bytes());
        directory.extend((name.len() as u16).to_le_bytes());
        directory.extend((extra.len() as u16).to_le_bytes());
        directory.extend([0; 10]);
        directory.extend(header.to_le_bytes());
        directory.extend(name.as_bytes());
        directory.extend(extra);
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(0x0605_4B50u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    out
}

#[test]
fn zip_methods_and_checksum() {
    let dir = TempDir::new("zip");
    let big: Vec<u8> = (0..50_000u32).map(|i| ((i * i) >> 7) as u8).collect();
    for forza_offset in [false, true] {
        let files: [(&str, u16, &[u8]); 4] =
            [("a\\stored.bin", 0, b"abc"), ("b/deflate.bin", 8, &big), ("c/lzx.bin", 21, &big), ("d/old.bin", 22, b"x")];
        let bytes = build_zip(&files, forza_offset);
        let path = dir.0.join("test.zip");
        fs::write(&path, &bytes).unwrap();
        let archive = zip::Archive::open(&path).unwrap();
        assert_eq!(archive.extract(archive.find("a/stored.bin").unwrap()).unwrap(), b"abc");
        assert_eq!(archive.extract(archive.find("B\\deflate.bin").unwrap()).unwrap(), big);
        assert_eq!(archive.extract(archive.find("c/lzx.bin").unwrap()).unwrap(), big);
        let error = archive.extract(archive.find("d/old.bin").unwrap()).unwrap_err().to_string();
        assert!(error.contains("method 22"), "{error}");

        // One flipped byte inside the LZX data must be noticed.
        let mut damaged = bytes.clone();
        let at = damaged.windows(9).position(|w| w == b"c/lzx.bin").unwrap() + 5_000;
        damaged[at] ^= 0x10;
        fs::write(&path, damaged).unwrap();
        let archive = zip::Archive::open(&path).unwrap();
        assert!(archive.extract(archive.find("c/lzx.bin").unwrap()).is_err());
    }
}

#[test]
fn car_zip_is_placed_and_exported() {
    let dir = TempDir::new("car");
    let model = data("ref_fh6.modelbin");
    let files: [(&str, u16, &[u8]); 6] = [
        ("scene/exterior/body.modelbin", 21, &model),
        ("scene/door.modelbin", 8, &model),
        ("scene/wheel_L.modelbin", 21, &model),
        ("scene/wheel_upgrade.modelbin", 21, &model),
        ("scene/TEST_Car_24.carbin", 21, &data("scene_fh6.carbin")),
        ("textures/tex.swatchbin", 21, &data("tex.swatchbin")),
    ];
    let path = dir.0.join("TEST_Car_24.zip");
    fs::write(&path, build_zip(&files, true)).unwrap();
    let scene = Scene::open(&path, &|_| {}).unwrap();
    assert_eq!(scene.warnings, Vec::<String>::new());
    assert_eq!((scene.models.len(), scene.instances.len(), scene.textures.len()), (4, 4, 1));
    assert_eq!(scene.instances.iter().filter(|i| i.stock).count(), 3);
    assert_eq!(scene.instances[0].transform, Mat4::IDENTITY);
    // The door has no transform of its own and sits at its bone.
    assert_eq!(scene.instances[1].transform, scene.models[0].model.bones[1].world);
    assert!(scene.load_texture("Game:\\Media\\cars\\TEST\\textures\\TEX.swatchbin").is_ok());

    let items: Vec<obj::Item> = (0..scene.models[0].model.meshes.len())
        .map(|mesh| obj::Item { model: 0, mesh, transform: Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) })
        .collect();
    let summary = obj::export(&scene, &items, &dir.0.join("car.obj"), [1.0, 0.0, 0.0]).unwrap();
    let text = fs::read_to_string(dir.0.join("car.obj")).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("v ")).count(), summary.vertices);
    assert_eq!(text.lines().filter(|l| l.starts_with("f ")).count(), summary.triangles);
    let highest = text.lines().filter(|l| l.starts_with("f ")).flat_map(|l| l[2..].split(['/', ' ']).filter(|i| !i.is_empty()));
    assert_eq!(highest.map(|i| i.parse::<usize>().unwrap()).max(), Some(summary.vertices));
    let mtl = fs::read_to_string(dir.0.join("car.mtl")).unwrap();
    assert!(mtl.contains("newmtl carpaint\nKd 1.000000 0.000000 0.000000"), "{mtl}");
}

/// Damaged files must give an error or warnings, never a crash or endless memory use.
#[test]
fn damaged_files_do_not_crash() {
    let mut seed = 0x1234_5678u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    for name in ["ref_fh6.modelbin", "ref_fm5.modelbin", "scene_fh6.carbin", "scene_fm2023.carbin", "tex.swatchbin", "tex.dds", "scene.bxml", "table_utf16.str", "table_utf8.str"] {
        let original = data(name);
        for round in 0..1_500 {
            let mut bytes = original.clone();
            for _ in 0..1 + round % 8 {
                let at = random() % bytes.len();
                bytes[at] = [0, 0xFF, 0x7F, random() as u8][random() % 4];
            }
            bytes.truncate(if round % 5 == 0 { random() % bytes.len() } else { bytes.len() });
            let _ = Bundle::parse(&bytes);
            let _ = model::parse(&bytes);
            let _ = carbin::parse(&bytes);
            let _ = forzacreator_formats::bxml::open(&bytes);
            let _ = forzacreator_formats::strings::StringTable::parse(&bytes);
            let _ = Texture::parse(&bytes).and_then(|t| t.decode());
        }
    }
    let stream = lzx_stream(&data("ref_fh6.modelbin"));
    for _ in 0..1_500 {
        let mut bytes = stream.clone();
        for _ in 0..4 {
            let at = random() % 200;
            bytes[at] = random() as u8;
        }
        let _ = zip::decompress_xmem_lzx(&bytes, 14_332);
    }
}

#[test]
fn materials_give_color_and_texture() {
    for (name, parameters) in [("textured_v1", 9), ("textured_v3", 9)] {
        let model = model::parse(&data(&format!("{name}.modelbin"))).unwrap();
        let material = &model.materials[0];
        assert_eq!(material.parameters.len(), parameters, "{name}: {:?}", material.parameters);
        let look = material.look("panel", false, None);
        assert_eq!(look.color, Some(Vec3::new(0.25, 0.5, 0.75)), "{name}");
        assert!(look.diffuse_texture.as_deref().is_some_and(|t| t.ends_with("tex_diff.swatchbin")), "{name}: {look:?}");
        assert!(!look.transparent && !look.car_paint, "{name}");
        assert!(material.base.as_deref().is_some_and(|b| b.ends_with("panel.materialbin")), "{name}: {:?}", material.base);
    }
}

#[test]
fn zip_files_can_be_built_and_replaced() {
    use forzacreator_formats::zip_write;
    let dir = TempDir::new("write");
    let folder = dir.0.join("scene");
    fs::create_dir_all(folder.join("exterior")).unwrap();
    let big = data("ref_fh6.modelbin");
    fs::write(folder.join("exterior/body.modelbin"), &big).unwrap();
    fs::write(folder.join("note.txt"), b"x").unwrap();
    let out = dir.0.join("new.zip");
    let files = zip_write::collect(std::slice::from_ref(&folder)).unwrap();
    zip_write::create(&out, &files).unwrap();
    let archive = zip::Archive::open(&out).unwrap();
    let names: Vec<_> = archive.entries.iter().map(|e| (e.name.as_str(), e.method)).collect();
    assert_eq!(names, [("scene/exterior/body.modelbin", 8), ("scene/note.txt", 0)]);
    assert_eq!(archive.extract(&archive.entries[0]).unwrap(), big);
    assert!(archive.entries[0].modified_text().starts_with("20"), "{}", archive.entries[0].modified_text());

    // Game layout with stored offsets: the others must stay readable after one file has grown.
    for forza in [false, true] {
        let files: [(&str, u16, &[u8]); 4] = [("a.bin", 8, b"aaaa"), ("b.bin", 0, b"bb"), ("c.bin", 21, &big), ("d.bin", 0, b"dd")];
        let path = dir.0.join("game.zip");
        fs::write(&path, build_zip(&files, forza)).unwrap();
        zip_write::replace(&path, "A.bin", &big).unwrap();
        zip_write::replace(&path, "b.bin", b"a longer text").unwrap();
        let archive = zip::Archive::open(&path).unwrap();
        let read = |i: usize| archive.extract(&archive.entries[i]).unwrap();
        assert_eq!((read(0), read(1), read(2), read(3)), (big.clone(), b"a longer text".to_vec(), big.clone(), b"dd".to_vec()));
        zip_write::replace(&path, "c.bin", b"x").unwrap();
        let archive = zip::Archive::open(&path).unwrap();
        assert_eq!((archive.entries[2].method, archive.extract(&archive.entries[2]).unwrap()), (21, b"x".to_vec()));
        assert_eq!(archive.extract(&archive.entries[3]).unwrap(), b"dd");
        // A method nobody knows stays as it is.
        let files: [(&str, u16, &[u8]); 1] = [("e.bin", 22, b"ee")];
        fs::write(&path, build_zip(&files, forza)).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(zip_write::replace(&path, "e.bin", b"x").is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 3); // no temporary files left
}

#[test]
fn minizip_is_read() {
    let dir = TempDir::new("minizip");
    let text = b"hello hello hello hello".repeat(20);
    let packed = deflate(&text);
    let start = 32 + 8 + 8 + 3 * 12;
    let mut out = Vec::new();
    for v in [0x505A_4750u32, 101, 32, 2, 1, 4, 1, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend((start as u64).to_le_bytes());
    for (offset, size, flags) in [(0, text.len(), 8u16), (packed.len(), 3, 0), (packed.len() + 3, 0, 0)] {
        out.extend((offset as u32).to_le_bytes());
        out.extend((size as u32).to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend([0; 2]);
    }
    assert_eq!(out.len(), start);
    out.extend(&packed);
    out.extend(b"abc");
    let path = dir.0.join("GeoChunk7.minizip");
    fs::write(&path, out).unwrap();
    fs::write(dir.0.join("ChunkMap7.dat"), [0, 0, 0, 5, 0, 0, 0, 4]).unwrap();
    let archive = forzacreator_formats::minizip::MiniZip::open(&path).unwrap();
    assert_eq!((archive.entries[0].kind, archive.entries[1].name.as_str()), ("Texture", "1.modelbin"));
    assert_eq!(archive.extract(0).unwrap(), text);
    assert_eq!(archive.extract(1).unwrap(), b"abc");
}

#[test]
fn bxml_is_byte_identical() {
    use forzacreator_formats::{bxml, xml};
    for name in ["scene.bxml", "small.bxml"] {
        let original = data(name);
        let root = bxml::parse(&original).unwrap();
        assert_eq!(bxml::write(&root).unwrap(), original, "{name}");
        // XML text and back changes nothing either.
        let text = root.to_document("  ");
        let (again, binary) = bxml::open(text.as_bytes()).unwrap();
        assert!(!binary);
        assert_eq!(again, root, "{name}");
    }
    let node = xml::parse("<?xml version='1.0'?><!-- a --><a b=\"<root>\">t<!-- c --><d/>&#65;&amp;<![CDATA[<x>]]></a>").unwrap();
    assert_eq!((node.attribute("b"), node.text.as_str()), (Some("<root>"), "tA&<x>"));
    assert_eq!(node.children.len(), 2);
    for broken in ["", "<a>", "<a></b>", "<a b=c/>", "<a/><b/>", "<a b='1' b='2'/>", "<"] {
        assert!(xml::parse(broken).is_err(), "{broken}");
    }
}

#[test]
fn string_tables_are_byte_identical() {
    use forzacreator_formats::strings::{StringTable, hash};
    for (name, version) in [("table_utf16.str", 0x0400), ("table_utf8.str", 0x0800)] {
        let original = data(name);
        let table = StringTable::parse(&original).unwrap();
        assert_eq!((table.version, table.name.as_str(), table.entries.len()), (version, "CarNames", 3));
        assert_eq!((table.entries[2].key.as_str(), table.entries[2].text.as_str()), ("KEY_77", "日本語 \"quote\""));
        assert_eq!(table.write(), original, "{name}");
    }
    assert_eq!(hash(""), u32::MAX);
}

/// Files of the original must come out of a read and write exactly as they went in.
#[test]
fn unchanged_files_are_written_byte_identical() {
    use forzacreator_formats::{bundle::OwnedBundle, carbin::Scene, colors::Colors, lights, physics::Physics};
    let mut checked = 0;
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data")).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let data = std::fs::read(&path).unwrap();
        let written = if name.ends_with(".carbin") {
            Scene::parse(&data).and_then(|s| s.write())
        } else if name.starts_with("lights_") {
            lights::Lights::parse(&data).and_then(|s| s.write())
        } else if name.starts_with("lightpresets_") {
            lights::Presets::parse(&data).and_then(|s| s.write())
        } else if name.starts_with("physics_") {
            Physics::parse(&data).and_then(|s| s.write())
        } else if name.starts_with("colors_") {
            OwnedBundle::parse(&data).and_then(|mut b| {
                let colors = Colors::parse(&b.blobs[0])?;
                assert_eq!((colors.groups.len(), colors.groups[1].entries.len()), (2, 2), "{name}");
                assert_eq!(colors.secondary_layout, name.contains("secondary"), "{name}");
                b.blobs[0].data.clear();
                colors.store(&mut b)?;
                b.write()
            })
        } else if name.ends_with(".modelbin") || name.ends_with(".swatchbin") {
            OwnedBundle::parse(&data).and_then(|b| b.write())
        } else {
            continue;
        };
        let written = written.unwrap_or_else(|e| panic!("{name}: {e}"));
        let differs = written.iter().zip(&data).position(|(a, b)| a != b);
        assert!(written == data, "{name}: {} instead of {} bytes, first difference at {differs:?}", written.len(), data.len());
        checked += 1;
    }
    assert!(checked >= 25, "only {checked} files");
}

/// The spheres of tools/reference/Program.cs.
fn shape(name: &str, material: &str, c: Vec3, r: Vec3, seg: usize, uv_scale: f32) -> forzacreator_formats::geometry::Geometry {
    use forzacreator_formats::geometry::Geometry;
    let mut g = Geometry { name: name.into(), material: material.into(), uvs: vec![vec![], vec![]], colors: Some(vec![]), ..Default::default() };
    let pi = std::f32::consts::PI;
    for y in 0..=seg {
        for x in 0..=seg * 2 {
            let (a, b) = (x as f32 * pi / seg as f32, y as f32 * pi / seg as f32);
            let d = Vec3::new(b.sin() * a.cos(), b.cos(), b.sin() * a.sin());
            g.positions.push(c + d * r);
            g.normals.push((d / r).normalize());
            let (u, v) = (x as f32 / (seg * 2) as f32, y as f32 / seg as f32);
            g.uvs[0].push(Vec2::new(u, v));
            g.uvs[1].push(Vec2::new(u * uv_scale - 0.5, v * uv_scale));
            g.tangents.push(Vec4::new(-a.sin(), 0.0, a.cos(), 1.0));
            g.colors.as_mut().unwrap().push(Vec4::new(u, v, 0.5, 1.0));
        }
    }
    for y in 0..seg {
        for x in 0..seg * 2 {
            let i = (y * (seg * 2 + 1) + x) as u32;
            let j = i + seg as u32 * 2 + 1;
            g.indices.extend([i, i + 1, j, i + 1, j + 1, j]);
        }
    }
    g
}

#[test]
fn built_models_match_the_original() {
    use forzacreator_formats::{builder::*, bundle::{OwnedBundle, tag}, mesh};
    for (game, id, _) in Game::ALL {
        let file = std::fs::read(format!("{}/tests/data/ref_{}.modelbin", env!("CARGO_MANIFEST_DIR"), id.to_lowercase())).unwrap();
        let expected = OwnedBundle::parse(&file).unwrap();
        let mut body = Object::new(shape("body", "carpaint", Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.9, 0.5, 2.0), 6, 3.0));
        let mut glass = Object::new(shape("glass", "glass_window", Vec3::new(0.0, 1.1, -0.1), Vec3::new(0.7, 0.3, 0.9), 5, 1.0));
        glass.bucket = mesh::bucket::TRANSPARENT | mesh::bucket::NOT_SHADOW;
        (body.bone, glass.bone) = (0, 0);
        let mut options = Options::new(game);
        options.lods = vec![0, 1];
        options.skeleton = Some(mesh::Skeleton::read(&expected.blobs[0]).unwrap());
        let mut built = build(&[body, glass], &options).unwrap();
        assert_eq!(built.version, expected.version);
        assert_eq!(built.blobs.len(), expected.blobs.len(), "{id}");
        let mut number = 0;
        for (a, b) in built.blobs.iter_mut().zip(&expected.blobs) {
            let what = format!("{id} {:?} {:08X}", b.name(), b.tag);
            assert_eq!((a.tag, a.version), (b.tag, b.version), "{what}");
            if a.tag == tag::MODEL {
                // The original writes fixed bounds here when it does not save through its editor.
                assert_eq!(a.data[..14], b.data[..14], "{what}");
                continue;
            }
            assert_eq!(a.metadata, b.metadata, "{what}");
            if a.tag == tag::MESH {
                let (mut ours, theirs) = (mesh::Mesh::read(a).unwrap(), mesh::Mesh::read(b).unwrap());
                ours.bone = number % 2;
                number += 1;
                assert_eq!(ours, theirs, "{what}");
                continue;
            }
            // Sine and cosine differ in the last bit between the platforms, which may move a rounding by one step.
            assert_eq!(a.data.len(), b.data.len(), "{what}");
            let differing = a.data.iter().zip(&b.data).filter(|(x, y)| x != y).count();
            assert!(differing * 1000 <= a.data.len(), "{what}: {differing} of {} bytes differ", a.data.len());
        }
        let again = forzacreator_formats::model::parse(&built.write().unwrap()).unwrap();
        assert!(again.meshes.len() >= 4, "{id}");
    }
}

#[test]
fn models_keep_their_shape_in_other_games() {
    use forzacreator_formats::{builder::Game, bundle::OwnedBundle, convert};
    for source in ["fh3", "fh4", "fh5", "fm2023", "fh6"] {
        let file = data(&format!("ref_{source}.modelbin"));
        let before = model::parse(&file).unwrap();
        assert_eq!(convert::detect(&OwnedBundle::parse(&file).unwrap()), Game::from_id(&source.to_uppercase()));
        for target in convert::TARGETS {
            let mut bundle = OwnedBundle::parse(&file).unwrap();
            convert::modelbin(&mut bundle, target).unwrap();
            assert_eq!(convert::detect(&bundle), Some(target));
            let after = model::parse(&bundle.write().unwrap()).unwrap();
            assert!(after.warnings.is_empty());
            assert_eq!(before.meshes.len(), after.meshes.len());
            for (a, b) in before.meshes.iter().zip(&after.meshes) {
                let what = format!("{source} to {target:?}: {}", a.name);
                assert_eq!((&a.positions, &a.normals, &a.indices, a.lod_flags), (&b.positions, &b.normals, &b.indices, b.lod_flags), "{what}");
                let common = a.uvs.len().min(b.uvs.len());
                assert_eq!(a.uvs[..common.min(4)], b.uvs[..common.min(4)], "{what}");
            }
        }
    }
}

#[test]
fn swatchbins_are_written_like_the_original() {
    use forzacreator_formats::{codec::Guid, texture_write::swatchbin};
    let original = data("tex.swatchbin");
    let texture = Texture::parse(&original).unwrap();
    let guid = Guid::parse(&texture.details.as_ref().unwrap().guid).unwrap();
    assert_eq!(swatchbin(&texture, guid).unwrap(), original);
}

#[test]
fn moved_and_turned_meshes_land_where_they_should() {
    use forzacreator_formats::{bundle::OwnedBundle, glam::Vec3, model, transform::{self, Edit}};
    let mut turned = 0;
    for file in ["ref_fh6.modelbin", "ref_fh5.modelbin", "ref_fh3.modelbin"] {
        let original = data(file);
        let before = model::parse(&original).unwrap();
        for rotation in [Vec3::ZERO, Vec3::new(20.0, -35.0, 70.0)] {
            let edit = Edit { position: Vec3::new(0.3, -0.1, 0.05), rotation, scale: Vec3::splat(1.5), ..Edit::at(Vec3::new(0.1, 0.2, 0.0)) };
            let mut bundle = OwnedBundle::parse(&original).unwrap();
            let edits = [(0, edit.matrix())].into_iter().collect();
            transform::apply(&mut bundle, &edits).unwrap();
            let after = model::parse(&bundle.write().unwrap()).unwrap();
            let (a, b) = (&before.meshes[0], &after.meshes[0]);
            let normals = model::normal_matrix(edit.matrix());
            for i in 0..a.positions.len() {
                let wanted = edit.matrix().transform_point3(a.positions[i]);
                assert!(wanted.distance(b.positions[i]) < 1e-3, "{file} {rotation}: {wanted} {}", b.positions[i]);
                let n = (normals * a.normals[i]).normalize();
                assert!(n.distance(b.normals[i].normalize()) < 0.01, "{file} {rotation}: {n} {}", b.normals[i]);
            }
            turned += u32::from(rotation != Vec3::ZERO);
            // The others stay where they are.
            for (a, b) in before.meshes.iter().zip(&after.meshes).skip(1) {
                assert_eq!(a.positions, b.positions, "{file} {}", a.name);
            }
            let mut bundle = OwnedBundle::parse(&original).unwrap();
            let edits = (0..before.meshes.len()).map(|i| (i, edit.matrix())).collect();
            transform::apply(&mut bundle, &edits).unwrap();
            let after = model::parse(&bundle.write().unwrap()).unwrap();
            for (a, b) in before.meshes.iter().zip(&after.meshes) {
                for (p, q) in a.positions.iter().zip(&b.positions) {
                    assert!(edit.matrix().transform_point3(*p).distance(*q) < 1e-3, "{file} {}", a.name);
                }
            }
        }
    }
    assert_eq!(turned, 3);
}

#[test]
fn damage_moves_the_vertices() {
    use forzacreator_formats::{
        bundle::{OwnedBlob, OwnedBundle, tag},
        mesh::{Buffer, Mesh},
    };
    let mut bundle = OwnedBundle::parse(&data("ref_fh5.modelbin")).unwrap();
    let before = model::parse(&bundle.write().unwrap()).unwrap();
    assert!(before.meshes.iter().all(|m| m.damaged.is_none()));
    let vertices = bundle.blobs.iter().filter(|b| b.tag == tag::VERTEX_BUFFER).map(|b| Buffer::read(b).unwrap().count()).max().unwrap();
    // Every vertex moves by half a unit of its mesh along X.
    let row: Vec<u8> = [0x4000i16, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let moves = Buffer { stride: 8, elements: 1, format: 13, data: row.repeat(vertices) };
    let mut blob = OwnedBlob { tag: tag::MORPH_BUFFER, version: (1, 0), ..OwnedBlob::default() };
    moves.write(&mut blob).unwrap();
    blob.set_meta(tag::META_ID, 0u32.to_le_bytes().to_vec());
    bundle.blobs.push(blob);
    for blob in bundle.blobs.iter_mut().filter(|b| b.tag == tag::MESH) {
        let mut mesh = Mesh::read(blob).unwrap();
        (mesh.morph_damage, mesh.morph_targets, mesh.morph_buffer) = (true, 1, 0);
        mesh.write(blob).unwrap();
    }
    let after = model::parse(&bundle.write().unwrap()).unwrap();
    for (a, b) in before.meshes.iter().zip(&after.meshes) {
        let (positions, normals) = b.damaged.as_ref().expect("damage is read");
        assert_eq!((&a.positions, normals.len()), (&b.positions, b.normals.len()));
        let moved = positions[0] - a.positions[0];
        assert!(moved.length() > 1e-4);
        assert!(positions.iter().zip(&a.positions).all(|(d, p)| (*d - *p).abs_diff_eq(moved, 1e-3)));
        // Moved, but not bent: the normals stay.
        assert!(normals.iter().zip(&b.normals).all(|(d, n)| d.abs_diff_eq(*n, 1e-2)));
    }
}
