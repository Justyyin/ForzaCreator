//! Tools, texts and links, taken over from the Windows version.

use egui_phosphor::regular as icon;

/// The pages of the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Home,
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
    LampGlass,
    LicensePlate,
    PlateDesigner,
    PersonConverter,
    GraphicsFiles,
    DisplayLights,
    InteriorPaint,
    RimPaint,
    GtaViewer,
    GtaStudio,
    GtaAuto,
    GtaParts,
    GtaArchives,
    GtaVehicles,
    GtaCharacters,
    GtaMaker,
    GtaFiles,
    GtaScripts,
    GtaSwap,
    GtaMods,
    GtaSetup,
    SaViewer,
    SaStudio,
    SaArchives,
    SaTextures,
    SaConvert,
    SaHandling,
    SaMta,
    SaCharacters,
    SaMods,
    VViewer,
    VStudio,
    VFiles,
    VTextures,
    VMeta,
    VFiveM,
    VAuto,
    IvViewer,
    IvAuto,
    IvStudio,
    IvArchives,
    IvTextures,
    IvData,
    CarConverter,
    ModdingTools,
    AcViewer,
    AcStudio,
    AcMods,
    AcRally,
    AcEvo,
    EvoStudio,
    BeamViewer,
    BeamMods,
    BeamStudio,
    TruckViewer,
    TruckMods,
    TruckStudio,
    MinecraftViewer,
    MinecraftMods,
    MinecraftStudio,
    GmodViewer,
    GmodMods,
    GmodStudio,
    ArmaViewer,
    ArmaMods,
    ArmaStudio,
    DayzViewer,
    DayzMods,
    DayzStudio,
    CyberViewer,
    CyberMods,
    CyberStudio,
    ForzaMods,
    ForzaTuner,
    Telemetry,
    MenuCreator,
    ModMaker,
    MapMaker,
    SaMotion,
    GtaTuner,
    VTuner,
    IvTuner,
    SaTuner,
    AcTuner,
    BeamTuner,
    TruckTuner,
    MinecraftTuner,
    GmodTuner,
    ArmaTuner,
    DayzTuner,
    CyberTuner,
    Project,
    Assistant,
    Bake,
    Batch,
    Backups,
    /// Older settings may still name the guide that is no longer there.
    #[serde(alias = "FirstModGuide")]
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
    #[cfg_attr(not(test), allow(dead_code))]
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
    tool(Page::Home, "Home", icon::HOUSE, "Start page with recent files and all tools", "start recent", true),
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
    tool(Page::LampGlass, "Lamp Glass", icon::HEADLIGHTS, "Glass color of headlights, reverse lights and taillights", "glass lens tint smoke smoked color headlight taillight reverse brake lamp", true),
    tool(Page::PersonConverter, "Forza Characters", icon::USER_SWITCH, "Your own person as a driver or an outfit of Forza Horizon 6", "character converter driver outfit humanoid glb gltf mixamo unreal vrm skin person avatar figur fahrer", true),
    tool(Page::PlateDesigner, "Plate Designer", icon::TEXTBOX, "Your own license plate: texts, colors, borders and pressed letters", "number plate licence kennzeichen text font design europe usa japan emboss", true),
    tool(Page::GraphicsFiles, "Graphics Files", icon::GRAPHICS_CARD, "Libraries for upscaling and frame generation: see versions, change and put back", "dlss fsr xess upscaler frame generation library dll fps grafik", true),
    tool(Page::LicensePlate, "License Plate", icon::IDENTIFICATION_CARD, "Lights around the plate: color, number and arrangement", "number plate licence kennzeichen light led color frame", true),
    tool(Page::DisplayLights, "Display Lights", icon::GAUGE, "Colors of displays, engine speed and shift lights", "display screen rpm tach shift light gauge cluster steering wheel digital speedometer needle color", true),
    tool(Page::InteriorPaint, "Interior Paint", icon::PAINT_BUCKET, "The cabin changes color together with the hood", "interior hood bonnet paint leather seat color matte metallic alcantara follow link", true),
    tool(Page::RimPaint, "Rim Paint", icon::TIRE, "Any paint of the game for the rims of a car", "wheel rim felge paint color matte metallic chrome camouflage candy gold carbon two-tone", true),
    tool(Page::Livery, "Livery", icon::PAINT_BRUSH_BROAD, "Liveries and vinyl groups: open, draw and export them", "vinyl group livery paint logo design 3so c_group c_livery car sticker", true),
    tool(Page::StringTables, "String Tables", icon::FILE, "Text and names shown in game", "strings text names localization", true),
    tool(Page::GtaViewer, "GTA 6 3D Viewer", icon::CUBE, "The full 3D viewer for vehicles, characters and models of GTA VI", "gta vi 6 view model glb gltf scene light weather", true),
    tool(Page::GtaStudio, "GTA 6 Car Studio", icon::PAINT_BUCKET, "Paint any car, give it a livery and build a GTA VI mod from it", "gta vi 6 paint livery car studio color picture forza", true),
    tool(Page::GtaAuto, "Auto Car", icon::MAGIC_WAND, "Any car becomes a finished GTA VI mod with one press", "gta vi 6 convert forza fivem nfs car automatic one click", true),
    tool(Page::GtaParts, "Part Editor", icon::WRENCH, "Move, change, take off and replace parts and lamps of a GTA VI vehicle", "gta vi 6 parts body kit bumper spoiler lamp", true),
    tool(Page::GtaArchives, "Archive Browser", icon::ARCHIVE, "Every file of GTA VI, archive by archive", "gta vi 6 rpf archive extract convert files", true),
    tool(Page::GtaVehicles, "Vehicle Browser", icon::CAR, "All vehicles of GTA VI in 3D, with their paints", "gta vi 6 cars vehicles glb export paint", true),
    tool(Page::GtaMaker, "GTA 6 Clothes, Motion & Sounds", icon::T_SHIRT, "Other clothes and colors, new movements and new sounds for GTA VI", "gta vi 6 outfit clothes wardrobe animation dance walk sound engine recording kleidung", true),
    tool(Page::GtaCharacters, "Character Browser", icon::USER, "People and animals of GTA VI in 3D, with their outfits", "gta vi 6 ped character jason lucia outfit", true),
    tool(Page::GtaFiles, "File & Texture Editor", icon::FILE_CODE, "Data, text tables and textures of GTA VI", "gta vi 6 xml text table texture ztd edit", true),
    tool(Page::GtaScripts, "Scripts", icon::CODE, "Lua scripts for GTA VI mods", "gta vi 6 lua script", true),
    tool(Page::GtaSwap, "Model Swap", icon::SWAP, "Replace a file of GTA VI with another or an edited one", "gta vi 6 replace model blender swap", true),
    tool(Page::GtaMods, "Mod Manager", icon::PACKAGE, "Check, install, order and remove GTA VI mods", "gta vi 6 install uninstall mod loader", true),
    tool(Page::GtaSetup, "GTA 6 Setup", icon::FOLDER, "Folders of GTA VI, its mods and your projects", "gta vi 6 folder path game setup", true),
    tool(Page::SaViewer, "San Andreas 3D Viewer", icon::CUBE, "The full 3D viewer for models of San Andreas and MTA", "gta sa mta dff txd col view model scene light weather", true),
    tool(Page::SaStudio, "San Andreas Car Studio", icon::PAINT_BUCKET, "Paint, rims, cabin, glass, lamps, pictures and wheels of a car", "gta sa mta dff paint livery rims wheel interior glass lamp plate carbon chrome matte", true),
    tool(Page::SaCharacters, "San Andreas Characters", icon::USER, "Every person of the game in 3D, and new skins as a mod", "gta sa mta ped skin character peds.ide", true),
    tool(Page::SaMods, "San Andreas Mod Manager", icon::PACKAGE, "Check, install, order and remove mods of San Andreas and MTA", "gta sa mta install uninstall mod loader resource server", true),
    tool(Page::SaConvert, "Model Converter", icon::ARROWS_LEFT_RIGHT, "Any model becomes a .dff with textures and collision", "gta sa mta convert forza glb fbx obj dff txd col", true),
    tool(Page::SaArchives, "IMG Archives", icon::ARCHIVE, "Files of San Andreas: extract, replace, add and rebuild", "gta sa img gta3.img archive", true),
    tool(Page::SaTextures, "TXD Textures", icon::IMAGES, "Textures of San Andreas and MTA", "gta sa mta txd texture png", true),
    tool(Page::SaHandling, "Handling & Vehicles", icon::GAUGE, "handling.cfg, vehicles.ide and carcols.dat", "gta sa handling speed vehicles.ide carcols colors", true),
    tool(Page::SaMta, "MTA Resource", icon::PACKAGE, "Models, handling and Lua scripts for an MTA server", "mta multi theft auto resource meta.xml lua script server", true),
    tool(Page::VViewer, "GTA 5 3D Viewer", icon::CUBE, "The full 3D viewer for cars, objects and clothes of GTA V and FiveM", "gta v 5 fivem yft ydr ydd view model scene light weather", true),
    tool(Page::VStudio, "GTA 5 Car Studio", icon::PAINT_BUCKET, "Paint, rims, cabin, glass, lamps and pictures of a FiveM car", "gta v 5 fivem yft paint livery rims interior glass lamp carbon chrome matte", true),
    tool(Page::VFiles, "GTA V Files", icon::FOLDER_OPEN, "Files of mods, FiveM resources and open archives", "gta v 5 fivem rpf browser extract", true),
    tool(Page::VTextures, "YTD Textures", icon::IMAGES, "Look at, replace and export textures of GTA V", "gta v 5 fivem ytd texture livery png", true),
    tool(Page::VMeta, "Handling & Data", icon::GAUGE, "handling.meta, vehicles.meta, carcols.meta and others", "gta v 5 fivem handling speed vehicles carcols carvariations meta xml", true),
    tool(Page::VFiveM, "FiveM Resource", icon::PACKAGE, "Models, data files and Lua scripts for a FiveM server", "gta v 5 fivem resource fxmanifest lua script server stream", true),
    tool(Page::VAuto, "GTA 5 Auto Car", icon::MAGIC_WAND, "Any car becomes a finished FiveM resource with one press", "gta v 5 fivem convert forza car automatic one click repair", true),
    tool(Page::IvViewer, "GTA 4 3D Viewer", icon::CUBE, "The full 3D viewer for cars, people and objects of GTA IV", "gta iv 4 wft wdr wdd view model scene light weather", true),
    tool(Page::IvAuto, "GTA 4 Auto Car", icon::MAGIC_WAND, "Any car becomes a mod for GTA IV on the PC with one press", "gta iv 4 convert forza car automatic one click", true),
    tool(Page::IvStudio, "GTA 4 Car Studio", icon::PAINT_BUCKET, "Paint, rims, cabin, glass, lamps and pictures of a car", "gta iv 4 wft paint livery rims interior glass lamp carbon chrome matte", true),
    tool(Page::IvArchives, "GTA 4 Archives", icon::ARCHIVE, "Open archives of GTA IV: extract, replace, add and rebuild", "gta iv 4 img vehicles.img archive", true),
    tool(Page::IvTextures, "WTD Textures", icon::IMAGES, "Look at, replace and export textures of GTA IV", "gta iv 4 wtd texture livery png", true),
    tool(Page::IvData, "GTA 4 Handling & Data", icon::GAUGE, "handling.dat, vehicles.ide and carcols.dat", "gta iv 4 handling speed vehicles colors ide dat", true),
    tool(Page::CarConverter, "Forza Car Converter", icon::ARROWS_LEFT_RIGHT, "Car mods of Forza Horizon for every other game", "convert forza car gta assetto beamng truck minecraft gmod arma dayz cyberpunk", true),
    tool(Page::ModdingTools, "Modding Tools", icon::TOOLBOX, "The known tools for every game, and what is built in here", "program external modeling archive sound", true),
    tool(Page::AcViewer, "Assetto Corsa 3D Viewer", icon::CUBE, "The full 3D viewer for cars and tracks of Assetto Corsa", "ac kn5 view model scene light weather", true),
    tool(Page::AcStudio, "Assetto Corsa Car Studio", icon::PAINT_BUCKET, "Paint, rims, cabin, glass, lamps and pictures of a car", "ac kn5 paint livery rims interior glass lamp carbon chrome matte", true),
    tool(Page::AcMods, "Assetto Corsa Mods", icon::FLAG_CHECKERED, "Cars, skins, apps and weathers for Assetto Corsa", "ac kn5 convert skin physics ini app python", true),
    tool(Page::AcRally, "Assetto Corsa Rally", icon::MOUNTAINS, "Liveries for Assetto Corsa Rally", "acr rally livery skin dds", true),
    tool(Page::AcEvo, "Assetto Corsa EVO", icon::LIGHTNING, "Packages and cars for Assetto Corsa EVO", "ace evo kspkg package convert", true),
    tool(Page::EvoStudio, "AC EVO Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels, lights, physics and sound of a car for Assetto Corsa EVO", "ace evo livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::BeamViewer, "BeamNG.drive 3D Viewer", icon::CUBE, "The full 3D viewer for models of BeamNG.drive", "beamng dae collada view model scene light weather", true),
    tool(Page::BeamMods, "BeamNG Mods", icon::CAR_PROFILE, "Cars, skins, scripts and screen apps for BeamNG.drive", "beamng jbeam dae convert skin lua", true),
    tool(Page::BeamStudio, "BeamNG Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels, lights, physics and sound of a car for BeamNG.drive", "beamng jbeam livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::TruckViewer, "ETS 2 & ATS 3D Viewer", icon::CUBE, "The full 3D viewer for models of ETS 2 & ATS", "euro truck american ets2 ats scs pim view model scene light weather", true),
    tool(Page::TruckMods, "Truck Mods", icon::TRUCK, "Paint jobs, engines, gearboxes and models for the truck simulators", "euro truck simulator american ets2 ats scs sii paint job engine", true),
    tool(Page::TruckStudio, "Truck Car Studio", icon::PAINT_BUCKET, "Livery, paint and wheels of a car as a model for ETS 2 & ATS", "euro truck american ets2 ats scs livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::MinecraftViewer, "Minecraft 3D Viewer", icon::CUBE, "The full 3D viewer for models of Minecraft", "bedrock geometry entity view model scene light weather", true),
    tool(Page::MinecraftMods, "Minecraft Mods", icon::CUBE, "Data packs, resource packs and add-ons for Java and Bedrock", "java bedrock datapack resourcepack addon mcaddon", true),
    tool(Page::MinecraftStudio, "Minecraft Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels, speed and sound of a car for Minecraft", "bedrock addon livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::GmodViewer, "Garry's Mod 3D Viewer", icon::CUBE, "The full 3D viewer for models of Garry's Mod", "gmod source smd view model scene light weather", true),
    tool(Page::GmodMods, "Garry's Mod Addons", icon::WRENCH, "Cars, weapons, objects and scripts for Garry's Mod", "gmod gma lua addon workshop vtf vmt", true),
    tool(Page::GmodStudio, "Garry's Mod Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels, lights, physics and sound of a car for Garry's Mod", "gmod source livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::ArmaViewer, "Arma 3 3D Viewer", icon::CUBE, "The full 3D viewer for models of Arma 3", "bohemia p3d mlod view model scene light weather", true),
    tool(Page::ArmaMods, "Arma 3 Mods", icon::CROSSHAIR, "Cars, looks and scripts for Arma 3", "p3d paa pbo config sqf bohemia", true),
    tool(Page::ArmaStudio, "Arma 3 Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels, lights, physics and sound of a car for Arma 3", "p3d bohemia livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::DayzViewer, "DayZ 3D Viewer", icon::CUBE, "The full 3D viewer for models of DayZ", "bohemia p3d mlod view model scene light weather", true),
    tool(Page::DayzMods, "DayZ Mods", icon::FIRST_AID_KIT, "Looks, objects and scripts for DayZ", "p3d paa pbo config bohemia server", true),
    tool(Page::DayzStudio, "DayZ Car Studio", icon::PAINT_BUCKET, "Livery, paint and wheels of a car as an object for DayZ", "p3d bohemia livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::CyberViewer, "Cyberpunk 2077 3D Viewer", icon::CUBE, "The full 3D viewer for models of Cyberpunk 2077", "glb view model scene light weather", true),
    tool(Page::CyberMods, "Cyberpunk Mods", icon::ROBOT, "Tweaks, scripts, console mods and cars for Cyberpunk 2077", "redscript cet lua redmod archive", true),
    tool(Page::CyberStudio, "Cyberpunk Car Studio", icon::PAINT_BUCKET, "Livery, paint, wheels and driving of a car for Cyberpunk 2077", "redmod tweak livery paint rims neon headlight handling damage engine sound", true),
    tool(Page::ForzaTuner, "Forza Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect rain snow drops backfire smoke camera fov intro menu sound whine turbo", true),
    tool(Page::GtaTuner, "GTA 6 Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::VTuner, "GTA 5 Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::IvTuner, "GTA 4 Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::SaTuner, "San Andreas Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect timecyc weather light rain mta", true),
    tool(Page::AcTuner, "Assetto Corsa Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::BeamTuner, "BeamNG Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::TruckTuner, "ETS 2 and ATS Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::MinecraftTuner, "Minecraft Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::GmodTuner, "Garry's Mod Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::ArmaTuner, "Arma 3 Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::DayzTuner, "DayZ Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect loot economy types events weather server", true),
    tool(Page::CyberTuner, "Cyberpunk Game Tuner", icon::SLIDERS_HORIZONTAL, "Effects, weather, cameras, menus, intro and sounds of the game, with sliders", "tuner slider weather rain snow light fog fov pov camera menu intro skip sound volume mute hud icons auto detect ", true),
    tool(Page::Telemetry, "Telemetry & Setup", icon::GAUGE, "Live data of your drive, recordings with advice, and a setup calculator", "data out udp speed rpm tire temperature g force lap tuning setup springs gears differential calculator", true),
    tool(Page::MenuCreator, "Menu Creator", icon::LAYOUT, "Own start menu, menu while playing and loading screen for many games", "menu start pause loading screen intro icons transparent colors layout fivem mta gmod minecraft arma beamng hud", true),
    tool(Page::ModMaker, "Mod Maker", icon::MAGIC_WAND, "Weapons, clothes, people, missions, radio, loot and more from a form, for twelve games", "weapon clothes tattoo ped emote animation siren radar sound traffic loot enchantment dimension boss radio freight server mission faction music messages gamemode npc fivem mta san andreas gta minecraft gmod arma dayz cyberpunk beamng ets ats assetto waffen kleidung", true),
    tool(Page::MapMaker, "Map Maker", icon::MAP_TRIFOLD, "Place objects from above and save the map for seven games", "map maps objects ymap ipl map editor fivem mta san andreas gmod arma dayz minecraft karte karten stunt", true),
    tool(Page::SaMotion, "San Andreas Animations", icon::PERSON_SIMPLE_RUN, "Open, change and make animations for San Andreas and MTA", "ifp animation ped dance walk emote glb fbx mixamo convert", true),
    tool(Page::ForzaMods, "Forza Mods", icon::TOOLBOX, "Every kind of Forza mod step by step, and what a finished mod changes", "forza horizon motorsport mod make create guide compare original files check notes", true),
    tool(Page::Project, "Projects", icon::BRIEFCASE, "A whole mod in one file, built at the press of a button", "project mod build package fcproject workspace", true),
    tool(Page::Assistant, "Assistant", icon::CHAT_CIRCLE_DOTS, "Chat with Claude, Codex or Gemini, give them tasks and keep notes in Obsidian", "ai chat claude codex gemini obsidian vault notes task agent", true),
    tool(Page::Bake, "Texture Baker", icon::CUBE_FOCUS, "Normal map and shadows from a finer model", "bake normal map ao ambient occlusion high poly low poly", true),
    tool(Page::Batch, "Batch Tool", icon::STACK_PLUS, "Convert many textures or models at once", "batch many textures models convert png dds swatchbin glb fbx", true),
    tool(Page::Backups, "Backups", icon::CLOCK_COUNTER_CLOCKWISE, "See and restore the copies of changed files", "backup restore undo original recover", true),
    tool(Page::Setup, "Game Setup", icon::FOLDER, "Tell the app where your Forza games are installed", "game folder path install setup", true),
    tool(Page::Settings, "Settings", icon::GEAR, "Appearance, behaviour and game folders", "settings options theme", true),
    tool(Page::Tutorials, "Help", icon::BOOK_OPEN, "How every tool works, and the Errors FAQ with every error and its fix", "docs documentation help manual errors faq warning failed problem", true),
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
        Some("zip") => &[Page::Viewer, Page::Neon, Page::LampGlass, Page::LicensePlate, Page::DisplayLights, Page::InteriorPaint, Page::RimPaint, Page::Zip, Page::ModValidator, Page::Swatchbin, Page::Carbin, Page::Lights, Page::Bxml, Page::StringTables, Page::WheelMaker, Page::CarConverter, Page::ForzaMods],
        Some("modelbin") => &[Page::Viewer, Page::ModelbinEditor, Page::Conversion, Page::ModValidator, Page::Physics, Page::WheelMaker],
        Some("plate") => &[Page::PlateDesigner],
        Some("fcproject") => &[Page::Project],
        Some("png" | "jpg" | "jpeg" | "tga" | "bmp" | "webp") => &[Page::Batch, Page::Project],
        Some("yft" | "ydr" | "ydd") => &[Page::VStudio, Page::VViewer, Page::VTextures, Page::VFiveM, Page::VAuto, Page::SaConvert],
        Some("wft" | "wdr" | "wdd") => &[Page::IvStudio, Page::IvViewer, Page::IvTextures, Page::IvAuto, Page::SaConvert],
        Some("wtd") => &[Page::IvTextures],
        Some("dae") => &[Page::BeamViewer],
        Some("pim") => &[Page::TruckViewer],
        Some("p3d") => &[Page::ArmaViewer, Page::DayzViewer],
        Some("smd") => &[Page::GmodViewer],
        Some("json") => &[Page::MinecraftViewer],
        Some("kn5") => &[Page::AcStudio, Page::AcViewer, Page::AcMods],
        Some("kspkg") => &[Page::AcEvo],
        Some("gma") => &[Page::GmodMods],
        Some("pbo") => &[Page::ArmaMods, Page::DayzMods],
        Some("scs") => &[Page::TruckMods],
        Some("mcaddon" | "mcpack") => &[Page::MinecraftMods],
        Some("ytd") => &[Page::VTextures, Page::VFiveM],
        Some("rpf") => &[Page::VFiles],
        Some("meta") => &[Page::VMeta, Page::VFiveM],
        Some("dff") => &[Page::SaStudio, Page::SaViewer, Page::SaMta, Page::SaConvert],
        Some("col") => &[Page::SaViewer, Page::SaMta],
        Some("ifp") => &[Page::SaMotion],
        Some("ipl" | "map") => &[Page::MapMaker],
        Some("txd") => &[Page::SaTextures, Page::SaMta],
        Some("img") => &[Page::SaArchives, Page::IvArchives],
        Some("cfg" | "ide") => &[Page::SaHandling, Page::IvData],
        Some("dat") => &[Page::IvData, Page::SaHandling],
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
pub const EXTENSIONS: &[&str] = &["zip", "minizip", "modelbin", "swatchbin", "dds", "bxml", "xml", "avpins", "str", "carbin", "bin", "fbx", "obj", "glb", "gltf", "materialbin", "fxb", "slt", "sqlite", "db", "3so", "fcproject", "png", "jpg", "jpeg", "tga", "bmp", "webp", "dff", "col", "txd", "img", "cfg", "ide", "yft", "ydr", "ydd", "ytd", "rpf", "meta", "wft", "wdr", "wdd", "wtd", "dat", "kn5", "dae", "pim", "p3d", "smd", "kspkg", "gma", "pbo", "scs", "mcaddon", "mcpack", "ifp", "ipl", "map"];

pub enum Nav {
    /// Heading; what follows belongs to it until the next one
    Section(&'static str),
    Item(Page),
    Group { title: &'static str, icon: &'static str, hint: &'static str, pages: &'static [Page] },
}

/// Sections that are folded until the user opens them
pub const FOLDED: &[&str] = &["More games"];

/// Name of a page inside a group of the menu, where the game stands above it already
pub fn short_title(group: &str, page: Page) -> &'static str {
    let title = page.tool().title;
    let own = match title.strip_prefix(group).filter(|t| t.starts_with(' ')).map(str::trim_start).filter(|t| !t.is_empty()) {
        Some(rest) => rest,
        None => title,
    };
    let ends = ["3D Viewer", "Car Studio", "Game Tuner", "Characters", "Animations", "Character Browser", "Mod Manager", " Mods"];
    if page == Page::EvoStudio { "EVO Car Studio" } else { ends.iter().find(|e| own.ends_with(*e)).map_or(own, |e| e.trim_start()) }
}

pub const NAVIGATION: &[Nav] = &[
    Nav::Item(Page::Home),
    Nav::Item(Page::Project),
    Nav::Item(Page::Assistant),
    Nav::Section("Forza"),
    Nav::Item(Page::ForzaMods),
    Nav::Item(Page::ForzaTuner),
    Nav::Item(Page::PersonConverter),
    Nav::Item(Page::Telemetry),
    Nav::Item(Page::Viewer),
    Nav::Group {
        title: "Lights & Paint",
        icon: icon::LIGHTBULB_FILAMENT,
        hint: "Lamps, displays, license plate, cabin and rims of a car",
        pages: &[Page::Neon, Page::LampGlass, Page::LicensePlate, Page::PlateDesigner, Page::DisplayLights, Page::InteriorPaint, Page::RimPaint],
    },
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
        title: "Database & Saves",
        icon: icon::WRENCH,
        hint: "The car database, saves and animations",
        pages: &[Page::DbCars, Page::DbBrowser, Page::DbMerge, Page::DbSave, Page::AnimationSwap],
    },
    Nav::Group {
        title: "XML & Texts",
        icon: icon::FILE_CODE,
        hint: "Binary XML, car scenes and the texts of the game",
        pages: &[Page::Bxml, Page::CarSceneXml, Page::StringTables],
    },
    Nav::Section("Grand Theft Auto"),
    Nav::Group {
        title: "GTA 6",
        icon: icon::TREE_PALM,
        hint: "Look at, edit and build mods for GTA VI",
        pages: &[
            Page::GtaViewer,
            Page::GtaStudio,
            Page::GtaAuto,
            Page::GtaParts,
            Page::GtaArchives,
            Page::GtaVehicles,
            Page::GtaCharacters,
            Page::GtaMaker,
            Page::GtaFiles,
            Page::GtaScripts, Page::GtaTuner,
            Page::GtaSwap,
            Page::GtaMods,
            Page::GtaSetup,
        ],
    },
    Nav::Group {
        title: "GTA 5",
        icon: icon::CITY,
        hint: "Cars, clothes, textures, handling and FiveM resources",
        pages: &[Page::VViewer, Page::VAuto, Page::VStudio, Page::VFiles, Page::VTextures, Page::VMeta, Page::VFiveM, Page::VTuner],
    },
    Nav::Group {
        title: "GTA 4",
        icon: icon::BRIDGE,
        hint: "Cars, textures, archives and handling of the PC version",
        pages: &[Page::IvViewer, Page::IvAuto, Page::IvStudio, Page::IvArchives, Page::IvTextures, Page::IvData, Page::IvTuner],
    },
    Nav::Group {
        title: "GTA San Andreas & MTA",
        icon: icon::ROAD_HORIZON,
        hint: "Cars, models, textures, archives and MTA resources",
        pages: &[Page::SaViewer, Page::SaStudio, Page::SaConvert, Page::SaArchives, Page::SaTextures, Page::SaHandling, Page::SaTuner, Page::SaCharacters, Page::SaMotion, Page::SaMta, Page::SaMods],
    },
    Nav::Section("More games"),
    Nav::Group {
        title: "Assetto Corsa",
        icon: icon::FLAG_CHECKERED,
        hint: "Assetto Corsa, Rally and EVO",
        pages: &[Page::AcViewer, Page::AcStudio, Page::AcMods, Page::AcTuner, Page::AcRally, Page::EvoStudio, Page::AcEvo],
    },
    Nav::Group { title: "BeamNG.drive", icon: icon::CAR_PROFILE, hint: "Models, JBeam cars, skins and scripts", pages: &[Page::BeamViewer, Page::BeamStudio, Page::BeamMods, Page::BeamTuner] },
    Nav::Group { title: "ETS 2 & ATS", icon: icon::TRUCK, hint: "Paint jobs, engines and models", pages: &[Page::TruckViewer, Page::TruckStudio, Page::TruckMods, Page::TruckTuner] },
    Nav::Group { title: "Minecraft", icon: icon::CUBE, hint: "Packs and add-ons for Java and Bedrock", pages: &[Page::MinecraftViewer, Page::MinecraftStudio, Page::MinecraftMods, Page::MinecraftTuner] },
    Nav::Group { title: "Garry's Mod", icon: icon::WRENCH, hint: "Cars, weapons, objects and scripts", pages: &[Page::GmodViewer, Page::GmodStudio, Page::GmodMods, Page::GmodTuner] },
    Nav::Group { title: "Arma 3", icon: icon::CROSSHAIR, hint: "Cars, looks and scripts", pages: &[Page::ArmaViewer, Page::ArmaStudio, Page::ArmaMods, Page::ArmaTuner] },
    Nav::Group { title: "DayZ", icon: icon::FIRST_AID_KIT, hint: "Looks, objects and scripts", pages: &[Page::DayzViewer, Page::DayzStudio, Page::DayzMods, Page::DayzTuner] },
    Nav::Group { title: "Cyberpunk 2077", icon: icon::ROBOT, hint: "Tweaks, scripts and cars", pages: &[Page::CyberViewer, Page::CyberStudio, Page::CyberMods, Page::CyberTuner] },
    Nav::Section("For all games"),
    Nav::Item(Page::ModMaker),
    Nav::Item(Page::MapMaker),
    Nav::Item(Page::MenuCreator),
    Nav::Item(Page::GraphicsFiles),
    Nav::Item(Page::CarConverter),
    Nav::Item(Page::ModdingTools),
    Nav::Item(Page::Update),
];

/// The 3D viewer in the menus of the other games
pub const OTHER_VIEWERS: &[Page] = &[Page::GtaViewer, Page::VViewer, Page::IvViewer, Page::SaViewer, Page::AcViewer, Page::BeamViewer, Page::TruckViewer, Page::MinecraftViewer, Page::GmodViewer, Page::ArmaViewer, Page::DayzViewer, Page::CyberViewer];

/// What the open dialog of a viewer offers
pub fn viewer_files(page: Page) -> &'static [&'static str] {
    match page {
        Page::Viewer => &["zip", "modelbin", "fbx", "obj", "glb", "gltf", "clipd", "skeld", "gr2", "gsf"],
        Page::VViewer => &["yft", "ydr", "ydd", "glb", "gltf", "fbx", "obj"],
        Page::IvViewer => &["wft", "wdr", "wdd", "glb", "gltf", "fbx", "obj"],
        Page::AcViewer => &["kn5", "glb", "gltf", "fbx", "obj"],
        Page::BeamViewer => &["dae", "glb", "gltf", "fbx", "obj"],
        Page::TruckViewer => &["pim", "glb", "gltf", "fbx", "obj"],
        Page::MinecraftViewer => &["json", "glb", "gltf", "fbx", "obj"],
        Page::GmodViewer => &["smd", "glb", "gltf", "fbx", "obj"],
        Page::ArmaViewer => &["p3d", "glb", "gltf", "fbx", "obj"],
        Page::DayzViewer => &["p3d", "glb", "gltf", "fbx", "obj"],
        Page::SaViewer => &["dff", "col", "glb", "gltf", "fbx", "obj"],
        _ => &["glb", "gltf", "fbx", "obj"],
    }
}

/// Pages that are opened from the settings
pub const IN_SETTINGS: &[Page] = &[Page::Tutorials, Page::Support];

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
pub const GITHUB: &str = "https://github.com/Justyyin/Torqsmith";
pub const DMCA: &str = "https://docs.github.com/en/site-policy/content-removal-policies/dmca-takedown-policy";

pub const LICENSES: &str = concat!(include_str!("../assets/third-party.txt"), "\n\n", include_str!("../../../LICENSE"));

pub const COPYRIGHT: &str = "Every fix and every new feature of Torqsmith is protected by copyright. Code from this project has been used by others without giving credit. Torqsmith is open source: most of it under the MIT License, the finished app with its Livery page under the AGPL-3.0. Both require every copy and every reuse of the code to keep the copyright notices and credits. If you want to use code from it, contact me first at info@justyin-dev.de. Any use without credits receives a DMCA takedown.";

pub const ABOUT: [&str; 3] = [
    "This is Torqsmith, a purely open source community project. I am Justyn, the developer. I work in computer science and build this tool privately in my free time.",
    "This program is in no way meant to compete with other Forza tools, and it is never meant to be anything better.",
    "Torqsmith is free and always will be. If anyone asks you to pay for it, it is not from me.",
];

pub const LEGAL: [(&str, &str); 5] = [
    ("No affiliation", "This tool is an open source, unofficial fan project. I am not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios, Microsoft, Apple, Sony or any similar company or organization. None of them support, sponsor or endorse this tool."),
    ("Trademarks", "Forza, Forza Horizon, Xbox, Windows, Apple, iOS, PlayStation and all other names, trademarks and logos mentioned belong to their respective owners. They are used here for description only."),
    ("Guides and third-party tools", "The guides and links in this tool describe how users can make changes to their own devices and game installations. Tools and downloads come from third parties, for example TraceX, FH6 Offline Patcher, Forza Mod Tool, palera1n, Dopamine and AnyPS5. I have no control over their content, do not review them exhaustively and take no responsibility for their use."),
    ("Use at your own risk", "Everything is done at your own risk. Mods, patches and jailbreaks can violate terms of service and may lead to bans, data loss or damage to devices. I am not liable for damage, bans or losses resulting from their use, and I give no guarantee of accuracy or timeliness."),
    ("Contact", "For questions or notices, you can reach me by email at info@justyin-dev.de or on Discord as jsyxn."),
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
    doc!("Lamps, displays and paints", icon::PALETTE, "car-colors.md"),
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
    doc!("Car studios for other games", icon::PAINT_BUCKET, "car-studio.md"),
    doc!("Auto Car and Car Converter", icon::MAGIC_WAND, "car-converter.md"),
    doc!("GTA 6", icon::TREE_PALM, "gta6.md"),
    doc!("GTA 5 and FiveM", icon::CITY, "gta5.md"),
    doc!("GTA 4", icon::BRIDGE, "gta4.md"),
    doc!("GTA San Andreas and MTA", icon::ROAD_HORIZON, "gta-sa.md"),
    doc!("Assetto Corsa", icon::FLAG_CHECKERED, "assetto-corsa.md"),
    doc!("More games", icon::GAME_CONTROLLER, "more-games.md"),
    doc!("Game Tuner", icon::SLIDERS_HORIZONTAL, "game-tuner.md"),
    doc!("Menu Creator", icon::LIST, "menu-creator.md"),
    doc!("Mod Maker", icon::MAGIC_WAND, "mod-maker.md"),
    doc!("Map Maker", icon::MAP_TRIFOLD, "map-maker.md"),
    doc!("San Andreas Animations", icon::PERSON_SIMPLE_RUN, "sa-animations.md"),
    doc!("Plate Designer", icon::TEXTBOX, "plate-designer.md"),
    doc!("Character Converter", icon::USER_SWITCH, "character-converter.md"),
    doc!("Telemetry and setup", icon::GAUGE, "telemetry.md"),
    doc!("Graphics Files", icon::GRAPHICS_CARD, "graphics-files.md"),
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
        for entry in NAVIGATION {
            match entry {
                Nav::Section(title) => assert!(!title.is_empty()),
                Nav::Item(page) => assert!(!page.tool().title.is_empty()),
                Nav::Group { title, pages, .. } => {
                    let names: std::collections::HashSet<_> = pages.iter().map(|p| short_title(title, *p)).collect();
                    assert!(names.len() == pages.len() && !names.contains(""), "{title}: {names:?}");
                }
            }
        }
        assert!(FOLDED.iter().all(|f| NAVIGATION.iter().any(|n| matches!(n, Nav::Section(s) if s == f))));
        assert_eq!([short_title("GTA 5", Page::VViewer), short_title("Assetto Corsa", Page::AcRally)], ["3D Viewer", "Rally"]);
        assert!(IN_SETTINGS.iter().all(|p| p.tool().ready));
        assert_eq!(search("texture dds")[0].page, Page::Swatchbin);
        assert!(search("no such tool").is_empty());
    }
}
