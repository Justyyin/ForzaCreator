//! Tools, texts and links, taken over from the Windows version.

use egui_phosphor::regular as icon;

/// The pages of the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Home,
    FirstModGuide,
    Viewer,
    Carbin,
    Lights,
    ManufacturerColors,
    Physics,
    ModelbinEditor,
    ModelbinCreator,
    WheelMaker,
    Conversion,
    Swatchbin,
    MaterialExtractor,
    MaterialsShaders,
    Fxb,
    ModValidator,
    Zip,
    Bxml,
    CarSceneXml,
    StringTables,
    DbCars,
    DbBrowser,
    DbMerge,
    DbSave,
    AnimationSwap,
    Livery,
    Neon,
    Project,
    Assistant,
    Bake,
    Batch,
    Backups,
    Tutorials,
    Update,
    Support,
    Setup,
    Settings,
}

pub struct Tool {
    pub page: Page,
    pub title: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub keywords: &'static str,
    /// False while the page only exists in the Windows version.
    pub ready: bool,
}

const fn tool(
    page: Page,
    title: &'static str,
    icon: &'static str,
    description: &'static str,
    keywords: &'static str,
    ready: bool,
) -> Tool {
    Tool { page, title, icon, description, keywords, ready }
}

pub const TOOLS: &[Tool] = &[
    tool(Page::Home, "Home", icon::HOUSE, "Start page with recent files and the first mod guide", "start recent", true),
    tool(Page::FirstModGuide, "First Mod Guide", icon::GRADUATION_CAP, "Step by step from the game files to a finished mod", "beginner wizard tutorial help steps", true),
    tool(Page::Viewer, "3D Viewer", icon::CUBE, "Open cars and models, look at them, export OBJ or FBX", "view preview model car zip modelbin export screenshot", true),
    tool(Page::Carbin, "Carbin Editor", icon::STACK, "Parts, models, paths and weather flags of a car", "carbin parts scene upgrade rain snow dirt", true),
    tool(Page::Lights, "Lights Editor", icon::LIGHTBULB, "Head, tail and brake lights of a car", "lights lamps attachments presets", true),
    tool(Page::Physics, "Physics Definition Creator", icon::LIGHTNING, "Collision shapes of a car", "physics collision", true),
    tool(Page::ManufacturerColors, "Manufacturer Colors", icon::LIST_BULLETS, "Factory paint colors and their parts", "paint colors manufacturer", true),
    tool(Page::ModelbinEditor, "Modelbin Editor", icon::FILE_ARROW_UP, "Meshes, materials and LOD flags of a modelbin", "modelbin mesh lod material", true),
    tool(Page::ModelbinCreator, "Modelbin Creator", icon::PLUS, "Build a modelbin from FBX or OBJ", "fbx obj import build create blender", true),
    tool(Page::WheelMaker, "Wheel Maker", icon::TIRE, "Turn a wheel model into a replacement for a stock FH6 rim", "wheel rim rims tire obj fbx replace dish ao", true),
    tool(Page::Conversion, "Conversion Tool", icon::ARROWS_LEFT_RIGHT, "Convert models between game versions", "convert fh5 fh6 fm", true),
    tool(Page::Swatchbin, "Swatchbin Editor", icon::PALETTE, "View, edit and create textures", "texture swatchbin dds png", true),
    tool(Page::MaterialExtractor, "Material Extractor", icon::BOOKS, "Extract materials from modelbins", "material extract", true),
    tool(Page::MaterialsShaders, "Materials & Shaders", icon::PUZZLE_PIECE, "Browse materials and shader parameters", "shader material parameters", true),
    tool(Page::Fxb, "FXB Editor", icon::CHART_BAR, "Shader effect files", "fxb effect shader", true),
    tool(Page::ModValidator, "Mod Validator", icon::PULSE, "Check a mod for errors before you share it", "check validate errors warnings", true),
    tool(Page::Zip, "Zip Viewer", icon::FILE_ZIP, "Look inside game ZIPs and build mod ZIPs", "zip archive package", true),
    tool(Page::Bxml, "BXML Editor", icon::FOLDER_SIMPLE, "Binary XML files", "bxml xml", true),
    tool(Page::CarSceneXml, "Car Scene XML", icon::FILE, "Car scene XML files", "xml scene", true),
    tool(Page::DbCars, "Car Editor", icon::CAR, "Prices, engine swaps, power and wheels in the car database", "gamedb database engine swap autoshow price rims tires slt", true),
    tool(Page::DbBrowser, "DB Browser", icon::DATABASE, "Browse and change the tables of a car database", "sql sqlite gamedb table slt", true),
    tool(Page::DbMerge, "Merge Database", icon::GIT_MERGE, "Keep a database mod after a game update", "update merge gamedb sqlite", true),
    tool(Page::DbSave, "Save Editor", icon::GAME_CONTROLLER, "Credits, wheelspins, settings and garage of an FH6 or FH2 save", "save game profile credits wheelspins skill points garage c_profiledata", true),
    tool(Page::AnimationSwap, "Animation Swap", icon::FILM_STRIP, "Door, hood, wing and suspension animations of a car", "clipd scissor doors animation suspension ride height skeleton skeld", true),
    tool(Page::Neon, "Light Editor", icon::LIGHTBULB_FILAMENT, "Headlights, taillights, cockpit lights and a starlight roof", "headlight taillight cockpit interior cabin lamp color star roof strip light glow led", true),
    tool(Page::Livery, "Livery", icon::PAINT_BRUSH_BROAD, "Liveries and vinyl groups: open, draw and export them", "vinyl group livery paint logo design 3so c_group c_livery car sticker", true),
    tool(Page::StringTables, "String Tables", icon::FILE, "Text and names shown in game", "strings text names localization", true),
    tool(Page::Project, "Projects", icon::BRIEFCASE, "A whole mod in one file, built at the press of a button", "project mod build package fcproject workspace", true),
    tool(Page::Assistant, "Assistant", icon::CHAT_CIRCLE_DOTS, "Chat with Claude, Codex or Gemini, give them tasks and keep notes in Obsidian", "ai chat claude codex gemini obsidian vault notes task agent", true),
    tool(Page::Bake, "Texture Baker", icon::CUBE_FOCUS, "Normal map and shadows from a finer model", "bake normal map ao ambient occlusion high poly low poly", true),
    tool(Page::Batch, "Batch Tool", icon::STACK_PLUS, "Convert many textures or models at once", "batch many textures models convert png dds swatchbin glb fbx", true),
    tool(Page::Backups, "Backups", icon::CLOCK_COUNTER_CLOCKWISE, "See and restore the copies of changed files", "backup restore undo original recover", true),
    tool(Page::Setup, "Game Setup", icon::FOLDER, "Tell the app where your Forza games are installed", "game folder path install setup", true),
    tool(Page::Settings, "Settings", icon::GEAR, "Appearance, behaviour and game folders", "settings options theme", true),
    tool(Page::Tutorials, "Tutorials", icon::BOOK_OPEN, "How every tool works, and the Errors FAQ with every error and its fix", "docs documentation help manual errors faq warning failed problem", true),
    tool(Page::Support, "Support", icon::CHATS_CIRCLE, "Get help on Discord", "help discord", true),
    tool(Page::Update, "Update", icon::ARROWS_CLOCKWISE, "Check for a new version", "update version", true),
];

