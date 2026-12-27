//! The well-known tools for each game: what they are for, and which of their work is done here already.

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    /// What this app does of it; empty when the tool is still needed
    pub here: &'static str,
    pub url: &'static str,
}

const fn tool(name: &'static str, about: &'static str, here: &'static str, url: &'static str) -> Tool {
    Tool { name, about, here, url }
}

const BLENDER: Tool = tool("Blender", "Models, skeletons and animations", "Opens .glb, .fbx and .obj from it", "https://www.blender.org");

/// Name of the game and its tools
pub const ALL: [(&str, &[Tool]); 13] = [
    ("GTA 6", &[
        tool("Vice City Studio", "Vehicles, characters, archives and scripts", "All pages of the menu GTA 6", ""),
        BLENDER,
    ]),
    ("GTA 5 and FiveM", &[
        tool("OpenIV", "Archives, textures and models", "Textures, models and data files; encrypted archives stay closed", "https://openiv.com"),
        tool("CodeWalker", "Map, archives and every kind of file", "3D viewer, textures and data files", "https://github.com/dexyfex/CodeWalker"),
        tool("Sollumz", "Models of the game in Blender", "Cars with another car as the base", "https://github.com/Sollumz/Sollumz"),
        tool("ZModeler 3", "Models with skeleton and damage", "", "https://www.zmodeler3.com"),
        BLENDER,
    ]),
    ("GTA 4", &[
        tool("OpenIV", "Archives, textures and models", "Open archives, textures and models", "https://openiv.com"),
        tool("SparkIV", "Archives and textures", "Open archives and textures", "https://github.com/ahmed605/SparkIV"),
        BLENDER,
    ]),
    ("GTA San Andreas and MTA", &[
        tool("Magic.TXD", "Textures", "Everything on the page TXD Textures", "https://github.com/FrannDzs/Magic.TXD"),
        tool("DragonFF", "Models and collision in Blender", "Models, textures and collision are written completely", "https://github.com/Parik27/DragonFF"),
        tool("IMG tools", "Archives", "Open, change and rebuild archives", "https://gtamods.com/wiki/IMG_archive"),
        BLENDER,
    ]),
    ("Assetto Corsa", &[
        tool("Content Manager", "Installs mods, edits skins and shows cars", "3D viewer, skins, data files and packing", "https://acstuff.club/app/"),
        tool("Custom Shaders Patch", "Weather, light and effects in the game", "", "https://acstuff.club/patch/"),
        tool("ksEditor", "Writes .kn5; part of the SDK in the folder of the game", "Writes and reads .kn5 with materials and textures", ""),
        tool("Blender tools for Assetto Corsa", "Exports .kn5 from Blender", "Opens .glb, .fbx and .obj instead", "https://github.com/moppius/blender-assetto-corsa-tools"),
        BLENDER,
    ]),
    ("Assetto Corsa Rally", &[
        tool("ACR Livery Tool", "Liveries on the model of the car", "Makes the whole livery folder", "https://github.com/agastal/AcrLiveryTool-Release"),
        tool("ACR Launcher", "Starts the game and sorts mods", "", "https://github.com/VictorLab75/AssettoCorsaRally-Launcher"),
    ]),
    ("Assetto Corsa EVO", &[
        tool("ACEvo.Package", "Opens and packs .kspkg", "Opens, changes and packs .kspkg", "https://github.com/Nenkai/ACEvo.Package"),
        tool("LSP Converter", "Turns cars of Assetto Corsa into ones for EVO", "Makes the car it starts from", "https://github.com/La-Shush-Performance/lsp-converter"),
    ]),
    ("BeamNG.drive", &[
        tool("JBeam Editor for Blender", "Nodes and beams in 3D", "Writes a working body for cars, props and figures", "https://github.com/BeamNG/Blender-JBeam-Editor"),
        tool("World Editor", "Maps; F11 in the game", "Objects with materials for it", ""),
        BLENDER,
    ]),
    ("ETS 2 and ATS", &[
        tool("SCS Conversion Tools", "Makes .pmd from .pim", "Writes the .pim, .pit and textures they read", "https://modding.scssoft.com/wiki/Documentation/Tools/Conversion_Tools"),
        tool("SCS Blender Tools", "Models of the game in Blender", "Writes and shows .pim without Blender", "https://github.com/SCSSoftware/BlenderTools"),
        BLENDER,
    ]),
    ("Minecraft", &[
        tool("Blockbench", "Models of cubes, skins and animations", "Makes items, creatures and buildings from any model", "https://www.blockbench.net"),
        tool("MCreator", "Mods with blocks, items and own code", "Data packs, resource packs and add-ons", "https://mcreator.net"),
        tool("Data pack generators of Misode", "Forms for every file of a data pack", "Templates and checks", "https://misode.github.io"),
        tool("bridge.", "Editor for Bedrock add-ons", "Add-ons with items, creatures and skins", "https://bridge-core.app"),
    ]),
    ("Garry's Mod", &[
        tool("Crowbar", "Reads and builds .mdl", "Makes .smd and .qc for it", "https://developer.valvesoftware.com/wiki/Crowbar"),
        tool("VTFEdit Reloaded", "Textures", "Reads and writes .vtf", "https://github.com/Sky-rym/VTFEdit-Reloaded"),
        tool("Blender Source Tools", "Models of the engine in Blender", "Writes and shows .smd", "https://developer.valvesoftware.com/wiki/Blender_Source_Tools"),
        tool("Hammer++", "Maps", "", "https://developer.valvesoftware.com/wiki/Hammer%2B%2B"),
        tool("gmad and gmpublish", "Pack and upload addons; part of the game", "Opens and packs .gma", "https://wiki.facepunch.com/gmod/Workshop_Addon_Creation"),
    ]),
    ("Arma 3 and DayZ", &[
        tool("Arma 3 Tools", "Object Builder, Addon Builder and signing", "Writes and shows .p3d, .paa and .pbo", "https://community.bistudio.com/wiki/Arma_3_Tools"),
        tool("DayZ Tools", "The same for DayZ, with Workbench", "Objects, clothes, looks and scripts", "https://store.steampowered.com/app/830640/DayZ_Tools/"),
        tool("Arma 3 Object Builder", "Models of the engine in Blender", "Objects and cars from any model", "https://github.com/MrClock8163/Arma3ObjectBuilder"),
        tool("HEMTT", "Builds and checks addons", "Packs .pbo and checks configs", "https://github.com/BrettMayson/HEMTT"),
        BLENDER,
    ]),
    ("Cyberpunk 2077", &[
        tool("WolvenKit", "Opens and packs .archive", "Prepares the project with .glb and records", "https://github.com/WolvenKit/WolvenKit"),
        tool("TweakXL", "Changes records of the game", "Writes the .yaml it reads", "https://github.com/psiberx/cp2077-tweak-xl"),
        tool("ArchiveXL", "Adds clothes, texts and more", "Writes the .xl it reads", "https://github.com/psiberx/cp2077-archive-xl"),
        tool("redscript", "Scripts", "Templates and editor", "https://github.com/jac3km4/redscript"),
        tool("Cyber Engine Tweaks", "Console and Lua mods", "Templates and editor", "https://github.com/maximegmd/CyberEngineTweaks"),
        BLENDER,
    ]),
];

/// The tools of a game of [`super::Game`]
pub fn of(game: super::Game) -> &'static [Tool] {
    use super::Game as G;
    let name = match game {
        G::AssettoCorsa => "Assetto Corsa",
        G::AcRally => "Assetto Corsa Rally",
        G::AcEvo => "Assetto Corsa EVO",
        G::BeamNg => "BeamNG.drive",
        G::Truck => "ETS 2 and ATS",
        G::Minecraft => "Minecraft",
        G::GarrysMod => "Garry's Mod",
        G::Arma | G::DayZ => "Arma 3 and DayZ",
        G::Cyberpunk => "Cyberpunk 2077",
    };
    ALL.iter().find(|g| g.0 == name).map_or(&[], |g| g.1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_game_has_its_tools() {
        assert!(super::super::Game::ALL.into_iter().all(|g| !super::of(g).is_empty()));
    }
}
