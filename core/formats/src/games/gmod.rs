//! Addons for Garry's Mod: GMA archives, textures of the Source engine, and a car that needs no compiler.

use super::{Files, Info, Made, Read, drive::{Drive, Engine, spots}, has_alpha, levels};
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
    made.text(format!("source/{id}.qc"), format!("// For the model builder that comes with Garry's Mod on Windows (bin/studiomdl.exe)\n$modelname \"{id}/{id}.mdl\"\n$cdmaterials \"models/{id}\"\n$body body \"{id}.smd\"\n$surfaceprop \"metal\"\n$sequence idle \"{id}.smd\"\n$collisionmodel \"{id}.smd\" {{ $mass {:.0} $concave $maxconvexpieces 32 }}\n", super::guess(car).drive.mass));
    Ok(())
}

/// How the car drives, as a vehicle script of the engine
fn vehicle(car: &Car, d: &Drive) -> String {
    let mph = |v: f32| v / 1.609;
    let gears: String = d.gears.iter().map(|g| format!("\t\t\"gear\"\t\"{g:.2}\"\n")).collect();
    let axle = |radius: f32, torque: f32, brake: f32| format!("\t\"axle\"\n\t{{\n\t\t\"wheel\"\n\t\t{{\n\t\t\t\"radius\"\t\"{radius:.1}\"\n\t\t\t\"mass\"\t\"100\"\n\t\t\t\"damping\"\t\"0\"\n\t\t\t\"rotdamping\"\t\"0.0\"\n\t\t\t\"material\"\t\"jeeptire\"\n\t\t\t\"skidmaterial\"\t\"slidingrubbertire\"\n\t\t\t\"brakematerial\"\t\"brakingrubbertire\"\n\t\t}}\n\t\t\"suspension\"\n\t\t{{\n\t\t\t\"springConstant\"\t\"{:.1}\"\n\t\t\t\"springDamping\"\t\"0.9\"\n\t\t\t\"stabilizerConstant\"\t\"10\"\n\t\t\t\"springDampingCompression\"\t\"9\"\n\t\t\t\"maxBodyForce\"\t\"9\"\n\t\t}}\n\t\t\"torquefactor\"\t\"{torque:.2}\"\n\t\t\"brakefactor\"\t\"{brake:.2}\"\n\t}}\n", 40.0 * d.springs);
    let radius = car.radius * SCALE;
    // The engine takes about twice the power in hp, and its wheels are counted in inches.
    let power = d.power() * 1.36 * 2.0;
    format!(
        "\"vehicle\"\n{{\n\t\"wheelsperaxle\"\t\"2\"\n\t\"body\"\n\t{{\n\t\t\"countertorquefactor\"\t\"0.9\"\n\t\t\"massCenterOverride\"\t\"0 0 8\"\n\t\t\"massoverride\"\t\"{:.0}\"\n\t\t\"addgravity\"\t\"{:.2}\"\n\t\t\"maxAngularVelocity\"\t\"720\"\n\t}}\n\t\"engine\"\n\t{{\n\t\t\"horsepower\"\t\"{power:.0}\"\n\t\t\"maxrpm\"\t\"{:.0}\"\n\t\t\"maxspeed\"\t\"{:.0}\"\n\t\t\"maxReverseSpeed\"\t\"25\"\n\t\t\"autobrakeSpeedGain\"\t\"1.1\"\n\t\t\"autobrakeSpeedFactor\"\t\"{:.1}\"\n\t\t\"autotransmission\"\t\"1\"\n\t\t\"axleratio\"\t\"{:.2}\"\n{gears}\t\t\"shiftuprpm\"\t\"{:.0}\"\n\t\t\"shiftdownrpm\"\t\"{:.0}\"\n\t}}\n\t\"steering\"\n\t{{\n\t\t\"degreesSlow\"\t\"{:.0}\"\n\t\t\"degreesFast\"\t\"{:.0}\"\n\t\t\"degreesBoost\"\t\"8\"\n\t\t\"steeringExponent\"\t\"1.4\"\n\t\t\"slowcarspeed\"\t\"15\"\n\t\t\"fastcarspeed\"\t\"60\"\n\t\t\"slowSteeringRate\"\t\"4.0\"\n\t\t\"fastSteeringRate\"\t\"2.0\"\n\t\t\"steeringRestRateSlow\"\t\"4.0\"\n\t\t\"steeringRestRateFast\"\t\"2.0\"\n\t\t\"turnThrottleReduceSlow\"\t\"0.01\"\n\t\t\"turnThrottleReduceFast\"\t\"2.0\"\n\t\t\"brakeSteeringRateFactor\"\t\"6\"\n\t\t\"throttleSteeringRestRateFactor\"\t\"2\"\n\t\t\"boostSteeringRestRateFactor\"\t\"1.7\"\n\t\t\"boostSteeringRateFactor\"\t\"1.7\"\n\t\t\"powerSlideAccel\"\t\"250\"\n\t\t\"skidallowed\"\t\"1\"\n\t\t\"dustcloud\"\t\"1\"\n\t}}\n{}{}}}\n\n\"vehicle_sounds\"\n{{\n\t\"crashsound\"\n\t{{\n\t\t\"min_speed\"\t\"350\"\n\t\t\"min_speed_change\"\t\"250\"\n\t\t\"sound\"\t\"ATV_impact_medium\"\n\t\t\"gear_limit\"\t\"1\"\n\t}}\n\t\"crashsound\"\n\t{{\n\t\t\"min_speed\"\t\"450\"\n\t\t\"min_speed_change\"\t\"350\"\n\t\t\"sound\"\t\"ATV_impact_heavy\"\n\t}}\n}}\n",
        d.mass, 0.5 + 0.3 * (d.grip - 1.0).max(0.0), d.redline, mph(d.speed), 3.0 * d.brakes, d.last(car.radius), d.redline * 0.92, d.redline * 0.45, d.steering, (d.steering * 0.35).max(6.0),
        axle(radius, d.front, 0.6), axle(radius, 1.0 - d.front, 0.4)
    )
}