impl Page {
    pub fn tool(self) -> &'static Tool {
        TOOLS.iter().find(|t| t.page == self).expect("every page has an entry")
    }
}

/// Tools whose title, description or keywords contain every word.
pub fn search(query: &str) -> Vec<&'static Tool> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<&Tool> = TOOLS
        .iter()
        .filter(|t| {
            let text = format!("{} {} {}", t.title, t.description, t.keywords).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    if let Some(first) = words.first() {
        found.sort_by_key(|t| !t.title.to_lowercase().starts_with(first));
    }
    found
}

/// Tools that open a file, best match first.
pub fn tools_for(path: &std::path::Path) -> &'static [Page] {
    let is_livery = |p: &std::path::Path| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("C_livery") || n.eq_ignore_ascii_case("C_group"));
    if is_livery(path) {
        return &[Page::Livery];
    }
    if path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("c_profiledata")) {
        return &[Page::DbSave];
    }
    if path.is_dir() {
        let livery = ["C_livery", "C_group"].iter().any(|n| path.join(n).is_file());
        return if livery { &[Page::Livery] } else { &[Page::Viewer] };
    }
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("zip") => &[Page::Viewer, Page::Neon, Page::Zip, Page::ModValidator, Page::Swatchbin, Page::Carbin, Page::Lights, Page::Bxml, Page::StringTables],
        Some("modelbin") => &[Page::Viewer, Page::ModelbinEditor, Page::Conversion, Page::ModValidator, Page::Physics],
        Some("fcproject") => &[Page::Project],
        Some("png" | "jpg" | "jpeg" | "tga" | "bmp" | "webp") => &[Page::Batch, Page::Project],
        Some("fbx" | "obj" | "glb" | "gltf") => &[Page::ModelbinCreator, Page::WheelMaker, Page::Viewer, Page::Bake, Page::Batch, Page::Project],
        Some("clipd") => &[Page::AnimationSwap, Page::Viewer],
        Some("skeld" | "gr2" | "gsf") => &[Page::Viewer],
        Some("materialbin") => &[Page::MaterialsShaders],
        Some("slt" | "sqlite" | "db") => &[Page::DbCars, Page::DbBrowser, Page::DbMerge],
        Some("3so") => &[Page::Livery],
        Some("fxb") => &[Page::Fxb],
        Some("swatchbin" | "dds") => &[Page::Swatchbin],
        Some("minizip") => &[Page::Zip],
        Some("bxml") => &[Page::Bxml],
        Some("xml") => &[Page::CarSceneXml, Page::Bxml],
        Some("avpins") => &[Page::CarSceneXml],
        Some("str") => &[Page::StringTables],
        Some("carbin") => &[Page::Carbin, Page::Conversion, Page::ModValidator],
        Some("bin") => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            if name.contains("light") {
                &[Page::Lights]
            } else if name.contains("physics") {
                &[Page::Physics]
            } else if name.contains("color") {
                &[Page::ManufacturerColors]
            } else {
                &[Page::Lights, Page::Physics, Page::ManufacturerColors]
            }
        }
        _ => &[],
    }
}

