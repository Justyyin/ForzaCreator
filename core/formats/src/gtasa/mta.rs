//! Resources for MTA San Andreas: a folder or ZIP with `meta.xml`, a script and the files of a model.

use crate::{Result, err, zip_write};

/// Files that take the place of a model of the game, or come as a new one
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// Name of the files without their end
    pub file: String,
    /// Number of the model of the game that is replaced, or that a new one is made after
    pub id: u32,
    /// A new model next to the ones of the game, in place of a replaced one
    pub new: bool,
    pub dff: Option<Vec<u8>>,
    pub txd: Option<Vec<u8>>,
    pub col: Option<Vec<u8>>,
    /// Handling as names of MTA and their values, written as Lua
    pub handling: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resource {
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
    pub models: Vec<Model>,
}

/// A name of a resource or of a file in one
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 60 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// What MTA replaces with a model of this number
pub fn kind(id: u32) -> Option<&'static str> {
    match id {
        400..=611 => Some("vehicle"),
        0..=312 => Some("ped"),
        321..=18630 => Some("object"),
        _ => None,
    }
}

/// Values of `handling.cfg` as `setVehicleHandling` of MTA names them. The columns are those of [`super::data::HANDLING`].
pub fn handling(values: &[String]) -> Vec<(String, String)> {
    let get = |i: usize| values.get(i).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (column, name) in [
        (1, "mass"), (2, "turnMass"), (3, "dragCoeff"), (7, "percentSubmerged"), (8, "tractionMultiplier"), (9, "tractionLoss"), (10, "tractionBias"), (11, "numberOfGears"), (12, "maxVelocity"),
        (13, "engineAcceleration"), (14, "engineInertia"), (17, "brakeDeceleration"), (18, "brakeBias"), (20, "steeringLock"), (21, "suspensionForceLevel"), (22, "suspensionDamping"),
        (23, "suspensionHighSpeedDamping"), (24, "suspensionUpperLimit"), (25, "suspensionLowerLimit"), (26, "suspensionFrontRearBias"), (27, "suspensionAntiDiveMultiplier"), (28, "seatOffsetDistance"), (29, "collisionDamageMultiplier"),
    ] {
        if get(column).parse::<f32>().is_ok() {
            out.push((name.into(), get(column)));
        }
    }
    if [4, 5, 6].iter().all(|i| get(*i).parse::<f32>().is_ok()) {
        out.push(("centerOfMass".into(), format!("{{ {}, {}, {} }}", get(4), get(5), get(6))));
    }
    if let Some(drive) = [("F", "fwd"), ("R", "rwd"), ("4", "awd")].iter().find(|d| d.0 == get(15)) {
        out.push(("driveType".into(), format!("\"{}\"", drive.1)));
    }
    if let Some(engine) = [("P", "petrol"), ("D", "diesel"), ("E", "electric")].iter().find(|d| d.0 == get(16)) {
        out.push(("engineType".into(), format!("\"{}\"", engine.1)));
    }
    for (column, name) in [(31, "modelFlags"), (32, "handlingFlags")] {
        if u32::from_str_radix(&get(column), 16).is_ok() {
            out.push((name.into(), format!("0x{}", get(column))));
        }
    }
    out
}

impl Resource {
    /// All files of the resource with their paths in it
    pub fn files(&self) -> Result<Vec<(String, Vec<u8>)>> {
        if !valid_name(&self.name) {
            return err("The name of a resource has letters, digits, - and _ only");
        }
        if self.models.is_empty() {
            return err("There is no model in the resource yet");
        }
        let mut files = Vec::new();
        let mut client = String::from("-- Loads the models of this resource. The order matters: collision, textures, model.\n\nlocal models = {\n");
        let mut server = String::new();
        for (i, m) in self.models.iter().enumerate() {
            let Some(kind) = kind(m.id) else { return err(format!("MTA replaces no model with the number {}", m.id)) };
            if !valid_name(&m.file) || self.models[..i].iter().any(|o| o.file.eq_ignore_ascii_case(&m.file)) {
                return err(format!("\"{}\" is taken or is no name for a file. Letters, digits, - and _ only", m.file));
            }
            if m.dff.is_none() && m.txd.is_none() && m.col.is_none() {
                return err(format!("{} has no files", m.file));
            }
            client += &format!("    {{ file = \"{}\", id = {}, kind = \"{kind}\", new = {}", m.file, m.id, m.new);
            for (end, data) in [("col", &m.col), ("txd", &m.txd), ("dff", &m.dff)] {
                if let Some(data) = data {
                    client += &format!(", {end} = true");
                    files.push((format!("models/{}.{end}", m.file), data.clone()));
                }
            }
            client += " },\n";
            if !m.handling.is_empty() {
                if m.new {
                    return err(format!("Handling goes with a replaced vehicle only; {} is a new one", m.file));
                }
                let values: Vec<String> = m.handling.iter().map(|(k, v)| format!("        {k} = {v},\n")).collect();
                server += &format!("    [{}] = {{\n{}    }},\n", m.id, values.concat());
            }
        }
        client += CLIENT;
        let mut meta = format!(
            "<meta>\n    <info name=\"{}\" author=\"{}\" version=\"{}\" description=\"{}\" type=\"script\" />\n    <script src=\"client.lua\" type=\"client\" />\n",
            xml(&self.name),
            xml(&self.author),
            xml(if self.version.is_empty() { "1.0.0" } else { &self.version }),
            xml(&self.description)
        );
        if !server.is_empty() {
            meta += "    <script src=\"server.lua\" type=\"server\" />\n";
            files.push(("server.lua".into(), format!("-- Handling of the vehicles in this resource\n\nlocal handling = {{\n{server}}}\n{SERVER}").into_bytes()));
        }
        files.iter().filter(|f| f.0.starts_with("models/")).for_each(|f| meta += &format!("    <file src=\"{}\" />\n", f.0));
        meta += "</meta>\n";
        files.insert(0, ("client.lua".into(), client.into_bytes()));
        files.insert(0, ("meta.xml".into(), meta.into_bytes()));
        Ok(files)
    }

