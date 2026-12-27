//! Puts another car into a car file of GTA V or GTA IV. The file of the user stays the base: skeleton, physics, lamps
//! and script names are its own, only the visible triangles and the textures are new.

use crate::{
    Result,
    car::{Atlas, Car, Kind, WHEELS, bounds, join, split},
    err,
    geometry::Geometry,
    gtaiv,
    gtasa::to_game,
    gtav::{self, joaat, model::{Bone, Shader}},
    rage::{Fill, Memory, Places, ROOT, Refit},
    texture::Image,
};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;

/// What differs between the two games
pub trait Donor: Memory + Sized {
    const PLACES: &'static Places;
    fn main(&self) -> Result<u64>;
    fn bones(&self, drawable: u64) -> Result<Vec<Bone>>;
    fn shaders(&self, drawable: u64) -> Result<Vec<Shader>>;
    /// Wheels that are models of their own, with the bone they hang on
    fn wheels(&self, bones: &[Bone]) -> Result<Vec<(String, u64)>>;
    /// Gives a shader other textures: diffuse, bump, specular. False when it has none of them.
    fn set_textures(&mut self, drawable: u64, shader: usize, names: [&str; 3]) -> Result<bool>;
    /// Takes a fixed color or the color of the car away
    fn set_white(&mut self, drawable: u64, shader: usize) -> Result<()>;
}

impl Donor for gtav::rsc::Resource {
    const PLACES: &'static Places = &gtav::model::PLACES;
    fn main(&self) -> Result<u64> {
        match gtav::model::drawables(self)?.first() {
            Some(d) if self.version == 162 => Ok(*d),
            _ => err("This is not a vehicle of GTA V. Choose the .yft of a car"),
        }
    }
    fn bones(&self, d: u64) -> Result<Vec<Bone>> {
        Memory::pointer(self, d + 0x18)?.map_or(Ok(Vec::new()), |s| gtav::model::skeleton(self, s))
    }
    fn shaders(&self, d: u64) -> Result<Vec<Shader>> {
        gtav::model::shaders(self, Memory::need(self, d + 0x10)?)
    }
    fn wheels(&self, bones: &[Bone]) -> Result<Vec<(String, u64)>> {
        let mut out = Vec::new();
        let Some(p) = Memory::pointer(self, ROOT + 0xF0)? else { return Ok(out) };
        let Some(level) = Memory::pointer(self, p + 0x10)? else { return Ok(out) };
        let Some(children) = Memory::pointer(self, level + 0xD0)? else { return Ok(out) };
        for i in 0..u64::from(Memory::u8(self, level + 0x11E)?) {
            let child = Memory::need(self, children + 8 * i)?;
            let tag = Memory::u16(self, child + 0x12)?;
            if let Some(bone) = bones.iter().find(|b| b.tag == tag && b.name.to_lowercase().starts_with("wheel_"))
                && let Some(d) = Memory::pointer(self, child + 0xA0)?
                && (0..4).any(|k| Memory::pointer(self, d + 0x50 + 8 * k).is_ok_and(|m| m.is_some_and(|m| Memory::list(self, m).is_ok_and(|l| !l.is_empty()))))
            {
                out.push((bone.name.to_lowercase(), d));
            }
        }
        Ok(out)
    }
    fn set_textures(&mut self, d: u64, shader: usize, names: [&str; 3]) -> Result<bool> {
        let group = Memory::need(self, d + 0x10)?;
        let own = match Memory::pointer(self, group + 8)? {
            Some(p) => Memory::list(self, p + 0x30).unwrap_or_default(),
            None => Vec::new(),
        };
        let all = Memory::list(self, group + 0x10)?;
        let Some(s) = all.get(shader).copied() else { return Ok(false) };
        let mut done = false;
        for (i, (kind, at)) in v_values(self, s)?.into_iter().enumerate() {
            let Some(k) = ["DiffuseSampler", "BumpSampler", "SpecSampler"].iter().position(|n| joaat(n) == at.1) else { continue };
            if kind != 0 {
                continue;
            }
            // A reference by name is needed; one to a texture inside the model cannot be renamed alone.
            let mut head = match at.0 {
                Some(p) if !own.contains(&p) => Memory::at(self, p, 0x50)?.to_vec(),
                Some(p) => {
                    let mut h = Memory::at(self, p, 0x50)?.to_vec();
                    h[0x32..0x34].copy_from_slice(&1u16.to_le_bytes());
                    h
                }
                None => continue,
            };
            let text = Memory::add(self, format!("{}\0", names[k]).as_bytes(), false);
            head[0x28..0x30].copy_from_slice(&text.to_le_bytes());
            let new = Memory::add(self, &head, false);
            let values = Memory::need(self, s)?;
            Memory::set_pointer(self, values + 16 * i as u64 + 8, new)?;
            done |= k == 0;
        }
        Ok(done)
    }
    fn set_white(&mut self, d: u64, shader: usize) -> Result<()> {
        let group = Memory::need(self, d + 0x10)?;
        let Some(s) = Memory::list(self, group + 0x10)?.get(shader).copied() else { return Ok(()) };
        for (kind, at) in v_values(self, s)? {
            if kind != 0 && at.1 == joaat("matDiffuseColor") && let Some(p) = at.0 {
                Memory::set(self, p, &[1f32; 3].map(f32::to_le_bytes).concat())?;
            }
        }
        Ok(())
    }
}