/// Everything that some tool opens, for file dialogs.
pub const EXTENSIONS: &[&str] = &["zip", "minizip", "modelbin", "swatchbin", "dds", "bxml", "xml", "avpins", "str", "carbin", "bin", "fbx", "obj", "glb", "gltf", "materialbin", "fxb", "slt", "sqlite", "db", "3so", "fcproject", "png", "jpg", "jpeg", "tga", "bmp", "webp"];

pub enum Nav {
    Item(Page),
    Group { title: &'static str, icon: &'static str, hint: &'static str, pages: &'static [Page] },
}

pub const NAVIGATION: &[Nav] = &[
    Nav::Item(Page::Home),
    Nav::Item(Page::FirstModGuide),
    Nav::Item(Page::Project),
    Nav::Item(Page::Assistant),
    Nav::Item(Page::Viewer),
    Nav::Item(Page::Neon),
    Nav::Item(Page::Livery),
    Nav::Item(Page::WheelMaker),
    Nav::Group {
        title: "Car",
        icon: icon::CAR_PROFILE,
        hint: "Parts, lights, paint and physics of a car",
        pages: &[Page::Carbin, Page::Lights, Page::ManufacturerColors, Page::Physics],
    },
    Nav::Group {
        title: "Models",
        icon: icon::PACKAGE,
        hint: "Edit, build and convert modelbins",
        pages: &[Page::ModelbinEditor, Page::ModelbinCreator, Page::Conversion],
    },
    Nav::Group {
        title: "Textures & Materials",
        icon: icon::PALETTE,
        hint: "Textures, materials and shaders",
        pages: &[Page::Swatchbin, Page::Bake, Page::MaterialExtractor, Page::MaterialsShaders, Page::Fxb],
    },
    Nav::Group {
        title: "Check & Package",
        icon: icon::PULSE,
        hint: "Check a mod, build the ZIP, convert many files and restore backups",
        pages: &[Page::ModValidator, Page::Zip, Page::Batch, Page::Backups],
    },
    Nav::Group {
        title: "Forza Mod Tool",
        icon: icon::WRENCH,
        hint: "The car database: cars, tables and updates",
        pages: &[Page::DbCars, Page::DbBrowser, Page::DbMerge, Page::DbSave, Page::AnimationSwap],
    },
    Nav::Item(Page::Bxml),
    Nav::Item(Page::CarSceneXml),
    Nav::Item(Page::StringTables),
];