    pub fn save_zip(&self, target: &std::path::Path) -> Result<()> {
        zip_write::create_from(target, self.files()?)
    }
}

const CLIENT: &str = r#"}

-- Models that are new get a number from MTA. Other scripts ask for it with
-- exports[resourceName]:getModel("file")
local numbers = {}

function getModel(file)
    return numbers[file]
end

local function path(model, extension)
    return "models/" .. model.file .. "." .. extension
end

local function load(model)
    local id = model.id
    if model.new then
        id = engineRequestModel(model.kind, model.id)
        if not id then
            outputDebugString("No free model number for " .. model.file, 1)
            return
        end
    end
    numbers[model.file] = id
    if model.col then
        local col = engineLoadCOL(path(model, "col"))
        if col then
            engineReplaceCOL(col, id)
        end
    end
    if model.txd then
        local txd = engineLoadTXD(path(model, "txd"))
        if txd then
            engineImportTXD(txd, id)
        end
    end
    if model.dff then
        local dff = engineLoadDFF(path(model, "dff"))
        if not dff or not engineReplaceModel(dff, id) then
            outputDebugString("The model " .. model.file .. " could not be loaded", 1)
        end
    end
end

addEventHandler("onClientResourceStart", resourceRoot, function()
    for _, model in ipairs(models) do
        load(model)
    end
end)

addEventHandler("onClientResourceStop", resourceRoot, function()
    for _, model in ipairs(models) do
        if model.new and numbers[model.file] then
            engineFreeModel(numbers[model.file])
        end
    end
end)
"#;

const SERVER: &str = r#"
addEventHandler("onResourceStart", resourceRoot, function()
    for model, values in pairs(handling) do
        for name, value in pairs(values) do
            setModelHandling(model, name, value)
        end
        for _, vehicle in ipairs(getElementsByType("vehicle")) do
            if getElementModel(vehicle) == model then
                for name, value in pairs(values) do
                    setVehicleHandling(vehicle, name, value)
                end
            end
        end
    end
end)

addEventHandler("onResourceStop", resourceRoot, function()
    for model in pairs(handling) do
        for name in pairs(getOriginalHandling(model)) do
            setModelHandling(model, name, nil)
        end
    end
end)
"#;