/// Damage: hits and crashes wear the car down until it smokes, stops and burns.
fn server(d: &Drive) -> String {
    let health = (300.0f32 / d.dents.max(0.05)).round();
    format!(r#"    local HEALTH = {health}
    local function Hurt(car, amount)
        if car.TorqsmithDead then return end
        car.TorqsmithHealth = math.max(0, (car.TorqsmithHealth or HEALTH) - amount)
        car:SetNWFloat("TorqsmithHealth", car.TorqsmithHealth / HEALTH)
        if car.TorqsmithHealth <= 0 then
            car.TorqsmithDead = true
            car:EnableEngine(false)
            car:Ignite(15)
        end
    end
    hook.Add("PlayerSpawnedVehicle", ID, function(_, car)
        if car:GetVehicleClass() ~= ID then return end
        car:SetNWFloat("TorqsmithHealth", 1)
        car:AddCallback("PhysicsCollide", function(_, data)
            local change = (data.OurOldVelocity - data.OurNewVelocity):Length()
            if data.DeltaTime > 0.2 and change > 250 then Hurt(car, (change - 250) * {crash:.3}) end
        end)
    end)
    hook.Add("EntityTakeDamage", ID, function(car, info)
        if car:IsVehicle() and car:GetVehicleClass() == ID then Hurt(car, info:GetDamage() * {shots:.3}) end
    end)
"#, crash = 0.15 * d.parts, shots = d.wear)
}

/// Engine sound with its turns, smoke, headlights and neon
fn client(car: &Car, d: &Drive) -> String {
    let spots = spots(car);
    let at = |v: Vec3| { let p = to_game(v) * SCALE; format!("Vector({:.1}, {:.1}, {:.1})", p.x, p.y, p.z) };
    let color = |c: [u8; 3]| format!("Color({}, {}, {})", c[0], c[1], c[2]);
    let speeds: Vec<String> = d.speeds().iter().map(|s| format!("{s:.0}")).collect();
    let neon = match d.lights.neon {
        Some(c) => format!(r#"
        if car:GetNWBool("TorqsmithLights", true) then
            local glow = DynamicLight(car:EntIndex())
            if glow then
                local c = {}
                glow.pos = car:GetPos() + car:GetUp() * 4
                glow.r, glow.g, glow.b = c.r, c.g, c.b
                glow.brightness, glow.size, glow.decay = 3, 170, 1000
                glow.dietime = CurTime() + 0.2
            end
        end"#, if d.lights.changing { "HSVToColor(CurTime() * 40 % 360, 1, 1)".into() } else { color(c) }),
        None => String::new(),
    };
    let smoke = if d.smoke > 0.0 && d.engine != Engine::Electric { format!(r#"
        if on and CurTime() > (car.TorqsmithSmoke or 0) then
            car.TorqsmithSmoke = CurTime() + 0.08
            local emitter = ParticleEmitter(car:GetPos())
            for _, place in ipairs({{ {}, {} }}) do
                local puff = emitter:Add("particle/smokesprites_0001", car:LocalToWorld(place))
                if puff then
                    puff:SetVelocity(car:GetVelocity() * 0.6 + VectorRand() * 6)
                    puff:SetDieTime(0.7)
                    puff:SetStartAlpha(math.min(200, {:.0} + gas * 30 + (1 - health) * 150))
                    puff:SetEndAlpha(0)
                    puff:SetStartSize(2)
                    puff:SetEndSize(14 + (1 - health) * 30)
                    local gray = 40 + health * 110
                    puff:SetColor(gray, gray, gray)
                end
            end
            emitter:Finish()
        end"#, at(spots[2].place), at(spots[3].place), 25.0 * d.smoke) } else { String::new() };
    format!(r#"local TOPS, IDLE, RED = {{ {tops} }}, {idle:.0}, {red:.0}

-- Turns of the engine from the speed and the gear that fits it
local function Turns(car)
    local speed = car:GetVelocity():Length() * 0.06858
    for i, top in ipairs(TOPS) do
        if speed < top * 0.95 or i == #TOPS then
            return math.Clamp(speed / top * RED, IDLE, RED), i, speed
        end
    end
end

local function Live(car)
    local driver = car:GetDriver()
    local health = car:GetNWFloat("TorqsmithHealth", 1)
    local on = IsValid(driver) and health > 0
    local turns, gear, speed = Turns(car)
    local gas = on and driver == LocalPlayer() and driver:KeyDown(IN_FORWARD) and 1 or 0
    car.TorqsmithTurns = Lerp(FrameTime() * 6, car.TorqsmithTurns or IDLE, math.min(RED, turns + gas * 600))
    if on then
        if not car.TorqsmithSound then
            car.TorqsmithSound = CreateSound(car, ID .. "/engine.wav")
            car.TorqsmithSound:PlayEx(0.6, 60)
            car:CallOnRemove("TorqsmithSound", function() if car.TorqsmithSound then car.TorqsmithSound:Stop() end end)
        end
        car.TorqsmithSound:ChangePitch(math.Clamp(car.TorqsmithTurns / {made:.0} * 100, 25, 255), 0.05)
        car.TorqsmithSound:ChangeVolume(0.55 + gas * 0.4, 0.1)
    elseif car.TorqsmithSound then
        car.TorqsmithSound:Stop()
        car.TorqsmithSound = nil
    end
    -- Headlights: one lamp that throws light, switched with the flashlight key
    if on and driver == LocalPlayer() and input.WasKeyPressed(KEY_F) then car.TorqsmithLamp = not car.TorqsmithLamp end
    if on and car.TorqsmithLamp then
        if not IsValid(car.TorqsmithBeam) then
            car.TorqsmithBeam = ProjectedTexture()
            car.TorqsmithBeam:SetTexture("effects/flashlight001")
            car.TorqsmithBeam:SetFarZ(1400)
            car.TorqsmithBeam:SetFOV(75)
            car.TorqsmithBeam:SetColor({head})
            car.TorqsmithBeam:SetBrightness({strength:.1})
            car:CallOnRemove("TorqsmithBeam", function() if IsValid(car.TorqsmithBeam) then car.TorqsmithBeam:Remove() end end)
        end
        car.TorqsmithBeam:SetPos(car:LocalToWorld({lamp}))
        car.TorqsmithBeam:SetAngles((car:GetRight() * -1):Angle())
        car.TorqsmithBeam:Update()
    elseif IsValid(car.TorqsmithBeam) then
        car.TorqsmithBeam:Remove()
    end
{neon}{smoke}
end

hook.Add("Think", ID, function()
    for _, car in ipairs(ents.FindByClass("prop_vehicle_jeep")) do
        if car:GetVehicleClass() == ID and not car:IsDormant() then Live(car) end
    end
end)

hook.Add("HUDPaint", ID, function()
    local car = LocalPlayer():GetVehicle()
    if not IsValid(car) or car:GetVehicleClass() ~= ID then return end
    local turns = car.TorqsmithTurns or IDLE
    local _, gear, speed = Turns(car)
    local x, y = ScrW() - 260, ScrH() - 90
    draw.RoundedBox(6, x, y, 220, 56, Color(0, 0, 0, 160))
    draw.RoundedBox(3, x + 10, y + 38, 200 * turns / RED, 8, turns > RED * 0.92 and Color(230, 60, 50) or color_white)
    draw.SimpleText(string.format("%d km/h   gear %d   %d rpm", speed, gear, math.Round(turns, -1)), "DermaDefaultBold", x + 10, y + 12, color_white)
end)
"#, tops = speeds.join(", "), idle = d.idle, red = d.redline, made = super::sound::RPM, head = color(d.lights.head), strength = 2.5 * d.lights.strength, lamp = at(Vec3::new(0.0, spots[0].place.y, spots[0].place.z + 0.1)))
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    let id = &info.id;
    shape(car, info, &mut made)?;
    let (radius, title, author) = (car.radius * SCALE, &info.title, info.author());
    let d = super::guess(car).drive;
    let (steering, server, client) = (d.steering, server(&d), client(car, &d));
    made.text(format!("scripts/vehicles/{id}.txt"), vehicle(car, &d));
    made.add(format!("sound/{id}/engine.wav"), super::sound::engine(&d));
    made.text(format!("lua/autorun/{id}.lua"), format!(r#"-- {title} by {author}
-- Weight, engine, gears and grip are in scripts/vehicles/{id}.txt. This file shows the model, the lights and the
-- smoke, plays the engine and counts the damage.
local ID = "{id}"

list.Set("Vehicles", ID, {{
    Name = "{title}",
    Class = "prop_vehicle_jeep",
    Category = "Torqsmith",
    Author = "{author}",
    Information = "",
    Model = "models/buggy.mdl",
    KeyValues = {{ vehiclescript = "scripts/vehicles/{id}.txt" }}
}})

if SERVER then
    AddCSLuaFile()
{server}    resource.AddFile("materials/" .. ID .. "/car.vmt")
    resource.AddFile("materials/" .. ID .. "/glass.vmt")
    resource.AddFile("data_static/" .. ID .. ".dat")
    resource.AddFile("sound/" .. ID .. "/engine.wav")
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
                if part.wheel < 3 then place:Rotate(Angle(0, -steer * {steering:.0}, 0)) end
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

{client}
hook.Add("PostDrawOpaqueRenderables", ID, function(_, sky) if not sky then Cars(0) end end)
hook.Add("PostDrawTranslucentRenderables", ID, function(_, sky) if not sky then Cars(1) end end)
"#));
    made.text("addon.json", serde_json::to_string_pretty(&serde_json::json!({"title": info.title, "type": "vehicle", "tags": ["fun", "realism"], "ignore": ["source/*", "*.md"]})).expect("plain values"));
    made.note("In the spawn menu: Vehicles, Torqsmith. The car needs the buggy of Half-Life 2, which every Garry's Mod has");
    made.note("The shape for collisions is that of the jeep, so a much longer car can reach into walls");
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