/// Entries at the lower end of the list, above Discord and Settings
pub const NAVIGATION_END: &[Nav] = &[
    Nav::Group {
        title: "Help",
        icon: icon::QUESTION,
        hint: "Documentation and updates",
        pages: &[Page::Tutorials, Page::Update],
    },
    Nav::Item(Page::Support),
];

/// Tiles of the start page with their own texts.
pub const TILES: [(Page, &str); 6] = [
    (Page::Viewer, "Preview models in an interactive viewport."),
    (Page::Carbin, "Open, edit, and rebuild carbin bundle archives."),
    (Page::ModelbinEditor, "Inspect and modify .modelbin files and materials."),
    (Page::Swatchbin, "View, edit and create .swatchbin texture files."),
    (Page::Conversion, "Batch convert car scene formats between game versions."),
    (Page::Lights, "Configure car scene lighting presets and attachments."),
];

pub const EMAIL: &str = "info@justyin-dev.de";
pub const WEBSITE: &str = "https://justyin-dev.de/";
pub const DISCORD: &str = "jsyxn";
pub const GITHUB: &str = "https://github.com/Justyyin/ForzaCreator";
pub const DMCA: &str = "https://docs.github.com/en/site-policy/content-removal-policies/dmca-takedown-policy";

pub const LICENSES: &str = concat!(include_str!("../assets/third-party.txt"), "\n\n", include_str!("../../../LICENSE"));

pub const COPYRIGHT: &str = "Every fix and every new feature of ForzaCreator is protected by copyright. Code from this project has been used by others without giving credit. ForzaCreator is open source: most of it under the MIT License, the finished app with its Livery page under the AGPL-3.0. Both require every copy and every reuse of the code to keep the copyright notices and credits. If you want to use code from it, contact me first at info@justyin-dev.de. Any use without credits receives a DMCA takedown.";

pub const ABOUT: [&str; 3] = [
    "This is ForzaCreator, a purely open source community project. I am Justyn, the developer. I work in computer science and build this tool privately in my free time.",
    "This program is in no way meant to compete with other Forza tools, and it is never meant to be anything better.",
    "ForzaCreator is free and always will be. If anyone asks you to pay for it, it is not from me.",
];

pub const LEGAL: [(&str, &str); 5] = [
    ("No affiliation", "This tool is an open source, unofficial fan project. I am not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios, Microsoft, Apple, Sony or any similar company or organization. None of them support, sponsor or endorse this tool."),
    ("Trademarks", "Forza, Forza Horizon, Xbox, Windows, Apple, iOS, PlayStation and all other names, trademarks and logos mentioned belong to their respective owners. They are used here for description only."),
    ("Guides and third-party tools", "The guides and links in this tool describe how users can make changes to their own devices and game installations. Tools and downloads come from third parties, for example TraceX, FH6 Offline Patcher, Forza Mod Tool, palera1n, Dopamine and AnyPS5. I have no control over their content, do not review them exhaustively and take no responsibility for their use."),
    ("Use at your own risk", "Everything is done at your own risk. Mods, patches and jailbreaks can violate terms of service and may lead to bans, data loss or damage to devices. I am not liable for damage, bans or losses resulting from their use, and I give no guarantee of accuracy or timeliness."),
    ("Contact", "For questions or notices, you can reach me by email at info@justyin-dev.de or on Discord as jsyxn."),
];

pub struct Step {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub page: Page,
    pub button: &'static str,
    pub tip: &'static str,
}