/// Scripts for one car model: how it drives, its engine sound, headlights and neon. Client, then server.
pub fn car_scripts(model: u32, d: &crate::games::drive::Drive) -> (String, String) {
    let l = &d.lights;
    let handling: String = handling(&crate::games::drive::line_sa("car", d).split_whitespace().map(str::to_owned).collect::<Vec<_>>()).iter().map(|(n, v)| format!("    {{'{n}', {v}}},\n")).collect();
    let server = format!("-- Values of driving and damage for model {model}\nlocal MODEL = {model}\nlocal VALUES = {{\n{handling}}}\nlocal function set()\n    for _, value in ipairs(VALUES) do setModelHandling(MODEL, value[1], value[2]) end\nend\naddEventHandler('onResourceStart', resourceRoot, set)\naddEventHandler('onResourceStop', resourceRoot, function() setModelHandling(MODEL) end)\n");
    let speeds = d.speeds().iter().map(|s| format!("{s:.0}")).collect::<Vec<_>>().join(", ");
    let neon = l.neon.map_or_else(|| "nil".to_owned(), |c| format!("{{{}, {}, {}}}", c[0], c[1], c[2]));
    let head = format!("{}, {}, {}", l.head[0], l.head[1], l.head[2]);
    let client = format!(r#"-- Engine sound with its turns, headlights and neon for model {model}
local MODEL, TOPS, IDLE, RED = {model}, {{{speeds}}}, {idle:.0}, {red:.0}
local NEON, CHANGING = {neon}, {changing}
local cars = {{}}

local function remove(car)
    local own = cars[car]
    if not own then return end
    if isElement(own.sound) then destroyElement(own.sound) end
    for _, light in ipairs(own.lights) do if isElement(light) then destroyElement(light) end end
    cars[car] = nil
end

local function add(car)
    if cars[car] or getElementModel(car) ~= MODEL then return end
    local own = {{lights = {{}}, turns = IDLE}}
    local x, y, z = getElementPosition(car)
    own.sound = playSound3D('engine.wav', x, y, z, true)
    if own.sound then
        setSoundMaxDistance(own.sound, 80)
        attachElements(own.sound, car)
    end
    setVehicleHeadLightColor(car, {head})
    if NEON then
        for _, place in ipairs({{1.3, 0, -1.3}}) do
            local light = createLight(0, x, y, z, 2.5, NEON[1], NEON[2], NEON[3])
            attachElements(light, car, 0, place, -0.6)
            own.lights[#own.lights + 1] = light
        end
    end
    cars[car] = own
end

addEventHandler('onClientResourceStart', resourceRoot, function()
    for _, car in ipairs(getElementsByType('vehicle', root, true)) do add(car) end
end)
addEventHandler('onClientElementStreamIn', root, function() if getElementType(source) == 'vehicle' then add(source) end end)
addEventHandler('onClientElementStreamOut', root, function() remove(source) end)
addEventHandler('onClientElementDestroy', root, function() remove(source) end)

addEventHandler('onClientPreRender', root, function(passed)
    for car, own in pairs(cars) do
        if isElement(car) then
            local x, y, z = getElementVelocity(car)
            local speed = (x * x + y * y + z * z) ^ 0.5 * 180
            local turns = RED
            for i, top in ipairs(TOPS) do
                if speed < top * 0.95 or i == #TOPS then turns = math.max(IDLE, math.min(RED, speed / top * RED)) break end
            end
            own.turns = own.turns + (turns - own.turns) * math.min(1, passed / 150)
            if isElement(own.sound) then
                setSoundSpeed(own.sound, own.turns / {made:.0})
                setSoundVolume(own.sound, getVehicleEngineState(car) and 0.8 or 0)
            end
            if NEON and CHANGING then
                local t = getTickCount() / 1000
                for _, light in ipairs(own.lights) do
                    setLightColor(light, 127 + 127 * math.sin(t), 127 + 127 * math.sin(t + 2.1), 127 + 127 * math.sin(t + 4.2))
                end
            end
        end
    end
end)
-- The game plays its own engine as well; this turns it off while a car of this model is near.
local function quiet() setWorldSoundEnabled(7, next(cars) == nil) setWorldSoundEnabled(8, next(cars) == nil) end
setTimer(quiet, 500, 0)
addEventHandler('onClientResourceStop', resourceRoot, function() setWorldSoundEnabled(7, true) setWorldSoundEnabled(8, true) end)
"#, idle = d.idle, red = d.redline, changing = l.changing, made = crate::games::sound::RPM);
    (client, server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_lists_all_its_files() {
        let model = Model { file: "my-car".into(), id: 411, dff: Some(vec![1]), txd: Some(vec![2]), handling: vec![("mass".into(), "1400.0".into())], ..Model::default() };
        let mut r = Resource { name: "cars".into(), author: "A & \"B\"".into(), models: vec![model.clone()], ..Resource::default() };
        let files = r.files().unwrap();
        let text = |name: &str| String::from_utf8(files.iter().find(|f| f.0 == name).unwrap().1.clone()).unwrap();
        let meta = text("meta.xml");
        assert!(meta.contains("author=\"A &amp; &quot;B&quot;\"") && meta.contains("<file src=\"models/my-car.dff\" />") && meta.contains("server.lua"));
        assert!(text("client.lua").contains("{ file = \"my-car\", id = 411, kind = \"vehicle\", new = false, txd = true, dff = true },"));
        assert!(text("server.lua").contains("[411] = {\n        mass = 1400.0,"));
        let zip = std::env::temp_dir().join(format!("torqsmith-mta-{}.zip", std::process::id()));
        r.save_zip(&zip).unwrap();
        assert_eq!(crate::zip::Archive::open(&zip).unwrap().entries.len(), 5);
        std::fs::remove_file(zip).unwrap();
        r.models.push(model.clone());
        assert!(r.files().is_err());
        r.models = vec![Model { id: 20000, ..model.clone() }];
        assert!(r.files().is_err());
        r.models = vec![Model { new: true, ..model }];
        assert!(r.files().unwrap_err().0.contains("replaced"));
    }

    #[test]
    fn handling_gets_the_names_of_mta() {
        let line = "A 1700.0 5008.3 2.5 0.0 0.1 -0.3 85 0.75 0.85 0.5 5 160.0 25.0 20.0 4 D 6.2 0.60 0 35.0 2.4 0.08 0.0 0.28 -0.14 0.5 0.25 0.27 0.23 25000 20 500002 0 1 0";
        let all = handling(&line.split(' ').map(str::to_owned).collect::<Vec<_>>());
        let get = |n: &str| all.iter().find(|v| v.0 == n).unwrap().1.as_str();
        assert_eq!((get("maxVelocity"), get("driveType"), get("centerOfMass"), get("modelFlags")), ("160.0", "\"awd\"", "{ 0.0, 0.1, -0.3 }", "0x20"));
    }
}
