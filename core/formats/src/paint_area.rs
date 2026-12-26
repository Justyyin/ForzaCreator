//! Which paint of the car a surface takes. The car file names an area for every material: "Body", "Hood", "Mirror"
//! or "Wing". A surface of the cabin that is listed under "Hood" changes together with the hood.

use crate::{
    Error, Result,
    builder,
    bundle::{OwnedBundle, tag},
    carbin,
    paints,
    params::{Parameter, Parameters, Value},
};
use glam::Vec3;

pub const AREAS: [(&str, &str); 4] = [("Hood", "Hood"), ("Body", "Body"), ("Mirror", "Mirrors"), ("Wing", "Wing")];

/// First version of a model entry that stores areas by name (FH6). Before, they are numbers that differ by car.
const NAMED: u16 = 21;

/// Number of an area: FNV-1a over its name
pub fn code(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

/// The areas this car can use, with their numbers
pub fn codes(scene: &carbin::Scene) -> Vec<(&'static str, u64)> {
    if scene.models().any(|m| m.version >= NAMED) {
        return AREAS.iter().map(|a| (a.0, code(a.0))).collect();
    }
    // Taken from the parts that have it
    let find = |area: &'static str| {
        let paint = |m: &&carbin::Model| {
            let (file, word) = (m.file_name().to_lowercase(), area.to_lowercase());
            file.starts_with(&word) || word == "mirror" && file.contains(&word)
        };
        let entry = scene.models().filter(paint).flat_map(|m| &m.material_indexes).find(|e| e.0.to_lowercase().starts_with("carpaint"))?;
        Some((area, entry.1))
    };
    let found: Vec<(&str, u64)> = AREAS.iter().filter_map(|a| find(a.0)).collect();
    let body = found.iter().find(|f| f.0 == "Body").map(|f| f.1);
    // The same number as the body means that the car has no area of its own there.
    found.into_iter().filter(|f| f.0 == "Body" || Some(f.1) != body).collect()
}

/// The last parts of a path, enough to know a model of the car again
fn same_file(a: &str, b: &str) -> bool {
    let ends = |p: &str| {
        let p = p.replace('\\', "/").to_lowercase();
        p.find("scene/").map_or(p.clone(), |i| p[i..].to_owned())
    };
    ends(a) == ends(b)
}

/// Area of a material, as its number
pub fn area_of(scene: &carbin::Scene, model: &str, material: &str) -> Option<u64> {
    let entry = scene.models().filter(|m| same_file(&m.path, model)).flat_map(|m| &m.material_indexes).find(|e| e.0.eq_ignore_ascii_case(material))?;
    (entry.1 != 0).then_some(entry.1)
}

/// Puts materials of a model into an area. Returns how many entries changed.
pub fn assign(scene: &mut carbin::Scene, model: &str, material: &str, area: u64) -> usize {
    let mut changed = 0;
    scene.for_each_model(|m| {
        if !same_file(&m.path, model) {
            return;
        }
        match m.material_indexes.iter_mut().find(|e| e.0.eq_ignore_ascii_case(material)) {
            Some(entry) if entry.1 == area => {}
            Some(entry) => (entry.1, changed) = (area, changed + 1),
            None => {
                m.material_indexes.push((material.into(), area));
                changed += 1;
            }
        }
    });
    changed
}

/// What the painted surface feels like
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// With the grain the material already has
    Same,
    /// Leather, Alcantara or fabric, by its place in [`COVERS`]
    Cover(usize),
    Matte,
    Satin,
    Gloss,
    Metallic,
    Pearl,
    TwoTone,
    /// A paint of the game, by its place in [`paints::all`]
    Library(usize),
}

/// What seats, doors and dashboards are covered with. The textures are the ones of the game's library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Leather,
    Fabric,
}

pub struct Cover {
    pub name: &'static str,
    pub kind: Kind,
    /// Quilted in diamonds
    pub quilted: bool,
    folder: &'static str,
    normal: &'static str,
    rmao: &'static str,
}

const fn cover(name: &'static str, kind: Kind, quilted: bool, folder: &'static str, normal: &'static str, rmao: &'static str) -> Cover {
    Cover { name, kind, quilted, folder, normal, rmao }
}