pub const STEPS: [Step; 7] = [
    Step { id: "setup", title: "Set up your game folder", text: "Tell the app where Forza Horizon or Forza Motorsport is installed. Textures, tires and game checks need it.", page: Page::Setup, button: "Open Game Setup", tip: "A green dot in the title bar means the game was found." },
    Step { id: "open", title: "Open the car you want to change", text: "Open the car's ZIP from media/cars in the 3D Viewer and look at the parts you want to replace.", page: Page::Viewer, button: "Open 3D Viewer", tip: "Drag the ZIP onto the window. Click a part in the 3D view to find it in the tree." },
    Step { id: "export", title: "Export the part to your 3D program", text: "Export the part as FBX, change it in Blender or another program, and export it again as FBX at scale 1.00.", page: Page::Viewer, button: "Open 3D Viewer", tip: "Export > FBX (Binary) > Export Selected Model. Keep the UV channels." },
    Step { id: "build", title: "Build the modelbin", text: "Load your FBX in the Modelbin Creator, check it with 3D Preview and Mesh Check, then build the modelbin.", page: Page::ModelbinCreator, button: "Open Modelbin Creator", tip: "Tick Interior part for seats and dashboard, so snow and dirt stay off them." },
    Step { id: "carbin", title: "Put the part into the car", text: "Open the car's carbin, add or replace the model, and set its path and weather flags.", page: Page::Carbin, button: "Open Carbin Editor", tip: "The path is filled in when a model with the same name exists. Weather Flags sets rain, dirt and snow like the game." },
    Step { id: "check", title: "Check the mod", text: "Run the Mod Validator on your mod folder or ZIP. Fix every red error; yellow warnings are worth a look.", page: Page::ModValidator, button: "Open Mod Validator", tip: "Every finding explains what it means and how to fix it. Show all lists every file." },
    Step { id: "zip", title: "Package and share", text: "Build the mod ZIP with the same folder layout as the game's car ZIP and share it.", page: Page::Zip, button: "Open Zip Viewer", tip: "Use Forza Zip (Store) for game archives." },
];

/// Shortcuts that work in this version. "Ctrl" is the Command key on a Mac.
pub const SHORTCUTS: [(&str, &str, &str); 29] = [
    ("Everywhere", "Ctrl+K", "Search tools, tasks and recent files"),
    ("Everywhere", "F1", "Show this list of shortcuts"),
    ("Everywhere", "Drag and drop", "Drop a file on the window to open it in the right tool"),
    ("3D Viewer", "Ctrl+O", "Open files"),
    ("3D Viewer", "Ctrl+Shift+O", "Open a folder"),
    ("3D Viewer", "Ctrl+W", "Close the selected file"),
    ("3D Viewer", "Ctrl+Shift+W", "Close all files"),
    ("3D Viewer", "F", "Snap the camera to the selected part"),
    ("3D Viewer", "H", "Hide the selected part"),
    ("3D Viewer", "I", "Isolate the selected part"),
    ("3D Viewer", "U", "Unhide hidden parts"),
    ("3D Viewer", "W A S D", "Walk, when the camera is set to Walk"),
    ("Editors", "Ctrl+O", "Open a file"),
    ("Editors", "Ctrl+S", "Save"),
    ("Editors", "Ctrl+Shift+S", "Save under a new name"),
    ("Editors", "Ctrl+W", "Close the current file"),
    ("Editors", "Ctrl+Z / Ctrl+Y", "Undo and redo"),
    ("Zip Viewer", "Ctrl+N", "Start a new archive"),
    ("Zip Viewer", "Ctrl+O", "Open an archive"),
    ("Swatchbin Editor", "Ctrl+O", "Open a texture"),
    ("Light Editor", "Arrows", "Nudge the selected lights; Page Up and Page Down for the height"),
    ("Light Editor", "Return", "End the strip that is being drawn"),
    ("Livery", "Ctrl+D", "Duplicate the selected layers"),
    ("Livery", "Ctrl+G", "Group the selected layers"),
    ("Livery", "Ctrl+A", "Select all layers of the side"),
    ("Livery", "Ctrl+C / Ctrl+X / Ctrl+V", "Copy, cut and paste layers"),
    ("Livery", "Arrows", "Nudge the selected layers; with Shift ten times as far"),
    ("Assistant", "Return", "Send the message"),
    ("Assistant", "Shift+Return", "Start a new line"),
];

