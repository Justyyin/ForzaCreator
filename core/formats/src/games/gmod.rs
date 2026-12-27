//! Addons for Garry's Mod: GMA archives, textures of the Source engine, and a car that needs no compiler.

use super::{Files, Info, Made, Read, has_alpha, levels};
use crate::{Result, car::{Atlas, Car, Kind, WHEELS}, err, gtasa::to_game, texture::Image};
use glam::Vec3;
use std::fmt::Write;

/// A texture (VTF 7.2)
pub fn vtf(image: &Image) -> Result<Vec<u8>> {
    if !image.width.is_power_of_two() || !image.height.is_power_of_two() || image.width.max(image.height) > 4096 {
        return err("The sides of a texture have to be 4, 8, 16 and so on, up to 4096");
    }
    let clear = has_alpha(image);
    let (mips, data) = levels(image, if clear { 77 } else { 71 })?;
    let small = crate::gtav::textures::scaled(image, 16, 16);
    let low = levels(&small, 71)?.1.remove(0);
    let mean = |i: usize| image.rgba.iter().skip(i).step_by(4).map(|v| f64::from(*v)).sum::<f64>() / f64::from(image.width * image.height) / 255.0;
    let mut out = b"VTF\0".to_vec();
    for v in [7u32, 2, 80] {
        out.extend(v.to_le_bytes());
    }
    out.extend((image.width as u16).to_le_bytes());
    out.extend((image.height as u16).to_le_bytes());
    out.extend(if clear { 0x2000u32 } else { 0 }.to_le_bytes());
    out.extend([1, 0, 0, 0, 0, 0, 0, 0]);
    (0..3).for_each(|i| out.extend((mean(i) as f32).to_le_bytes()));
    out.extend([0; 4]);
    out.extend(1f32.to_le_bytes());
    out.extend(if clear { 15u32 } else { 13 }.to_le_bytes());
    out.push(mips as u8);
    out.extend(13u32.to_le_bytes());
    out.extend([16, 16, 1, 0]);
    out.resize(80, 0);
    out.extend(low);
    data.iter().rev().for_each(|d| out.extend(d));
    Ok(out)
}

/// Endings the game takes in an addon
const TAKEN: &[&str] = &["lua", "vmt", "vtf", "png", "jpg", "jpeg", "mdl", "vtx", "phy", "ani", "vvd", "wav", "mp3", "ogg", "txt", "dat", "json", "xml", "csv", "pcf", "ttf", "otf", "properties", "bsp", "nav", "ain", "fgd", "vcd", "raw", "rp"];

pub fn taken(path: &str) -> bool {
    let path = path.to_lowercase();
    let folder = ["lua/", "materials/", "models/", "sound/", "data_static/", "particles/", "resource/", "scripts/", "maps/", "gamemodes/", "scenes/", "shaders/"].iter().any(|f| path.starts_with(f));
    folder && path.rsplit_once('.').is_some_and(|p| TAKEN.contains(&p.1)) && !path.contains("..")
}