/// Kind, place and hash of the name of each value of a shader
fn v_values(r: &gtav::rsc::Resource, s: u64) -> Result<Vec<(u8, (Option<u64>, u32))>> {
    let (values, count) = (Memory::need(r, s)?, u64::from(Memory::u8(r, s + 0x10)?));
    let list = (0..count).map(|i| Ok((Memory::u8(r, values + 16 * i)?, Memory::pointer(r, values + 16 * i + 8)?))).collect::<Result<Vec<_>>>()?;
    let names = values + 16 * count + 16 * list.iter().map(|v| u64::from(v.0)).sum::<u64>();
    list.into_iter().enumerate().map(|(i, (kind, at))| Ok((kind, (at, Memory::u32(r, names + 4 * i as u64)?)))).collect()
}

impl Donor for gtaiv::rsc::Resource {
    const PLACES: &'static Places = &gtaiv::model::PLACES;
    fn main(&self) -> Result<u64> {
        match gtaiv::model::drawables(self)?.first() {
            Some(d) if self.kind == gtaiv::rsc::VEHICLE => Ok(*d),
            _ => err("This is not a vehicle of GTA IV. Choose the .wft of a car"),
        }
    }
    fn bones(&self, d: u64) -> Result<Vec<Bone>> {
        self.pointer(d + 0x0C)?.map_or(Ok(Vec::new()), |s| gtaiv::model::skeleton(self, s))
    }
    fn shaders(&self, d: u64) -> Result<Vec<Shader>> {
        gtaiv::model::shaders(self, self.need(d + 8)?)
    }
    fn wheels(&self, _: &[Bone]) -> Result<Vec<(String, u64)>> {
        let shaders = self.shaders(Donor::main(self)?)?;
        let is_wheel = |d: u64| -> Result<bool> {
            let Some(models) = (0..4).find_map(|i| self.pointer(d + 0x40 + 4 * i).ok().flatten()) else { return Ok(false) };
            for model in self.list(models)? {
                if let Some(numbers) = self.pointer(model + 0x10)? {
                    for i in 0..self.list(model + 4)?.len() as u64 {
                        let shader = usize::from(self.u16(numbers + 2 * i)?);
                        if shaders.get(shader).is_some_and(|s| ["tire", "tyre", "rims"].iter().any(|w| s.name.contains(w))) {
                            return Ok(true);
                        }
                    }
                }
            }
            Ok(false)
        };
        // The game puts the one wheel on every bone; it is stored for the left side.
        Ok(gtaiv::model::children(self)?.into_iter().find(|d| is_wheel(*d).unwrap_or(false)).map(|d| ("wheel_lf".into(), d)).into_iter().collect())
    }
    fn set_textures(&mut self, d: u64, shader: usize, names: [&str; 3]) -> Result<bool> {
        let group = self.need(d + 8)?;
        let Some(s) = self.list(group + 8)?.get(shader).copied() else { return Ok(false) };
        let mut done = false;
        for (hash, at, texture) in gtaiv::model::values(self, s)? {
            let k = match hash {
                gtaiv::model::DIFFUSE => 0,
                gtaiv::model::BUMP => 1,
                gtaiv::model::SPECULAR => 2,
                _ => continue,
            };
            let Some(old) = self.pointer(at)?.filter(|_| texture) else { continue };
            let mut head = self.at(old, 0x1C)?.to_vec();
            let text = self.add(format!("{}\0", names[k]).as_bytes(), false);
            head[0x14..0x18].copy_from_slice(&(text as u32).to_le_bytes());
            let new = self.add(&head, false);
            self.set_pointer(at, new)?;
            done |= k == 0;
        }
        Ok(done)
    }
    fn set_white(&mut self, _: u64, _: usize) -> Result<()> {
        Ok(())
    }
}

