//! The work each game needs, and which of it is done here already.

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

const MODELING: Tool = tool("3D modeling", "Models, skeletons and animations", "Opens .glb, .fbx and .obj from every 3D program", "");

/// Name of the game and what is needed to make mods for it. Tools are called by what they do.
pub const ALL: [(&str, &[Tool]); 13] = [
    ("GTA 6", &[
        tool("Vehicles, characters and archives", "Cars, people, textures and scripts", "All pages of the menu GTA 6", ""),
        MODELING,
    ]),
    ("GTA 5 and FiveM", &[
        tool("Archives", "Opens .rpf", "Open archives and folders of mods; encrypted ones stay closed", ""),
        tool("Textures and models", "Every .ytd, .yft, .ydr and .ydd", "3D viewer, studio and texture editor", ""),
        tool("Data files", "Handling, colors and variations", "Every value with its meaning", ""),
        tool("Car conversion", "Any car on the skeleton of another", "Auto Car, with damage, sound and exhaust", ""),
        MODELING,
    ]),
    ("GTA 4", &[
        tool("Archives", "Opens .img", "Open archives and folders of mods; encrypted ones stay closed", ""),
        tool("Textures and models", "Every .wtd, .wft and .wdr", "3D viewer, studio and texture editor", ""),
        tool("Data files", "Handling, vehicles and colors", "Every value with its meaning", ""),
        MODELING,
    ]),
    ("GTA San Andreas and MTA", &[
        tool("Textures", "Every .txd", "Everything on the page TXD Textures", ""),
        tool("Models and collision", "Every .dff and .col", "Written completely, with dented parts", ""),
        tool("Archives", "Every .img", "Open, change and rebuild", ""),
        MODELING,
    ]),
    ("Assetto Corsa", &[
        tool("Models", "Every .kn5", "Writes and reads .kn5 with materials and textures", ""),
        tool("Skins and data", "Paint, physics, damage and instruments", "3D viewer, studio, editor and packing", ""),
        tool("Engine sound bank", "Packs sounds into the .bank the game plays", "", "https://www.fmod.com/download"),
        MODELING,
    ]),
    ("Assetto Corsa Rally", &[
        tool("Liveries", "Paint and stickers for the cars", "Makes the whole livery folder", ""),
    ]),
    ("Assetto Corsa EVO", &[
        tool("Packages", "Every .kspkg", "Opens, changes and packs .kspkg", ""),
        tool("Car conversion", "Turns a car of Assetto Corsa into one for EVO, with parts of the installed game", "", "https://www.overtake.gg/news/assetto-corsa-evo-opens-the-gates-to-modding-with-new-sdk-toolset.4550/"),
    ]),
    ("BeamNG.drive", &[
        tool("Nodes and beams", "What holds a car together and bends", "Writes a working body for cars, props and figures", ""),
        tool("Map editor", "F11 in the game", "Objects with materials for it", ""),
        MODELING,
    ]),
    ("ETS 2 and ATS", &[
        tool("Models", "Every .pim and .pit", "Writes and shows them", ""),
        tool("Model conversion", "Turns .pim into the .pmd the game loads; free, from the maker of the game", "", "https://modding.scssoft.com/wiki/Documentation/Tools/Conversion_Tools"),
        MODELING,
    ]),
    ("Minecraft", &[
        tool("Models of cubes", "Items, creatures, skins and buildings", "Makes them from any model", ""),
        tool("Data and resource packs", "Recipes, looks, functions", "Templates, editor and checks", ""),
        tool("Bedrock add-ons", "Items, creatures and skins", "Written and packed as .mcaddon", ""),
    ]),
    ("Garry's Mod", &[
        tool("Textures", "Every .vtf", "Reads and writes .vtf", ""),
        tool("Model sources", "Every .smd and .qc", "Writes and shows them", ""),
        tool("Model building", "Turns .qc into .mdl; comes with the game on Windows (bin/studiomdl.exe)", "", ""),
        tool("Addons", "Every .gma", "Opens and packs .gma", ""),
        tool("Map editor", "Comes with the game on Windows", "", ""),
    ]),
    ("Arma 3 and DayZ", &[
        tool("Models, textures and addons", "Every .p3d, .paa and .pbo", "Writes, shows and packs them", ""),
        tool("Binarizing and signing", "The last step before a release; free on Steam, from the maker of the game", "", "https://community.bistudio.com/wiki/Arma_3_Tools"),
        MODELING,
    ]),
    ("Cyberpunk 2077", &[
        tool("Records and texts", "Every .yaml and .xl", "Writes them with handling, engine and sound", ""),
        tool("Scripts", "Every .reds and .lua", "Templates and editor", ""),
        tool("Archives", "Writes the .archive with the models", "Prepares the project with .glb and records", "https://wiki.redmodding.org/wolvenkit/getting-started/download"),
        MODELING,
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