/// An addon as one file. Sources and notes stay out of it.
pub fn gma(files: &Files, info: &Info) -> Result<Vec<u8>> {
    let files: Vec<(String, &Vec<u8>)> = files.iter().map(|f| (f.0.to_lowercase(), &f.1)).filter(|f| taken(&f.0)).collect();
    if files.is_empty() {
        return err("The addon has no files the game reads. They belong into folders such as lua, materials and models");
    }
    let mut out = b"GMAD\x03".to_vec();
    out.extend([0; 16]);
    out.push(0);
    let about = serde_json::json!({"description": info.about, "type": "vehicle", "tags": ["fun", "realism"]}).to_string();
    for text in [info.title.as_str(), &about, info.author()] {
        out.extend(text.as_bytes());
        out.push(0);
    }
    out.extend(1i32.to_le_bytes());
    let crc = |d: &[u8]| { let mut c = flate2::Crc::new(); c.update(d); c.sum() };
    for (i, (name, data)) in files.iter().enumerate() {
        out.extend((i as u32 + 1).to_le_bytes());
        out.extend(name.as_bytes());
        out.push(0);
        out.extend((data.len() as i64).to_le_bytes());
        out.extend(crc(data).to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    files.iter().for_each(|f| out.extend(f.1));
    out.extend(crc(&out).to_le_bytes());
    Ok(out)
}

/// Name, text about it, and the files of an addon
pub fn read_gma(data: &[u8]) -> Result<(String, String, Files)> {
    let mut r = Read::new(data);
    if r.take(4)? != b"GMAD" {
        return err("This is not an addon of Garry's Mod");
    }
    let version = r.u8()?;
    r.take(16)?;
    if version > 1 {
        while !r.line()?.is_empty() {}
    }
    let (title, about, _) = (r.line()?, r.line()?, r.line()?);
    r.u32()?;
    let mut list = Vec::new();
    while r.u32()? != 0 {
        let name = r.line()?;
        let size = usize::try_from(r.u64()?).map_err(|_| crate::Error("The addon is damaged".into()))?;
        r.u32()?;
        list.push((name, size));
    }
    let mut files = Vec::new();
    for (name, size) in list {
        files.push((name, r.take(size)?.to_vec()));
    }
    Ok((title, about, files))
}

const SCALE: f32 = 39.37;

/// Materials, triangles for the scripts and sources for studiomdl
pub(super) fn shape(car: &Car, info: &Info, made: &mut Made) -> Result<()> {
    let id = &info.id;
    let all: Vec<usize> = (0..car.paints.len()).collect();
    let atlas = Atlas::new(car, &all, 2048);
    if atlas.flattened > 0 {
        made.note(format!("{} textures that repeat became plain colors, because the car has one texture", atlas.flattened));
    }
    made.add(format!("materials/{id}/car.vtf"), vtf(&atlas.image)?);
    for (name, rest) in [("car", ""), ("glass", "\t\"$translucent\" \"1\"\n\t\"$alpha\" \"0.55\"\n")] {
        made.text(format!("materials/{id}/{name}.vmt"), format!("\"UnlitGeneric\"\n{{\n\t\"$basetexture\" \"{id}/car\"\n\t\"$vertexcolor\" \"1\"\n{rest}}}\n"));
        made.text(format!("materials/models/{id}/{name}.vmt"), format!("\"VertexLitGeneric\"\n{{\n\t\"$basetexture\" \"{id}/car\"\n\t\"$phong\" \"1\"\n\t\"$phongexponent\" \"40\"\n\t\"$phongboost\" \"1\"\n\t\"$phongfresnelranges\" \"[0.1 0.5 1]\"\n{rest}}}\n"));
    }
    // Triangles for the script: kind of part, its middle, then corners with place, texture and shade
    let mut data = Vec::new();
    let (mut parts, mut smd) = (0u32, String::from("version 1\nnodes\n0 \"root\" -1\nend\nskeleton\ntime 0\n0 0 0 0 0 0 0\nend\ntriangles\n"));
    let mut groups: std::collections::BTreeMap<(u32, bool), Vec<crate::geometry::Geometry>> = std::collections::BTreeMap::new();
    for ((part, number), g) in car.meshes() {
        let wheel = WHEELS.iter().position(|w| *w == part).map_or(0, |w| w as u32 + 1);
        groups.entry((wheel, car.paints[number].kind == Kind::Glass)).or_default().push(atlas.place(number, &g));
    }
    let light = Vec3::new(0.3, 0.4, 0.86).normalize();
    for ((wheel, glass), list) in &groups {
        let g = crate::car::join(list);
        let middle = if *wheel > 0 { to_game(car.places[*wheel as usize - 1]) * SCALE } else { Vec3::ZERO };
        for some in g.indices.chunks(60_000) {
            parts += 1;
            data.extend(wheel.to_le_bytes());
            data.extend(u32::from(*glass).to_le_bytes());
            middle.to_array().iter().for_each(|v| data.extend(v.to_le_bytes()));
            data.extend((some.len() as u32).to_le_bytes());
            for t in some.as_chunks::<3>().0 {
                let _ = writeln!(smd, "{}", if *glass { "glass" } else { "car" });
                for i in t {
                    let i = *i as usize;
                    let (p, n, uv) = (to_game(g.positions[i]) * SCALE, to_game(g.normals[i]), g.uvs[0][i]);
                    let _ = writeln!(smd, "0 {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} {:.5} {:.5}", p.x, p.y, p.z, n.x, n.y, n.z, uv.x, uv.y);
                }
                // The engine draws triangles the other way around.
                for i in [t[2], t[1], t[0]] {
                    let i = i as usize;
                    let (p, n, uv) = (to_game(g.positions[i]) * SCALE - middle, to_game(g.normals[i]), g.uvs[0][i]);
                    let shade = 0.45 + 0.35 * n.dot(light).max(0.0) + 0.2 * (n.z * 0.5 + 0.5);
                    for v in [p.x, p.y, p.z, uv.x, 1.0 - uv.y, shade.min(1.0)] {
                        data.extend(v.to_le_bytes());
                    }
                }
            }
        }
    }
    smd += "end\n";
    let mut file = parts.to_le_bytes().to_vec();
    file.extend(data);
    made.add(format!("data_static/{id}.dat"), file);
    made.text(format!("source/{id}.smd"), smd);
    made.text(format!("source/{id}.qc"), format!("// For studiomdl, which comes with Garry's Mod on Windows (bin/studiomdl.exe)\n$modelname \"{id}/{id}.mdl\"\n$cdmaterials \"models/{id}\"\n$body body \"{id}.smd\"\n$surfaceprop \"metal\"\n$sequence idle \"{id}.smd\"\n$collisionmodel \"{id}.smd\" {{ $mass {:.0} $concave $maxconvexpieces 32 }}\n", super::guess(car).mass));
    Ok(())
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    let id = &info.id;
    shape(car, info, &mut made)?;
    let (radius, title, author) = (car.radius * SCALE, &info.title, info.author());
    made.text(format!("lua/autorun/{id}.lua"), format!(r#"-- {title} by {author}
-- Drives with the physics of the jeep and shows its own model.
local ID = "{id}"

list.Set("Vehicles", ID, {{
    Name = "{title}",
    Class = "prop_vehicle_jeep",
    Category = "Torqsmith",
    Author = "{author}",
    Information = "",
    Model = "models/buggy.mdl",
    KeyValues = {{ vehiclescript = "scripts/vehicles/jeep_test.txt" }}
}})

if SERVER then
    AddCSLuaFile()
    resource.AddFile("materials/" .. ID .. "/car.vmt")
    resource.AddFile("materials/" .. ID .. "/glass.vmt")
    resource.AddFile("data_static/" .. ID .. ".dat")
    return
end

local RADIUS = {radius:.3}
local materials = {{ [0] = Material(ID .. "/car"), [1] = Material(ID .. "/glass") }}
local parts

local function Load()
    parts = {{}}
    local f = file.Open("data_static/" .. ID .. ".dat", "rb", "GAME")
    if not f then
        ErrorNoHalt("[" .. ID .. "] data_static/" .. ID .. ".dat is missing\n")
        return
    end
    for _ = 1, f:ReadULong() do
        local part = {{ wheel = f:ReadULong(), glass = f:ReadULong(), middle = Vector(f:ReadFloat(), f:ReadFloat(), f:ReadFloat()) }}
        local count = f:ReadULong()
        part.mesh = Mesh()
        mesh.Begin(part.mesh, MATERIAL_TRIANGLES, count / 3)
        for _ = 1, count do
            mesh.Position(Vector(f:ReadFloat(), f:ReadFloat(), f:ReadFloat()))
            mesh.TexCoord(0, f:ReadFloat(), f:ReadFloat())
            local shade = math.floor(f:ReadFloat() * 255)
            mesh.Color(shade, shade, shade, 255)
            mesh.AdvanceVertex()
        end
        mesh.End()
        parts[#parts + 1] = part
    end
    f:Close()
end

local function Draw(car, glass)
    local base = car:GetWorldTransformMatrix()
    car.TorqsmithSpin = (car.TorqsmithSpin or 0) + car:GetVelocity():Dot(car:GetRight() * -1) * FrameTime() / RADIUS
    local steer = (car:GetPoseParameter("vehicle_steer") or 0.5) * 2 - 1
    for _, part in ipairs(parts) do
        if part.glass == glass then
            local place = Matrix(base)
            place:Translate(part.middle)
            if part.wheel > 0 then
                if part.wheel < 3 then place:Rotate(Angle(0, -steer * 30, 0)) end
                place:Rotate(Angle(0, 0, -math.deg(car.TorqsmithSpin)))
            end
            render.SetMaterial(materials[glass])
            cam.PushModelMatrix(place)
            part.mesh:Draw()
            cam.PopModelMatrix()
        end
    end
end

local function Cars(glass)
    for _, car in ipairs(ents.FindByClass("prop_vehicle_jeep")) do
        if car:GetVehicleClass() == ID and not car:IsDormant() then
            if not parts then Load() end
            car:SetNoDraw(true)
            Draw(car, glass)
        end
    end
end

hook.Add("PostDrawOpaqueRenderables", ID, function(_, sky) if not sky then Cars(0) end end)
hook.Add("PostDrawTranslucentRenderables", ID, function(_, sky) if not sky then Cars(1) end end)
"#));
    made.text("addon.json", serde_json::to_string_pretty(&serde_json::json!({"title": info.title, "type": "vehicle", "tags": ["fun", "realism"], "ignore": ["source/*", "*.md"]})).expect("plain values"));
    made.note("In the spawn menu: Vehicles, Torqsmith. The car needs the buggy of Half-Life 2, which every Garry's Mod has");
    made.note("Collision and grip are those of the jeep, so a much longer car can reach into walls");
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addons_and_textures_come_out_right() {
        let info = Info { title: "Test".into(), ..Info::default() };
        let files = vec![("lua/autorun/a.lua".into(), b"print(1)".to_vec()), ("source/a.smd".into(), vec![1])];
        let (title, _, again) = read_gma(&gma(&files, &info).unwrap()).unwrap();
        assert_eq!((title.as_str(), again), ("Test", vec![files[0].clone()]));
        assert!(gma(&vec![files[1].clone()], &info).is_err());
        let t = vtf(&super::super::plain([255, 0, 0, 255], 64)).unwrap();
        assert_eq!((t.len(), t[56]), (80 + 128 + (0..7).map(|m| (64usize >> m).max(1).div_ceil(4).pow(2) * 8).sum::<usize>(), 7));
    }
}
