//! Car scene (.carbin): which models a car consists of and where they sit.

use crate::{
    Result, err,
    codec::{self, Codec, Guid},
};
use glam::{Mat4, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Series {
    Motorsport,
    #[default]
    Horizon,
}

/// Names of the part types; the position is the number in FM2023. Older games have no "Ballast".
pub const PART_TYPES: [&str; 46] = [
    "Engine", "Drivetrain", "CarBody", "Motor", "Brakes", "SpringDamper", "AntiSwayFront", "AntiSwayRear",
    "TireCompound", "RearWing", "RimSizeFront", "RimSizeRear", "Camshaft", "Valves", "Displacement",
    "PistonsCompression", "FuelSystem", "Ignition", "Exhaust", "Intake", "Flywheel", "Manifold",
    "RestrictorPlate", "OilCooling", "SingleTurbo", "TwinTurbo", "QuadTurbo", "SuperchargerCSC",
    "SuperchargerDSC", "Intercooler", "Clutch", "Transmission", "Driveline", "Differential", "FrontBumper",
    "RearBumper", "Hood", "SideSkirts", "TireWidthFront", "TireWidthRear", "WeightReduction",
    "ChassisStiffness", "Ballast", "MotorParts", "WheelStyle", "Aspiration",
];
const BALLAST: u32 = 42;

pub fn part_name(kind: u32) -> &'static str {
    PART_TYPES.get(kind as usize).copied().unwrap_or("Other")
}

/// Bits of `Model::draw_groups` with the names the editor shows.
pub const DRAW_GROUPS: [(i32, &str); 8] = [
    (1, "Exterior"),
    (2, "Cockpit"),
    (4, "Shadow"),
    (8, "Hood"),
    (16, "Reflection"),
    (32, "No Driver"),
    (64, "Reflection No Driver"),
    (128, "Proxy"),
];
pub const LODS: [&str; 7] = ["LODS", "LOD0", "LOD1", "LOD2", "LOD3", "LOD4", "LOD5"];