macro_rules! doc {
    ($title:literal, $icon:expr, $file:literal) => {
        ($title, $icon, $file, include_str!(concat!("../assets/docs/", $file)))
    };
}

/// Title, icon, file name and text of every documentation page.
pub const DOCS: &[(&str, &str, &str, &str)] = &[
    doc!("Tutorial", icon::BOOK_OPEN, "tutorial.md"),
    doc!("Getting Started", icon::ROCKET_LAUNCH, "getting-started.md"),
    doc!("Errors FAQ", icon::WARNING, "errors-faq.md"),
    doc!("Notes for every mod", icon::NOTE_PENCIL, "mod-notes.md"),
    doc!("Projects", icon::BRIEFCASE, "projects.md"),
    doc!("Assistant", icon::CHAT_CIRCLE_DOTS, "assistant.md"),
    doc!("3D Viewer", icon::CUBE, "3d-viewer.md"),
    doc!("Light Editor", icon::LIGHTBULB_FILAMENT, "light-editor.md"),
    doc!("Livery", icon::PAINT_BRUSH_BROAD, "livery.md"),
    doc!("Carbin Editor", icon::STACK, "carbin-editor.md"),
    doc!("Modelbin Editor", icon::FILE_ARROW_UP, "modelbin-editor.md"),
    doc!("Wheel Maker", icon::TIRE, "wheel-maker.md"),
    doc!("Swatchbin Viewer", icon::IMAGE, "swatchbin-viewer.md"),
    doc!("Conversion Tool", icon::ARROWS_LEFT_RIGHT, "conversion-tool.md"),
    doc!("Zip Viewer", icon::FILE_ZIP, "create-zip.md"),
    doc!("Lights Editor", icon::LIGHTBULB, "lights-editor.md"),
    doc!("Manufacturer Colors", icon::PALETTE, "manufacturer-colors.md"),
    doc!("Physics Definition", icon::LIGHTNING, "physics-definition.md"),
    doc!("FXB Viewer", icon::CHART_BAR, "fxb-viewer.md"),
    doc!("BXML Editor", icon::FILE_CODE, "bxml-editor.md"),
    doc!("Forza Mod Tool", icon::WRENCH, "mod-tool.md"),
    doc!("More tools", icon::STACK_PLUS, "tools-more.md"),
    doc!("Car Scene XML", icon::FILE_TEXT, "car-scene-xml.md"),
    doc!("String Tables", icon::LIST_BULLETS, "stringtable.md"),
    doc!("File formats", icon::FILE_MAGNIFYING_GLASS, "formats.md"),
];

pub const CHANGELOG: &str = include_str!("../assets/docs/changelogs.md");

/// Id, name and files that identify the game folder.
pub const GAMES: &[(&str, &str, &[&str])] = &[
    ("FH2", "Forza Horizon 2 (Xbox One)", &["media"]),
    ("FH3", "Forza Horizon 3", &["forzahorizon3.exe", "forza_x64_release.exe", "media"]),
    ("FH4", "Forza Horizon 4", &["forzahorizon4.exe", "media"]),
    ("FH5", "Forza Horizon 5", &["forzahorizon5.exe", "media"]),
    ("FH6", "Forza Horizon 6", &["media"]),
    ("FM5", "Forza Motorsport 5", &["media"]),
    ("FM6", "Forza Motorsport 6 (Xbox One)", &["media"]),
    ("FM7", "Forza Motorsport 7", &["forzamotorsport7.exe", "media"]),
    ("FM2023", "Forza Motorsport (2023)", &["forza_gaming.desktop.x64_release_final.exe", "media"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_page_has_a_tool() {
        for entry in NAVIGATION.iter().chain(NAVIGATION_END) {
            match entry {
                Nav::Item(page) => assert!(!page.tool().title.is_empty()),
                Nav::Group { pages, .. } => pages.iter().for_each(|p| assert!(!p.tool().title.is_empty())),
            }
        }
        assert_eq!(search("texture dds")[0].page, Page::Swatchbin);
        assert!(search("no such tool").is_empty());
    }
}