/// What came out: textures the model now asks for, and what the user should know
#[derive(Default)]
pub struct Fitted {
    pub pictures: Vec<(String, Image)>,
    pub notes: Vec<String>,
    /// Size of the new car against the one that was opened
    pub scale: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Class {
    Paint,
    Glass,
    Detail,
}

/// Bones for a part, the best first
fn bones_for(part: &str) -> &'static [&'static str] {
    match part {
        "door_lf" => &["door_dside_f", "door_lf"],
        "door_rf" => &["door_pside_f", "door_rf"],
        "door_lr" => &["door_dside_r", "door_lr"],
        "door_rr" => &["door_pside_r", "door_rr"],
        "bonnet" => &["bonnet"],
        "boot" => &["boot"],
        "bump_front" => &["bumper_f", "bumper_front"],
        "bump_rear" => &["bumper_r", "bumper_rear"],
        "windscreen" => &["windscreen", "windscreen_f"],
        "wing_lf" => &["wing_lf"],
        "wing_rf" => &["wing_rf"],
        _ => &[],
    }
}

const PAINTS: [&str; 3] = ["paint1", "paint3", "paint"];
const DETAILS: [&str; 8] = ["vehicle_mesh", "vehicle_basic", "vehicle_generic", "vehicle_interior", "vehicle_badges", "vehicle_shuts", "vehicle_decal", "mesh"];

fn pick(shaders: &[Shader], names: &[&str], usable: &dyn Fn(usize) -> bool, also: &dyn Fn(&Shader) -> bool) -> Option<usize> {
    names.iter().find_map(|n| (0..shaders.len()).find(|i| usable(*i) && also(&shaders[*i]) && shaders[*i].name.contains(n)))
}