const ALCANTARA: usize = 5;
pub const COVERS: [Cover; 11] = [
    cover("Nappa leather", Kind::Leather, false, "leather\\nappa_leather", "nappa_leather_normal_5ihgmz6", "nappa_leather_rmao_0iee71u"),
    cover("Leather, fine grain", Kind::Leather, false, "leather\\bull_leather_small_grain", "bull_leather_small_grain_normal_6dttuvi", "bull_leather_small_grain_rmao_odt6ty7"),
    cover("Leather, coarse grain", Kind::Leather, false, "leather\\bull_leather_large_grain", "bull_leather_large_grain_normal_gocqaxd", "bull_leather_large_grain_rmao_1pypejb"),
    cover("Lambskin", Kind::Leather, false, "leather", "lambskin_leather_normal_7hir5zq", "lambskin_leather_rmao_f1btson"),
    cover("Leather, diamond quilted", Kind::Leather, true, "leather", "diamond_quilt_normal_s8km669", "diamond_quilt_rmao_15grz3h"),
    cover("Alcantara", Kind::Fabric, false, "fabrics\\alcantara_microfibre", "alcantara_microfibre_normal_h6jm4kn", "alcantara_microfibre_rmao_0sbfk04"),
    cover("Alcantara, diamond stitched", Kind::Fabric, true, "fabrics\\alcantara_topstitch_diamond", "alcantara_topstitch_diamond_normal_gyq98y1", "alcantara_topstitch_diamond_rmao_onn72s1"),
    cover("Fabric", Kind::Fabric, false, "fabrics", "cotton_natural_normal_94ib71e", "cotton_natural_rmao_n7sa6sf"),
    cover("Felt", Kind::Fabric, false, "fabrics\\felt_rough", "felt_rough_normal_0jkvjyv", "felt_rough_rmao_yzmm14n"),
    cover("Nylon webbing", Kind::Fabric, false, "fabrics\\nylon_webbing", "nylon_webbing_normal_zf1cu7p", "nylon_webbing_rmao_syqk3za"),
    cover("Carpet", Kind::Fabric, false, "fabrics", "carpet_normal_ehnlo1f", "carpet_rmao_hwjq1i4"),
];

pub const SURFACES: [(Surface, &str); 7] = [
    (Surface::Same, "As before"),
    (Surface::Matte, "Matte"),
    (Surface::Satin, "Satin"),
    (Surface::Gloss, "Gloss"),
    (Surface::Metallic, "Metallic"),
    (Surface::Pearl, "Pearl"),
    (Surface::TwoTone, "Two-tone"),
];

const NORMAL: u32 = 0xF9E8_078D;
const SURFACE: u32 = 0x8D9C_56EF;
const COLOR: u32 = 0xC0CB_2820;
const CLEAR_COAT: u32 = 0x22CB_725E;
const FLAKES: u32 = 0x604B_A06B;
const ORANGE_PEEL: u32 = 0xAB37_8776;
const ROUGHNESS: u32 = 0x4E28_2123;
const STRENGTH: u32 = 0xCD6B_029B;
const FLAKE_COLOR: u32 = 0x38B5_6360;
const FLAKE_ROUGHNESS: u32 = 0x4E54_7D2C;
const COAT_ROUGHNESS: u32 = 0x18A5_39DD;
const FLOP_COLOR: u32 = 0x682D_B27E;
const FLOP_ON: u32 = 0xB10F_D456;
const FLOP_POWER: u32 = 0x194C_4F17;
const PAINT: &str = "_fmnext\\carpaint_default\\carpaint.materialbin";
const TEXTURES: &str = "Game:\\Media\\cars\\_library\\textures\\_fmnext\\";

fn base_of(inner: &OwnedBundle) -> String {
    let blob = inner.first(tag::MATERIAL_RESOURCE);
    blob.map(|b| String::from_utf8_lossy(&b.data).to_lowercase()).unwrap_or_default()
}

pub fn is_paint(base: &str) -> bool {
    let base = base.to_lowercase().replace('/', "\\");
    base.ends_with("\\carpaint.materialbin") || base.ends_with("\\carpaint_secondary.materialbin")
}