/// Games as the editors offer them: name, scene version, model version, series.
pub const GAMES: [(&str, u16, u16, Series); 7] = [
    ("Forza Motorsport 5 (Scene v5, Model v14)", 5, 14, Series::Motorsport),
    ("Forza Motorsport 6/7 (Scene v5, Model v17)", 5, 17, Series::Motorsport),
    ("Forza Motorsport 2023 (Scene v10-11, Model v21)", 10, 21, Series::Motorsport),
    ("Forza Horizon 2 (Scene v5, Model v15)", 5, 15, Series::Horizon),
    ("Forza Horizon 3/4 (Scene v5, Model v16)", 5, 16, Series::Horizon),
    ("Forza Horizon 5 (Scene v6, Model v18)", 6, 18, Series::Horizon),
    ("Forza Horizon 6 (Scene v7, Model v21)", 7, 21, Series::Horizon),
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub version: u16,
    pub series: Series,
    pub build_guid: Guid,
    pub build_strict: bool,
    pub ordinal: u32,
    pub media_name: String,
    pub skeleton_path: String,
    pub lods: u16,
    pub parts: Vec<Part>,
    pub upgradable: Vec<UpgradablePart>,
    pub unknown_v6: bool,
    pub unknown_v7: bool,
    /// Bytes after the known end of the file, kept as they are
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bounds {
    pub min: Vec4,
    pub max: Vec4,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub version: u16,
    /// Index into `PART_TYPES`
    pub kind: u32,
    pub models: Vec<Model>,
    pub bounds: Bounds,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpgradablePart {
    pub version: u16,
    pub kind: u32,
    pub upgrades: Vec<Upgrade>,
    /// Models with the upgrades they belong to (from version 3)
    pub models: Vec<SharedModel>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Upgrade {
    pub version: u16,
    pub level: u8,
    pub is_stock: bool,
    pub id: i32,
    pub car_body_id: i32,
    pub parent_is_stock: bool,
    /// Only before version 3
    pub models: Vec<Model>,
    pub bounds: Bounds,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SharedModel {
    pub upgrade_ids: Vec<i32>,
    pub model: Model,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub version: u16,
    pub path: String,
    pub transform: Mat4,
    pub lods: u16,
    /// Before version 5 the LOD field was four bytes without a known meaning.
    pub old_lods: u32,
    pub bone_name: String,
    pub bone_id: i16,
    pub snap_to_parent: bool,
    pub draw_groups: i32,
    pub ao_path: String,
    pub material_overrides: Vec<(String, Vec<u8>)>,
    pub material_indexes: Vec<(String, u64)>,
    pub droppable: bool,
    pub drop_value: f32,
    pub drop_part_id: i32,
    pub break_amount: f32,
    pub ao_maps: Vec<AoMap>,
    pub interior_windshield: bool,
    pub impact: bool,
    pub splatter: bool,
    pub damage: u32,
    pub dirt: u32,
    pub oil: u32,
    pub rubber: u32,
    pub assembly_name: String,
    pub guid: Guid,
    pub drop_guid: Guid,
    pub ao_map_id: u32,
    /// Horizon from version 15: the value behind the rain effect
    pub horizon_rain: i32,
    pub damage_guids: Vec<Guid>,
    pub rain: u32,
    pub proxy_lod_id: u8,
    pub unknown_v18: String,
    pub unknown_v19: String,
    pub is_interior: bool,
    pub left_window: u32,
    pub right_window: u32,
    pub nascar_wiper: bool,
    pub license_plate: bool,
    pub horizon_id: u8,
    pub horizon_v18: u32,
    pub details_flag: u32,
    pub details_path: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AoMap {
    pub version: u16,
    pub path: String,
    pub part_type: u32,
    pub part_id: i32,
    pub dropped_guid: Guid,
    /// Version 1 has these instead of the identifier
    pub bone_index: i16,
    pub is_dropped: bool,
    pub is_default: bool,
    pub lod_test: i8,
    pub lod_value: i8,
}

/// Which weather and damage effects a model takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    pub snow: bool,
    pub dirt: bool,
    pub wet: bool,
    pub damage: bool,
    pub scratches: bool,
}

impl Effects {
    pub fn for_part(interior: bool) -> Self {
        Self { snow: true, dirt: !interior, wet: !interior, damage: !interior, scratches: true }
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

impl Model {
    pub fn new(path: &str) -> Self {
        let mut model = Self { path: path.into(), ..Self::default() };
        (model.transform, model.lods, model.draw_groups) = (Mat4::IDENTITY, 0x7E, 1);
        (model.bone_name, model.drop_part_id) = ("<root>".into(), -1);
        (model.guid, model.horizon_v18) = (Guid::random(), 1);
        model.set_effects(Effects::for_part(model.in_cabin()));
        model
    }
    pub fn file_name(&self) -> &str {
        file_name(&self.path)
    }
    pub fn in_cabin(&self) -> bool {
        let path = self.path.replace('/', "\\").to_lowercase();
        path.contains("\\interior\\") || path.contains("\\cockpit\\")
    }
    pub fn effects(&self, series: Series) -> Effects {
        let wet = if series == Series::Horizon { self.horizon_rain != 0 } else { self.rain != 0 };
        Effects { snow: self.splatter, dirt: self.dirt != 0, wet, damage: self.damage != 0, scratches: self.impact }
    }
    /// Oil and rubber follow dirt, as on every original FH6 model.
    pub fn set_effects(&mut self, e: Effects) {
        (self.splatter, self.impact) = (e.snow, e.scratches);
        self.damage = e.damage.into();
        (self.dirt, self.oil, self.rubber) = (e.dirt.into(), e.dirt.into(), e.dirt.into());
        (self.rain, self.horizon_rain) = (e.wet.into(), e.wet.into());
    }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            version: 6,
            build_guid: Guid::random(),
            media_name: "CUSTOM_CAR".into(),
            skeleton_path: "game:\\media\\cars\\CUSTOM_CAR\\scene\\_skeleton.modelbin".into(),
            lods: 0x3F,
            unknown_v6: true,
            unknown_v7: true,
            ..Self::default()
        }
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        let (scene, _) = codec::read(data, format).or_else(|e| err(format!("Carbin, {}", e.0)))?;
        Ok(scene)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        codec::write(&mut self.clone(), format)
    }

    pub fn models(&self) -> impl Iterator<Item = &Model> {
        let upgradable = self.upgradable.iter().flat_map(|p| {
            p.upgrades.iter().flat_map(|u| &u.models).chain(p.models.iter().map(|m| &m.model))
        });
        self.parts.iter().flat_map(|p| &p.models).chain(upgradable)
    }

    /// Calls `f` for every model of the car.
    pub fn for_each_model(&mut self, mut f: impl FnMut(&mut Model)) {
        self.parts.iter_mut().flat_map(|p| &mut p.models).for_each(&mut f);
        for part in &mut self.upgradable {
            part.upgrades.iter_mut().flat_map(|u| &mut u.models).for_each(&mut f);
            part.models.iter_mut().for_each(|m| f(&mut m.model));
        }
    }

    /// Version most models have, 0 without models.
    pub fn model_version(&self) -> u16 {
        let mut counts = std::collections::BTreeMap::new();
        self.models().for_each(|m| *counts.entry(m.version).or_insert(0) += 1);
        counts.into_iter().max_by_key(|(_, n)| *n).map_or(0, |(v, _)| v)
    }

    /// Position in `GAMES`.
    pub fn game(&self) -> usize {
        let model = self.model_version();
        match self.series {
            Series::Motorsport if self.version >= 10 => 2,
            Series::Motorsport => usize::from(model > 14),
            Series::Horizon if self.version >= 7 => 6,
            Series::Horizon if self.version == 6 => 5,
            Series::Horizon => 3 + usize::from(model > 15),
        }
    }

    /// Gives everything the versions of another game. Fields that game does not have are not written.
    pub fn convert(&mut self, game: usize) {
        let (_, scene, model, series) = GAMES[game];
        (self.version, self.series) = (scene, series);
        let current = series == Series::Motorsport && scene >= 10;
        self.parts.iter_mut().for_each(|p| p.version = if current { 3 } else { 2 });
        for part in &mut self.upgradable {
            part.version = if current { 4 } else { 3 };
            for upgrade in &mut part.upgrades {
                upgrade.version = 3;
                for model in upgrade.models.drain(..) {
                    part.models.push(SharedModel { upgrade_ids: vec![upgrade.id], model });
                }
            }
        }
        let mut next_id = 0u8;
        self.for_each_model(|m| {
            // From version 5 on this is a set of flags; the old number has no known meaning.
            if m.version < 5 {
                m.lods = 0x7E;
            }
            if m.version < 9 && !m.ao_path.is_empty() {
                m.ao_maps = vec![AoMap::for_path(&m.ao_path)];
            }
            if m.version < 13 && m.guid.is_empty() {
                m.guid = Guid::random();
            }
            let effects = m.effects(if m.horizon_rain != 0 { Series::Horizon } else { Series::Motorsport });
            m.rain = effects.wet.into();
            m.horizon_rain = effects.wet.into();
            if m.version < 17 || series == Series::Horizon && m.horizon_id == 0 {
                m.horizon_id = next_id;
            }
            m.horizon_v18 = m.horizon_v18.max(1);
            m.version = model;
            next_id = next_id.wrapping_add(1);
        });
    }
}

impl AoMap {
    pub fn for_path(path: &str) -> Self {
        Self { version: 3, path: path.into(), part_type: u32::MAX, part_id: -1, is_default: true, lod_value: 31, ..Self::default() }
    }
}

// ---------------------------------------------------------------- format

fn format(c: &mut Codec, s: &mut Scene) -> Result<()> {
    c.u16(&mut s.version)?;
    let v = s.version;
    // Files do not name their series: some scene versions belong to one, otherwise the first model decides.
    let mut series = if c.reading() {
        match v {
            7 => Some(Series::Horizon),
            10 | 11 => Some(Series::Motorsport),
            _ => None,
        }
    } else {
        Some(s.series)
    };
    let weak = c.reading() && v != 7;
    let mut cx = Context { scene: v, series: &mut series, weak };
    if v >= 3 {
        c.guid(&mut s.build_guid)?;
    }
    if v >= 5 {
        c.bool(&mut s.build_strict)?;
    }
    c.u32(&mut s.ordinal)?;
    c.string32(&mut s.media_name)?;
    c.string32(&mut s.skeleton_path)?;
    if v >= 2 {
        c.u16(&mut s.lods)?;
    }
    c.list(&mut s.parts, 10, |c, part| {
        if v >= 4 {
            // The type is stored here and again in the part.
            let mut byte = to_file(part.kind, cx.motorsport() && v >= 6) as u8;
            c.u8(&mut byte)?;
        }
        c.u16(&mut part.version)?;
        kind(c, &mut part.kind, cx.motorsport() && part.version >= 3)?;
        c.list(&mut part.models, 80, |c, m| model(c, m, &mut cx))?;
        if part.version >= 2 { bounds(c, &mut part.bounds) } else { Ok(()) }
    })?;
    c.list(&mut s.upgradable, 10, |c, part| {
        c.u16(&mut part.version)?;
        kind(c, &mut part.kind, cx.motorsport() && part.version >= 4)?;
        c.list(&mut part.upgrades, 13, |c, u| {
            c.u16(&mut u.version)?;
            c.u8(&mut u.level)?;
            c.bool(&mut u.is_stock)?;
            c.i32(&mut u.id)?;
            c.i32(&mut u.car_body_id)?;
            c.bool(&mut u.parent_is_stock)?;
            if u.version < 3 {
                c.list(&mut u.models, 80, |c, m| model(c, m, &mut cx))?;
            }
            if u.version >= 2 { bounds(c, &mut u.bounds) } else { Ok(()) }
        })?;
        if part.version >= 3 {
            c.list(&mut part.models, 80, |c, m| {
                c.list(&mut m.upgrade_ids, 4, |c, id| c.i32(id))?;
                model(c, &mut m.model, &mut cx)
            })?;
        }
        Ok(())
    })?;
    s.series = series.unwrap_or_default();
    if s.series == Series::Horizon && v >= 6 {
        c.bool(&mut s.unknown_v6)?;
    }
    if s.series == Series::Horizon && v >= 7 {
        c.bool(&mut s.unknown_v7)?;
    }
    c.rest(&mut s.trailing)
}

struct Context<'s> {
    scene: u16,
    series: &'s mut Option<Series>,
    weak: bool,
}
impl Context<'_> {
    fn motorsport(&self) -> bool {
        *self.series == Some(Series::Motorsport)
    }
}

/// Before FM2023 the list had no "Ballast", so everything after it is shifted by one.
fn to_file(kind: u32, current_numbering: bool) -> u32 {
    if current_numbering || kind <= BALLAST { kind } else { kind - 1 }
}
fn kind(c: &mut Codec, kind: &mut u32, current_numbering: bool) -> Result<()> {
    let mut raw = to_file(*kind, current_numbering);
    c.u32(&mut raw)?;
    *kind = if current_numbering || raw < BALLAST { raw } else { raw.saturating_add(1) };
    Ok(())
}

fn bounds(c: &mut Codec, b: &mut Bounds) -> Result<()> {
    c.vec4(&mut b.min)?;
    c.vec4(&mut b.max)
}

fn model(c: &mut Codec, m: &mut Model, cx: &mut Context) -> Result<()> {
    c.u16(&mut m.version)?;
    let v = m.version;
    if cx.weak || cx.series.is_none() {
        let horizon = matches!(v, 15 | 16 | 18) || (v == 21 && cx.scene == 7);
        *cx.series = Some(if horizon { Series::Horizon } else { Series::Motorsport });
        cx.weak = false;
    }
    let horizon = !cx.motorsport();

    c.string32(&mut m.path)?;
    c.matrix(&mut m.transform)?;
    if v >= 5 { c.u16(&mut m.lods)? } else { c.u32(&mut m.old_lods)? }
    c.string32(&mut m.bone_name)?;
    c.i16(&mut m.bone_id)?;
    c.bool(&mut m.snap_to_parent)?;
    c.i32(&mut m.draw_groups)?;
    if v < 9 {
        c.string32(&mut m.ao_path)?;
    }
    if v >= 2 {
        c.list(&mut m.material_overrides, 8, |c, (name, data)| {
            c.string32(name)?;
            let len = c.count(data.len(), 1)?;
            c.bytes(data, len)
        })?;
    }
    if v >= 3 {
        c.list(&mut m.material_indexes, 8, |c, (name, value)| {
            c.string32(name)?;
            if v >= 21 {
                return c.u64(value);
            }
            let mut short = *value as u32;
            c.u32(&mut short)?;
            *value = short.into();
            Ok(())
        })?;
    }
    if v >= 6 {
        c.bool(&mut m.droppable)?;
        if m.droppable {
            c.f32(&mut m.drop_value)?;
            c.i32(&mut m.drop_part_id)?;
        }
    }
    if v >= 8 {
        c.f32(&mut m.break_amount)?;
    }
    if v >= 9 {
        c.list(&mut m.ao_maps, 18, |c, ao| {
            c.u16(&mut ao.version)?;
            c.string32(&mut ao.path)?;
            c.u32(&mut ao.part_type)?;
            c.i32(&mut ao.part_id)?;
            if ao.version >= 2 {
                c.guid(&mut ao.dropped_guid)?;
            } else {
                c.i16(&mut ao.bone_index)?;
                c.bool(&mut ao.is_dropped)?;
            }
            c.bool(&mut ao.is_default)?;
            if ao.version >= 3 {
                c.i8(&mut ao.lod_test)?;
                c.i8(&mut ao.lod_value)?;
            }
            Ok(())
        })?;
    }
    if v >= 10 {
        c.bool(&mut m.interior_windshield)?;
    }
    if v >= 11 {
        c.bool(&mut m.impact)?;
        c.bool(&mut m.splatter)?;
        for value in [&mut m.damage, &mut m.dirt, &mut m.oil, &mut m.rubber] {
            c.u32(value)?;
        }
    }
    if v >= 12 {
        c.string32(&mut m.assembly_name)?;
    }
    if v >= 13 {
        c.guid(&mut m.guid)?;
    }
    if v >= 14 {
        c.guid(&mut m.drop_guid)?;
        c.u32(&mut m.ao_map_id)?;
    }
    if horizon && v >= 15 {
        c.i32(&mut m.horizon_rain)?;
    }
    if v >= if horizon { 16 } else { 15 } {
        c.list(&mut m.damage_guids, 16, |c, g| c.guid(g))?;
    }
    if horizon {
        if v >= 17 {
            c.u8(&mut m.horizon_id)?;
        }
        if v >= 18 {
            c.u32(&mut m.horizon_v18)?;
        }
        if v >= 21 {
            c.u32(&mut m.details_flag)?;
            c.string32(&mut m.details_path)?;
        }
        return Ok(());
    }
    if v >= 16 {
        c.u32(&mut m.rain)?;
    }
    if v >= 17 {
        c.u8(&mut m.proxy_lod_id)?;
    }
    if v >= 18 {
        c.string32(&mut m.unknown_v18)?;
    }
    if v >= 19 {
        c.string32(&mut m.unknown_v19)?;
    }
    if v >= 20 {
        c.bool(&mut m.is_interior)?;
        c.u32(&mut m.left_window)?;
        c.u32(&mut m.right_window)?;
        c.bool(&mut m.nascar_wiper)?;
        c.bool(&mut m.license_plate)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- view of the car

/// The scene as the viewer needs it: every model once, with its place.
#[derive(Debug, Clone)]
pub struct CarScene {
    pub version: u16,
    pub series: Series,
    pub ordinal: u32,
    pub media_name: String,
    pub skeleton_path: String,
    pub models: Vec<CarModel>,
    pub kits: Vec<Kit>,
}

/// A part of the car with the versions the player can buy
#[derive(Debug, Clone, PartialEq)]
pub struct Kit {
    pub part: &'static str,
    pub options: Vec<KitOption>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KitOption {
    pub id: i32,
    pub level: u8,
    pub stock: bool,
    /// Entries in [`CarScene::models`]
    pub models: Vec<usize>,
}

/// One placed model.
#[derive(Debug, Clone)]
pub struct CarModel {
    /// Part category, e.g. "Hood".
    pub part: &'static str,
    /// False for parts that only appear with an upgrade.
    pub stock: bool,
    pub path: String,
    pub transform: Mat4,
    pub bone_name: String,
    pub bone_id: i16,
    pub draw_groups: i32,
    /// Texture with the baked shadows, or empty
    pub shade: String,
}

impl CarModel {
    fn new(kind: u32, stock: bool, m: &Model) -> Self {
        Self {
            part: part_name(kind),
            stock,
            path: m.path.clone(),
            transform: m.transform,
            bone_name: m.bone_name.clone(),
            bone_id: m.bone_id,
            draw_groups: m.draw_groups,
            shade: m.ao_maps.first().map_or(&m.ao_path, |a| &a.path).clone(),
        }
    }
    /// Shadow-only and distance models are not part of the normal view.
    pub fn is_helper(&self) -> bool {
        const VISIBLE: i32 = 1 | 2 | 8 | 32;
        self.draw_groups != 0 && self.draw_groups & VISIBLE == 0
    }
    pub fn on_root_bone(&self) -> bool {
        let name = self.bone_name.trim();
        name.eq_ignore_ascii_case("root") || name.eq_ignore_ascii_case("<root>")
    }
}

impl Scene {
    /// Entry `index` in the order of [`CarScene::models`].
    pub fn placed_mut(&mut self, index: usize) -> Option<&mut Model> {
        let standard = self.parts.iter_mut().flat_map(|p| &mut p.models);
        let upgrades = self.upgradable.iter_mut().flat_map(|p| {
            let own = p.upgrades.iter_mut().flat_map(|u| &mut u.models);
            own.chain(p.models.iter_mut().map(|m| &mut m.model))
        });
        standard.chain(upgrades).nth(index)
    }
}

pub fn parse(data: &[u8]) -> Result<CarScene> {
    let scene = Scene::parse(data)?;
    let (mut models, mut kits) = (Vec::new(), Vec::new());
    for part in &scene.parts {
        models.extend(part.models.iter().map(|m| CarModel::new(part.kind, true, m)));
    }
    for part in &scene.upgradable {
        let mut options = Vec::new();
        for upgrade in &part.upgrades {
            let own = models.len()..models.len() + upgrade.models.len();
            options.push(KitOption { id: upgrade.id, level: upgrade.level, stock: upgrade.is_stock, models: own.collect() });
            models.extend(upgrade.models.iter().map(|m| CarModel::new(part.kind, upgrade.is_stock, m)));
        }
        for (i, model) in part.models.iter().enumerate() {
            options.iter_mut().filter(|o| model.upgrade_ids.contains(&o.id)).for_each(|o| o.models.push(models.len() + i));
        }
        kits.push(Kit { part: part_name(part.kind), options });
        let stock = |id: &i32| part.upgrades.iter().any(|u| u.is_stock && u.id == *id);
        models.extend(part.models.iter().map(|m| CarModel::new(part.kind, m.upgrade_ids.iter().any(stock), &m.model)));
    }
    Ok(CarScene {
        version: scene.version,
        series: scene.series,
        ordinal: scene.ordinal,
        media_name: scene.media_name,
        skeleton_path: scene.skeleton_path,
        models,
        kits,
    })
}