/// Puts `car` into the file. `name` is the name of the model in the game, for the new textures.
pub fn fit<D: Donor>(file: &mut D, car: &Car, name: &str, atlas_size: u32) -> Result<Fitted> {
    let main = file.main()?;
    let (bones, shaders) = (file.bones(main)?, file.shaders(main)?);
    let find = |n: &str| bones.iter().position(|b| b.name.eq_ignore_ascii_case(n));
    let place = |n: &str| find(n).map(|i| bones[i].world.w_axis.truncate());
    let mut out = Fitted::default();

    // The wheels of both cars meet; nothing is stretched.
    let old: Vec<Option<Vec3>> = WHEELS.iter().map(|w| place(w).or_else(|| place(&w.replace("_rr", "_rb").replace("_lr", "_lb")))).collect();
    let [Some(rf), Some(lf), Some(rr), Some(lr)] = old[..] else { return err("The car of the game has no four wheels. Choose another one as the base") };
    let new = car.places.map(to_game);
    let base = |f: Vec3, r: Vec3| (f.y - r.y).abs();
    let (old_base, new_base) = (base((rf + lf) / 2.0, (rr + lr) / 2.0), base((new[0] + new[1]) / 2.0, (new[2] + new[3]) / 2.0));
    if new_base < 0.1 || old_base < 0.1 {
        return err("The wheels of the car are not in their places");
    }
    let scale = old_base / new_base;
    let shift = (rf + lf + rr + lr) / 4.0 - new.iter().sum::<Vec3>() / 4.0 * scale;
    out.scale = scale;
    let moved = |g: &Geometry, by: f32, to: Vec3| Geometry {
        positions: g.positions.iter().map(|p| to_game(*p) * by + to).collect(),
        normals: g.normals.iter().map(|n| to_game(*n)).collect(),
        // The game counts places on a picture from the top.
        uvs: g.uvs.iter().map(|u| u.iter().map(|p| glam::Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
        // The other axes turn no triangle around: one axis is swapped and one is mirrored.
        indices: g.indices.clone(),
        ..Geometry::default()
    };

    let details: Vec<usize> = (0..car.paints.len()).filter(|i| !matches!(car.paints[*i].kind, Kind::Paint | Kind::Glass)).collect();
    let atlas = Atlas::new(car, &details, atlas_size);
    if atlas.flattened > 0 {
        out.notes.push(format!("{} textures that repeat became plain colors, because all details share one texture", atlas.flattened));
    }
    let names = [format!("{name}_detail"), format!("{name}_flat"), format!("{name}_spec"), format!("{name}_white")];

    let wheels = file.wheels(&bones)?;
    let mut refit = Refit::new(file, D::PLACES, main)?;
    let usable = |i: usize| refit.has_shader(i);
    let paint = pick(&shaders, &PAINTS, &usable, &|s| s.slot == Some(1)).or_else(|| pick(&shaders, &PAINTS, &usable, &|_| true));
    let glass = pick(&shaders, &["vehglass", "glass"], &usable, &|_| true);
    let detail = pick(&shaders, &DETAILS, &usable, &|s| !s.blended && s.slot.is_none()).or_else(|| pick(&shaders, &DETAILS, &usable, &|s| !s.blended));
    let Some(detail) = detail.or(paint) else { return err("This car has no material that can carry the details. Choose another car as the base") };
    let paint = paint.unwrap_or(detail);

    // One mesh for each part and kind of material
    let mut groups: BTreeMap<(Class, &'static str), Vec<Geometry>> = BTreeMap::new();
    let has_wheels = !wheels.is_empty();
    for ((part, number), g) in car.meshes() {
        if part.starts_with("wheel_") && has_wheels {
            continue;
        }
        let (class, g) = match car.paints[number].kind {
            Kind::Paint => (Class::Paint, g),
            Kind::Glass if glass.is_some() => (Class::Glass, g),
            _ => (Class::Detail, atlas.place(number, &g)),
        };
        // Parts of the car the base cannot move hang on the body.
        let known = bones_for(part).iter().any(|b| find(b).is_some());
        groups.entry((class, if known { part } else { "chassis" })).or_default().push(g);
    }
    let body = ["chassis", "bodyshell", "body"].iter().find_map(|b| find(b)).unwrap_or(0);
    let worlds: Vec<Mat4> = bones.iter().map(|b| b.world).collect();
    let mut fills: Vec<(Class, &'static str, Fill)> = Vec::new();
    for ((class, part), list) in &groups {
        let bone = bones_for(part).iter().find_map(|b| find(b)).unwrap_or(body);
        let shader = match class { Class::Paint => paint, Class::Glass => glass.unwrap_or(detail), Class::Detail => detail };
        for g in split(&join(list), 65_535) {
            fills.push((*class, part, Fill { geometry: moved(&g, scale, shift), shader, bone }));
        }
    }
    let (low, high) = bounds(fills.iter().flat_map(|f| &f.2.geometry.positions));
    // The body first: when places run out, small parts are the ones that hang on it.
    fills.sort_by_key(|f| (f.1 != "chassis", f.0));
    let mut lost = Vec::new();
    for (_, part, mut fill) in fills {
        if refit.fill(&fill, &worlds)? {
            continue;
        }
        fill.bone = body;
        if !refit.fill(&fill, &worlds)? {
            lost.push(part);
        }
    }
    if lost.contains(&"chassis") {
        return err("This car has too few meshes for the body. Choose another car as the base, best one with many parts, or fewer triangles");
    }
    if !lost.is_empty() {
        lost.sort_unstable();
        lost.dedup();
        out.notes.push(format!("No place was left for: {}. Choose a base car with more parts", lost.join(", ")));
    }
    let layouts = refit.layouts.clone();
    refit.finish(main, low, high)?;

    // The wheel of the new car, in the size of the old one
    let mut wheel_shaders = Vec::new();
    for (bone, drawable) in &wheels {
        let at = WHEELS.iter().position(|w| w == bone).unwrap_or(1);
        let g = join(&car.pieces.iter().filter(|p| p.part == "wheel" && p.wheel == at).map(|p| atlas.place(p.paint, &p.geometry)).collect::<Vec<_>>());
        if g.indices.is_empty() {
            out.notes.push("The car has no wheels of its own, so those of the base stay".into());
            break;
        }
        let mut refit = Refit::new(file, D::PLACES, *drawable)?;
        let radius = refit.radius()?;
        let by = if radius > 0.05 && car.radius > 0.05 { radius / car.radius } else { scale };
        layouts.iter().for_each(|l| { refit.layouts.entry(*l.0).or_insert(*l.1); });
        let own: Vec<usize> = refit.slots.iter().map(|s| s.shader).collect();
        let shader = own.iter().copied().find(|s| shaders.get(*s).is_some_and(|s| !s.name.contains("tire") && !s.name.contains("tyre") && !s.blended) && *s != paint);
        // A rim that shares the paint of the body gets the material of the details, or the body would lose its color.
        let shader = shader.unwrap_or(if refit.has_shader(detail) { detail } else { own[0] });
        let g = moved(&g, by, -to_game(car.places[at]) * by);
        let (low, high) = bounds(g.positions.iter());
        let bone = refit.slots[0].bone;
        for part in split(&g, 65_535) {
            if !refit.fill(&Fill { geometry: part, shader, bone }, &[])? {
                out.notes.push("The wheel has too many triangles for the base car, so a part of it is missing".into());
            }
        }
        refit.finish(*drawable, low, high)?;
        wheel_shaders.push(shader);
    }
    wheel_shaders.sort_unstable();
    wheel_shaders.dedup();

    let [d, f, s, w] = [0, 1, 2, 3].map(|i| names[i].as_str());
    if !file.set_textures(main, detail, [d, f, s])? {
        out.notes.push("The material for the details has no texture of its own, so colors inside may be wrong".into());
    }
    file.set_white(main, detail)?;
    for shader in wheel_shaders.into_iter().filter(|s| *s != detail) {
        file.set_textures(main, shader, [d, f, s])?;
        file.set_white(main, shader)?;
    }
    if paint != detail {
        file.set_textures(main, paint, [w, f, s])?;
    }
    let plain = |c: [u8; 4]| Image { width: 16, height: 16, rgba: c.repeat(256) };
    out.pictures = vec![(names[0].clone(), atlas.image), (names[1].clone(), plain([128, 128, 255, 255])), (names[2].clone(), plain([90, 90, 90, 255])), (names[3].clone(), plain([255; 4]))];
    out.notes.push("Collision, lamps that glow, seats and handling are those of the base car".into());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car;

    fn check(parts: &[gtav::model::Part], shaders: &[Shader], painted: &str) {
        let find = |name: &str, texture: Option<&str>| parts.iter().filter(|p| p.name == name && shaders[p.shader].diffuse.as_deref() == texture).map(|p| p.geometry.indices.len()).max().unwrap_or(0);
        // Body and the door the base cannot move; the seat is a detail.
        assert_eq!((find("chassis", Some(painted)), find("chassis", Some("glass")), find("chassis", Some("new_detail"))), (72, 36, 36));
        for name in WHEELS {
            assert!(parts.iter().any(|p| p.wheel && p.name == name && p.geometry.indices.len() == 36), "{name}");
        }
        let (low, high) = bounds(parts.iter().filter(|p| !p.wheel).flat_map(|p| &p.geometry.positions));
        // 2.8 m between the axles in the base, 2.6 in the car
        assert!(((high.z - low.z) - 4.4 * 2.8 / 2.6).abs() < 0.01, "{low} {high}");
        assert!(parts.iter().any(|p| !p.wheel && p.geometry.positions.iter().any(|v| v.x > 0.95)), "the door is on the left");
    }

    #[test]
    fn a_car_goes_into_one_of_gta_v() {
        let mut r = gtav::rsc::Resource::read(&gtav::model::tests::yft()).unwrap();
        let made = fit(&mut r, &car::tests::sample(), "new", 256).unwrap();
        assert!((made.scale - 2.8 / 2.6).abs() < 1e-3 && made.pictures.len() == 4);
        let again = gtav::rsc::Resource::read(&r.write().unwrap()).unwrap();
        let model = gtav::model::Model::read(&again).unwrap();
        check(&model.parts, &model.shaders, "new_white");
        assert_eq!(model.shaders[0].slot, Some(1));
    }

    #[test]
    fn a_car_goes_into_one_of_gta_iv() {
        let mut r = gtaiv::rsc::Resource::read(&gtaiv::model::tests::wft()).unwrap();
        fit(&mut r, &car::tests::sample(), "new", 256).unwrap();
        let again = gtaiv::rsc::Resource::read(&r.write().unwrap()).unwrap();
        let model = gtaiv::model::read(&again).unwrap();
        check(&model.parts, &model.shaders, "new_white");
    }

    /// The base cars for the tests of the app: cargo test write_the_base_cars -- --ignored
    #[test]
    #[ignore = "writes files"]
    fn write_the_base_cars() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
        std::fs::write(format!("{folder}/base.yft"), gtav::model::tests::yft()).unwrap();
        std::fs::write(format!("{folder}/base.wft"), gtaiv::model::tests::wft()).unwrap();
    }
}