/// Grain of the library, for materials that do not name their own
fn grain(surface: Surface, base: &str) -> Option<[String; 2]> {
    let cover = match surface {
        Surface::Cover(i) => COVERS.get(i)?,
        Surface::Same if base.contains("leather") => &COVERS[0],
        Surface::Same if base.contains("fabric") || base.contains("alcantara") => &COVERS[ALCANTARA],
        _ => return None,
    };
    Some([cover.normal, cover.rmao].map(|f| format!("{TEXTURES}{}\\swatches\\{f}.swatchbin", cover.folder)))
}

/// Makes a material take the paint of the car. `color` is what it shows until the car is painted, as stored (linear);
/// `second` is the color two-tone paint has from the side.
pub fn make_paint(bundle: &mut OwnedBundle, material: &str, surface: Surface, color: Vec3, second: Vec3) -> Result<()> {
    let blob = bundle.blobs.iter_mut().find(|b| b.tag == tag::MATERIAL_INSTANCE && b.name().is_some_and(|n| n.eq_ignore_ascii_case(material)));
    let blob = blob.ok_or_else(|| Error(format!("The material {material} is no longer in the file")))?;
    let old = OwnedBundle::parse(&blob.data)?;
    let base = base_of(&old);
    if surface == Surface::Same && base.contains("\\carpaint.materialbin") {
        return Ok(());
    }
    if let Surface::Library(number) = surface {
        let paint = paints::all().get(number).ok_or_else(|| Error("This paint is not known".into()))?;
        let path = format!("_fmnext\\{}.materialbin", paint.path.replace('/', "\\"));
        let mut list = Vec::new();
        let mut set = |hash: u32, color: Vec3| list.push(Parameter { version: (3, 4), hash, value: Value::Color(color.extend(1.0)), ..Parameter::default() });
        let usual = Vec3::from(paint.color.map(|c| f32::from(c) / 255.0)).powf(2.2);
        if !color.abs_diff_eq(usual, 1e-3) {
            paint.tint.iter().for_each(|h| set(*h, color));
        }
        if let Some(hash) = paint.second {
            set(hash, second);
        }
        blob.data = based_on(&path, list)?;
        return Ok(());
    }
    let own = old.first(tag::MATERIAL_PARAMETERS).map(Parameters::read).transpose()?.unwrap_or_default();
    let mut list: Vec<Parameter> = Vec::new();
    let mut set = |hash: u32, value: Value| list.push(Parameter { version: (3, 4), hash, value, ..Parameter::default() });
    // Roughness of the clear coat and share of flakes, as the game's own matte, metallic and pearl paints have them
    let lacquer = match surface {
        Surface::Matte => Some((0.27, 0.0)),
        Surface::Satin => Some((0.13, 0.0)),
        Surface::Gloss => Some((0.02, 0.0)),
        Surface::Metallic => Some((0.02, 0.6)),
        Surface::Pearl => Some((0.02, 0.25)),
        Surface::TwoTone => Some((0.02, 0.6)),
        Surface::Same | Surface::Cover(_) | Surface::Library(_) => None,
    };
    if let Some((rough, flakes)) = lacquer {
        set(COAT_ROUGHNESS, Value::Float(rough));
        set(FLAKES, Value::Float(flakes));
        if flakes > 0.0 {
            let light = match surface {
                Surface::Pearl => Vec3::new(0.74, 0.88, 1.0),
                Surface::TwoTone => second,
                _ => color.lerp(Vec3::ONE, 0.35),
            };
            set(FLAKE_COLOR, Value::Color(light.extend(1.0)));
            set(FLAKE_ROUGHNESS, Value::Float(0.4));
        }
        if surface == Surface::TwoTone {
            set(FLOP_COLOR, Value::Color(second.extend(1.0)));
            set(FLOP_ON, Value::Bool(true));
            set(FLOP_POWER, Value::Float(1.2));
        }
    } else {
        let texture = |hash: u32| own.list.iter().find(|p| p.hash == hash).map(|p| p.value.clone()).filter(|_| surface == Surface::Same);
        let library = grain(surface, &base);
        let fabric = matches!(surface, Surface::Cover(i) if COVERS.get(i).is_some_and(|c| c.kind == Kind::Fabric));
        for (i, hash) in [NORMAL, SURFACE].into_iter().enumerate() {
            let named = library.as_ref().map(|g| Value::Texture { path: g[i].clone(), hash: 0 });
            if let Some(value) = texture(hash).or(named) {
                set(hash, value);
            }
        }
        for hash in [CLEAR_COAT, FLAKES, ORANGE_PEEL] {
            set(hash, Value::Float(0.0));
        }
        let number = |hash: u32, other: f32| match own.list.iter().find(|p| p.hash == hash).map(|p| &p.value) {
            Some(Value::Float(v)) if surface == Surface::Same => *v,
            _ => other,
        };
        set(ROUGHNESS, Value::Float(number(ROUGHNESS, if fabric { 0.5 } else { 0.32 })));
        set(STRENGTH, Value::Float(number(STRENGTH, 1.3)));
    }
    set(COLOR, Value::Color(color.extend(1.0)));
    blob.data = based_on(PAINT, list)?;
    Ok(())
}

/// Content of a material that is based on a file of the game's library
fn based_on(path: &str, list: Vec<Parameter>) -> Result<Vec<u8>> {
    let mut new = OwnedBundle::parse(&builder::library_material("carpaint", Some(path))?.data)?;
    let parameters = new.first_mut(tag::MATERIAL_PARAMETERS).ok_or_else(|| Error("The new material has no parameters".into()))?;
    Parameters { list, trailing: vec![0; 12] }.write(parameters)?;
    new.write()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        builder::{Game, Object, Options},
        geometry::Geometry,
        model,
    };

    #[test]
    fn areas_have_the_numbers_of_the_game() {
        // As in the car files of FH6
        assert_eq!(code("Hood"), 0x6AC1_E9D8_7FE5_D953);
        assert_eq!(code("Body"), 0xF7DB_E8A7_C839_A675);
        assert_eq!(code("Mirror"), 0x1E5F_F0F5_0C74_1122);
        assert_eq!(code("Wing"), 0xCD48_1102_53EE_319A);
    }

    #[test]
    fn a_seat_follows_the_hood() {
        let mut scene = carbin::Scene::parse(include_bytes!("../tests/data/scene_fh6.carbin")).unwrap();
        let path = scene.models().next().unwrap().path.clone();
        let before = scene.models().count();
        assert_eq!(codes(&scene).len(), 4);
        assert_eq!(area_of(&scene, &path, "leather"), None);
        assert!(assign(&mut scene, &path, "leather", code("Hood")) > 0);
        assert_eq!(assign(&mut scene, &path, "LEATHER", code("Hood")), 0);
        let again = carbin::Scene::parse(&scene.write().unwrap()).unwrap();
        assert_eq!((area_of(&again, &path, "leather"), again.models().count()), (Some(code("Hood")), before));

        let seat = Geometry {
            name: "seat".into(),
            material: "leather".into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uvs: vec![vec![glam::Vec2::ZERO; 3]],
            indices: vec![0, 1, 2],
            ..Geometry::default()
        };
        let mut bundle = builder::build(&[Object::new(seat)], &Options::new(Game::Fh6)).unwrap();
        make_paint(&mut bundle, "leather", Surface::Cover(0), Vec3::new(0.5, 0.0, 0.0), Vec3::ONE).unwrap();
        let model = model::parse(&bundle.write().unwrap()).unwrap();
        let material = model.materials.iter().find(|m| m.name == "leather").unwrap();
        assert!(is_paint(material.base.as_deref().unwrap()));
        assert_eq!(material.parameters.len(), 8);
        assert_eq!(COVERS[ALCANTARA].name, "Alcantara");
        for surface in SURFACES.map(|s| s.0).into_iter().chain((0..COVERS.len()).map(Surface::Cover)) {
            make_paint(&mut bundle, "leather", surface, Vec3::ONE, Vec3::X).unwrap();
            assert!(model::parse(&bundle.write().unwrap()).unwrap().warnings.is_empty());
        }
        let chrome = paints::all().iter().position(|p| p.path == "usercustomizable/chromiumpolished").unwrap();
        make_paint(&mut bundle, "leather", Surface::Library(chrome), Vec3::X, Vec3::ONE).unwrap();
        let model = model::parse(&bundle.write().unwrap()).unwrap();
        let base = model.materials[0].base.clone().unwrap().to_lowercase();
        assert!(base.ends_with("\\_fmnext\\usercustomizable\\chromiumpolished.materialbin"), "{base}");
        assert_eq!(model.materials[0].parameters.len(), 2);
        assert!(make_paint(&mut bundle, "nothing", Surface::Same, Vec3::ONE, Vec3::ONE).is_err());
    }
}
