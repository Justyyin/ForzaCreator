//! Own menus for games: one design, written as a start menu, a menu while playing and a loading screen in the form each
//! game understands. Everything that is written here was made for this app.

use crate::{Result, err, texture::Image};

/// What an entry of the menu does
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Resume,
    /// Opens the map or the pause menu of the game
    Game,
    Weather,
    Time,
    Fov,
    Rain,
    Snow,
    Traffic,
    Repair,
    Flip,
    Hud,
    Website,
    Quit,
}

pub const ACTS: [(Act, &str, &str); 13] = [
    (Act::Resume, "Resume", "Closes the menu"),
    (Act::Game, "Settings", "Opens the menu of the game itself"),
    (Act::Weather, "Weather", "Goes through the weathers"),
    (Act::Time, "Time of day", "An hour further with every press"),
    (Act::Fov, "Field of view", "Wider or narrower"),
    (Act::Rain, "Rain", "More or less rain"),
    (Act::Snow, "Snow", "More or less snow on the ground"),
    (Act::Traffic, "Traffic", "More or fewer cars and people"),
    (Act::Repair, "Repair the car", "As good as new"),
    (Act::Flip, "Flip the car", "Back on its wheels"),
    (Act::Hud, "Display on or off", "Hides map and speed"),
    (Act::Website, "Website", "Shows your address"),
    (Act::Quit, "Quit", "Leaves the server or the game"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Left,
    Center,
    Right,
    Bottom,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub text: String,
    pub icon: String,
    pub act: Act,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Design {
    pub title: String,
    pub subtitle: String,
    pub website: String,
    pub entries: Vec<Entry>,
    pub place: Place,
    /// Surface, main color and letters
    pub surface: [u8; 3],
    pub accent: [u8; 3],
    pub letters: [u8; 3],
    /// 0 is glass, 1 is solid
    pub solid: f32,
    /// How dark the game behind gets
    pub dim: f32,
    pub blur: bool,
    pub round: f32,
    /// Share of the width of the screen
    pub width: f32,
    /// Height of an entry on a screen with 1080 lines
    pub row: f32,
    pub size: f32,
    pub capitals: bool,
    /// Seconds the menu takes to come in
    pub speed: f32,
    /// Key that opens it
    pub key: String,
}

impl Default for Design {
    fn default() -> Self {
        let e = |text: &str, icon: &str, act| Entry { text: text.into(), icon: icon.into(), act };
        Self {
            title: "MY GAME".into(),
            subtitle: "Welcome back".into(),
            website: String::new(),
            entries: vec![e("Resume", "▶", Act::Resume), e("Weather", "☂", Act::Weather), e("Time of day", "☀", Act::Time), e("Field of view", "◎", Act::Fov), e("Settings", "⚙", Act::Game), e("Quit", "✕", Act::Quit)],
            place: Place::Left,
            surface: [18, 18, 20],
            accent: [225, 225, 232],
            letters: [245, 245, 247],
            solid: 0.55,
            dim: 0.25,
            blur: true,
            round: 14.0,
            width: 0.24,
            row: 54.0,
            size: 20.0,
            capitals: false,
            speed: 0.2,
            key: "F5".into(),
        }
    }
}

/// Ready looks: name, and what is different
pub fn looks() -> [(&'static str, Design); 6] {
    let d = Design::default;
    [
        ("Glass", d()),
        ("Clear", Design { solid: 0.0, dim: 0.0, blur: false, round: 0.0, ..d() }),
        ("Night", Design { solid: 0.92, surface: [10, 10, 12], accent: [120, 120, 130], place: Place::Center, width: 0.3, ..d() }),
        ("Race", Design { solid: 0.8, surface: [20, 20, 22], accent: [230, 60, 40], round: 2.0, capitals: true, size: 22.0, place: Place::Bottom, width: 0.9, ..d() }),
        ("Paper", Design { solid: 0.95, surface: [240, 240, 242], accent: [40, 90, 200], letters: [24, 24, 28], ..d() }),
        ("Small", Design { width: 0.16, row: 38.0, size: 15.0, place: Place::Right, ..d() }),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum For {
    FiveM,
    Mta,
    Gmod,
    Minecraft,
    Beam,
    Arma,
    GtaVi,
}

pub const TARGETS: [(For, &str, &str); 7] = [
    (For::FiveM, "GTA 5 with FiveM", "Menu while playing, loading screen, and the colors of the pause menu"),
    (For::GtaVi, "GTA 6", "A menu with keys as a script for GTA 6, Scripts"),
    (For::Mta, "MTA San Andreas", "Menu while playing and a start screen"),
    (For::Gmod, "Garry's Mod", "Menu while playing and a picture for the start menu"),
    (For::Minecraft, "Minecraft Java", "Start menu, buttons, see-through menus and texts as a resource pack"),
    (For::Beam, "BeamNG.drive", "A window of its own for the display"),
    (For::Arma, "Arma 3", "A dialog for a mission or an addon, and the tile in the main menu"),
];

/// Which entries work in a game
pub fn can(target: For, act: Act) -> bool {
    use Act::*;
    match target {
        For::FiveM => true,
        For::GtaVi => !matches!(act, Game | Rain | Snow | Fov | Hud | Quit | Website),
        For::Mta => !matches!(act, Game | Snow | Traffic | Quit),
        For::Gmod => matches!(act, Resume | Game | Fov | Hud | Website | Quit),
        For::Minecraft => false,
        For::Beam => matches!(act, Resume | Time | Repair | Flip | Traffic),
        For::Arma => matches!(act, Resume | Weather | Time | Rain | Repair | Flip | Hud | Website | Quit),
    }
}

/// Text for the inside of quotes in Lua, JavaScript and JSON
fn quoted(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"")
}

fn html(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn name_of(act: Act) -> &'static str {
    match act {
        Act::Resume => "resume",
        Act::Game => "game",
        Act::Weather => "weather",
        Act::Time => "time",
        Act::Fov => "fov",
        Act::Rain => "rain",
        Act::Snow => "snow",
        Act::Traffic => "traffic",
        Act::Repair => "repair",
        Act::Flip => "flip",
        Act::Hud => "hud",
        Act::Website => "website",
        Act::Quit => "quit",
    }
}

impl Design {
    pub fn check(&self) -> Result<()> {
        if self.entries.is_empty() || self.entries.len() > 24 {
            return err("A menu has 1 to 24 entries");
        }
        if self.key.is_empty() || !self.key.chars().all(|c| c.is_ascii_alphanumeric()) {
            return err("The key is one letter, a number, or F1 to F12");
        }
        Ok(())
    }

    fn style(&self) -> String {
        let c = |c: [u8; 3], a: f32| format!("rgba({}, {}, {}, {a:.2})", c[0], c[1], c[2]);
        let (at, list) = match self.place {
            Place::Left => ("left: 4vw; top: 50%; transform: translateY(-50%);", "column"),
            Place::Center => ("left: 50%; top: 50%; transform: translate(-50%, -50%);", "column"),
            Place::Right => ("right: 4vw; top: 50%; transform: translateY(-50%);", "column"),
            Place::Bottom => ("left: 50%; bottom: 5vh; transform: translateX(-50%);", "row"),
        };
        format!(
            "* {{ box-sizing: border-box; margin: 0; }}
body {{ height: 100vh; overflow: hidden; background: transparent; font-family: \"Segoe UI\", Inter, system-ui, sans-serif; color: {letters}; }}
#shade {{ position: fixed; inset: 0; background: rgba(0, 0, 0, {dim:.2}); transition: opacity {speed:.2}s; }}
#menu {{ position: fixed; {at} width: {width:.1}vw; padding: 2.2vh 1.4vw; border-radius: {round:.0}px; background: {surface}; {blur}transition: opacity {speed:.2}s; }}
.hidden {{ opacity: 0; pointer-events: none; }}
h1 {{ font-size: {head:.2}vh; letter-spacing: 0.02em; }}
p {{ opacity: 0.7; font-size: {small:.2}vh; margin-bottom: 1.6vh; }}
ul {{ list-style: none; padding: 0; display: flex; flex-direction: {list}; gap: 0.5vh; }}
li {{ flex: 1; height: {row:.2}vh; display: flex; align-items: center; gap: 0.9vw; padding: 0 1vw; border-radius: {inner:.0}px; font-size: {size:.2}vh; {capitals}cursor: pointer; transition: background 0.12s; }}
li.on, li:hover {{ background: {accent}; color: {on}; }}
li .icon {{ width: 1.6em; text-align: center; }}
li .value {{ margin-left: auto; opacity: 0.75; }}
",
            letters = c(self.letters, 1.0),
            dim = self.dim,
            speed = self.speed,
            width = self.width * 100.0,
            round = self.round,
            inner = (self.round * 0.6).max(0.0),
            surface = c(self.surface, self.solid),
            blur = if self.blur { "backdrop-filter: blur(18px); " } else { "" },
            head = self.size * 1.7 / 10.8,
            small = self.size * 0.75 / 10.8,
            row = self.row / 10.8,
            size = self.size / 10.8,
            capitals = if self.capitals { "text-transform: uppercase; " } else { "" },
            accent = c(self.accent, 0.95),
            on = c(self.on_accent(), 1.0),
        )
    }

    /// Letters that can be read on the main color
    pub fn on_accent(&self) -> [u8; 3] {
        let [r, g, b] = self.accent.map(f32::from);
        if r * 0.3 + g * 0.59 + b * 0.11 > 140.0 { [16, 16, 18] } else { [250, 250, 252] }
    }

    fn page(&self, target: For) -> String {
        let list: String = self.entries.iter().filter(|e| can(target, e.act)).enumerate().map(|(i, e)| format!("      <li data-act=\"{}\"{}><span class=\"icon\">{}</span><span>{}</span><span class=\"value\"></span></li>\n", name_of(e.act), if i == 0 { " class=\"on\"" } else { "" }, html(&e.icon), html(&e.text))).collect();
        format!("<div id=\"shade\"></div>\n  <div id=\"menu\">\n    <h1>{}</h1>\n    <p>{}</p>\n    <ul>\n{list}    </ul>\n  </div>", html(&self.title), html(&self.subtitle))
    }

    /// The files of the menu. `picture` is the background of start menus and loading screens.
    pub fn build(&self, target: For, name: &str, picture: Option<&Image>) -> Result<Vec<(String, Vec<u8>)>> {
        self.check()?;
        if target != For::Minecraft && !self.entries.iter().any(|e| can(target, e.act)) {
            return err("None of the entries works in this game");
        }
        let jpeg = |p: &Image| -> Result<Vec<u8>> { p.to_png() };
        let mut out: Vec<(String, Vec<u8>)> = Vec::new();
        let mut text = |path: &str, t: String| out.push((path.to_owned(), t.into_bytes()));
        match target {
            For::FiveM => {
                text("html/index.html", format!("<!doctype html>\n<html>\n<head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"style.css\"></head>\n<body class=\"hidden\">\n  {}\n  <script src=\"menu.js\"></script>\n</body>\n</html>\n", self.page(target)));
                text("server.lua", "RegisterNetEvent(\"ownmenu:leave\", function() DropPlayer(source, \"See you soon\") end)\n".into());
                text("html/style.css", self.style());
                text("html/menu.js", FIVEM_JS.into());
                text("client.lua", format!("local KEY = \"{}\"\nlocal TITLE = \"{}\"\nlocal WEBSITE = \"{}\"\nlocal ACCENT = {{ {}, {}, {} }}\nlocal SURFACE = {{ {}, {}, {}, {} }}\n{FIVEM_LUA}", self.key.to_uppercase(), quoted(&self.title), quoted(&self.website), self.accent[0], self.accent[1], self.accent[2], self.surface[0], self.surface[1], self.surface[2], (self.solid * 255.0) as u8));
                text("loading/index.html", format!("<!doctype html>\n<html>\n<head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"style.css\"></head>\n<body>\n  <div id=\"card\"><h1>{}</h1><p>{}</p><div id=\"bar\"><div id=\"done\"></div></div></div>\n  <script>\n    window.addEventListener('message', function (e) {{\n      if (e.data.eventName === 'loadProgress') document.getElementById('done').style.width = (e.data.loadFraction * 100) + '%';\n    }});\n  </script>\n</body>\n</html>\n", html(&self.title), html(&self.subtitle)));
                let [r, g, b] = self.accent;
                let back = if picture.is_some() { "url(background.png) center / cover".to_owned() } else { format!("rgb({}, {}, {})", self.surface[0], self.surface[1], self.surface[2]) };
                text("loading/style.css", format!("{}body {{ background: {back}; }}\n#card {{ position: fixed; left: 5vw; bottom: 8vh; width: 34vw; }}\n#bar {{ height: 0.7vh; border-radius: {round:.0}px; background: rgba(255, 255, 255, 0.2); overflow: hidden; }}\n#done {{ height: 100%; width: 0; background: rgb({r}, {g}, {b}); transition: width 0.3s; }}\n", self.style(), round = self.round));
                text("fxmanifest.lua", format!("fx_version 'cerulean'\ngame 'gta5'\n\ndescription '{}'\n\nclient_script 'client.lua'\nserver_script 'server.lua'\nui_page 'html/index.html'\nloadscreen 'loading/index.html'\n\nfiles {{\n    'html/index.html',\n    'html/style.css',\n    'html/menu.js',\n    'loading/index.html',\n    'loading/style.css',\n{}}}\n", html(name), if picture.is_some() { "    'loading/background.png',\n" } else { "" }));
                if let Some(p) = picture {
                    out.push(("loading/background.png".into(), jpeg(p)?));
                }
            }
            For::GtaVi => {
                let list: String = self.entries.iter().filter(|e| can(target, e.act)).map(|e| format!("  {{ \"{}\", \"{}\" }},\n", quoted(&e.text), name_of(e.act))).collect();
                text("start.lua", format!("-- {}: {} opens the menu, the arrows choose, Return presses\nlocal TITLE = \"{}\"\nlocal KEY = \"{}\"\nlocal ENTRIES = {{\n{list}}}\n{GTA6_LUA}", quoted(name), self.key.to_uppercase(), quoted(&self.title), self.key.to_uppercase()));
            }
            For::Mta => {
                let list: String = self.entries.iter().filter(|e| can(target, e.act)).map(|e| format!("    {{ text = \"{}\", act = \"{}\" }},\n", quoted(&if self.capitals { e.text.to_uppercase() } else { e.text.clone() }), name_of(e.act))).collect();
                let place = match self.place {
                    Place::Left => "left",
                    Place::Center => "center",
                    Place::Right => "right",
                    Place::Bottom => "bottom",
                };
                text("client.lua", format!(
                    "local design = {{\n    title = \"{}\", subtitle = \"{}\", website = \"{}\", key = \"{}\", place = \"{place}\",\n    surface = tocolor({}, {}, {}, {}), accent = tocolor({}, {}, {}, 240), letters = tocolor({}, {}, {}, 255), on = tocolor({}, {}, {}, 255),\n    dim = {}, width = {:.3}, row = {:.1}, size = {:.3}, picture = {},\n}}\nlocal entries = {{\n{list}}}\n{MTA_LUA}",
                    quoted(&self.title), quoted(&self.subtitle), quoted(&self.website), self.key.to_lowercase(), self.surface[0], self.surface[1], self.surface[2], (self.solid * 255.0) as u8, self.accent[0], self.accent[1], self.accent[2], self.letters[0], self.letters[1], self.letters[2], self.on_accent()[0], self.on_accent()[1], self.on_accent()[2], (self.dim * 255.0) as u8, self.width, self.row, self.size / 12.0, picture.is_some()
                ));
                text("meta.xml", format!("<meta>\n    <info author=\"\" name=\"{}\" type=\"script\" version=\"1.0.0\" />\n    <script src=\"client.lua\" type=\"client\" cache=\"false\" />\n{}</meta>\n", html(name), if picture.is_some() { "    <file src=\"background.png\" />\n" } else { "" }));
                if let Some(p) = picture {
                    out.push(("background.png".into(), jpeg(p)?));
                }
            }
            For::Gmod => {
                let list: String = self.entries.iter().filter(|e| can(target, e.act)).map(|e| format!("    {{ text = \"{}\", act = \"{}\" }},\n", quoted(&if self.capitals { e.text.to_uppercase() } else { e.text.clone() }), name_of(e.act))).collect();
                let id: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                let place = match self.place { Place::Left => "0.04", Place::Center | Place::Bottom => "0.5 - WIDTH / 2", Place::Right => "0.96 - WIDTH" };
                let c = |c: [u8; 3], a: f32| format!("Color({}, {}, {}, {})", c[0], c[1], c[2], (a * 255.0) as u8);
                text(&format!("lua/autorun/client/{id}_menu.lua"), format!("local TITLE, SUBTITLE, WEBSITE = \"{}\", \"{}\", \"{}\"\nlocal KEY = KEY_{}\nlocal WIDTH = {:.3}\nlocal LEFT = {place}\nlocal ROW, SIZE, ROUND = {:.1}, {:.1}, {:.0}\nlocal SURFACE, ACCENT, LETTERS, ON = {}, {}, {}, {}\nlocal DIM, SPEED = {}, {:.2}\nlocal ENTRIES = {{\n{list}}}\n{GMOD_LUA}", quoted(&self.title), quoted(&self.subtitle), quoted(&self.website), self.key.to_uppercase(), self.width, self.row, self.size, self.round, c(self.surface, self.solid), c(self.accent, 0.95), c(self.letters, 1.0), c(self.on_accent(), 1.0), (self.dim * 255.0) as u8, self.speed));
                text("addon.json", format!("{{\n    \"title\": \"{}\",\n    \"type\": \"tool\",\n    \"tags\": [\"fun\"],\n    \"ignore\": []\n}}\n", quoted(name)));
                if let Some(p) = picture {
                    // The start menu of the game shows every picture of this folder.
                    out.push((format!("backgrounds/{id}.png"), jpeg(p)?));
                }
            }
            For::Minecraft => return self.minecraft(name, picture),
            For::Beam => {
                let id: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
                let id = if id.is_empty() { "myMenu".to_owned() } else { format!("{}{}", id[..1].to_lowercase(), &id[1..]) };
                let list: String = self.entries.iter().filter(|e| can(target, e.act)).map(|e| format!("  <button ng-click=\"act('{}')\"><span>{}</span> {}</button>\n", name_of(e.act), html(&e.icon), html(&e.text))).collect();
                let c = |c: [u8; 3], a: f32| format!("rgba({}, {}, {}, {a:.2})", c[0], c[1], c[2]);
                text(&format!("ui/modules/apps/{id}/app.html"), format!("<div class=\"{id}\">\n  <h1>{}</h1>\n  <p>{}</p>\n{list}</div>\n<style>\n.{id} {{ width: 100%; height: 100%; padding: 10px; overflow: auto; border-radius: {:.0}px; background: {}; color: {}; font-family: sans-serif; {}}}\n.{id} h1 {{ font-size: {:.0}px; margin: 0; }}\n.{id} p {{ opacity: 0.7; margin: 0 0 8px; }}\n.{id} button {{ display: block; width: 100%; margin: 3px 0; padding: 7px 10px; border: 0; border-radius: {:.0}px; text-align: left; font-size: {:.0}px; background: transparent; color: inherit; cursor: pointer; }}\n.{id} button:hover {{ background: {}; color: {}; }}\n</style>\n", html(&self.title), html(&self.subtitle), self.round, c(self.surface, self.solid), c(self.letters, 1.0), if self.capitals { "text-transform: uppercase; " } else { "" }, self.size * 1.2, self.round * 0.6, self.size * 0.75, c(self.accent, 0.95), c(self.on_accent(), 1.0)));
                text(&format!("ui/modules/apps/{id}/app.js"), format!("angular.module('beamng.apps').directive('{id}', ['bngApi', function (bngApi) {{\n  return {{\n    templateUrl: '/ui/modules/apps/{id}/app.html',\n    replace: true,\n    restrict: 'EA',\n    scope: true,\n    link: function (scope) {{\n{BEAM_JS}    }}\n  }};\n}}]);\n"));
                text(&format!("ui/modules/apps/{id}/app.json"), format!("{{\n  \"domElement\": \"<{}></{}>\",\n  \"name\": \"{}\",\n  \"author\": \"\",\n  \"version\": \"1.0\",\n  \"description\": \"{}\",\n  \"css\": {{ \"width\": \"260px\", \"height\": \"{}px\", \"top\": \"80px\", \"left\": \"20px\" }},\n  \"categories\": [\"ui.apps.categories.unknown\"]\n}}\n", kebab(&id), kebab(&id), quoted(name), quoted(&self.subtitle), 90 + self.entries.len() * 36));
            }
            For::Arma => {
                let f = |c: [u8; 3], a: f32| format!("{{{:.3},{:.3},{:.3},{a:.2}}}", f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0);
                let list: Vec<&Entry> = self.entries.iter().filter(|e| can(target, e.act)).collect();
                let (w, h) = (self.width, self.row / 1080.0);
                let x = match self.place { Place::Left => 0.04, Place::Center | Place::Bottom => 0.5 - w / 2.0, Place::Right => 0.96 - w };
                let high = 0.11 + (h + 0.005) * list.len() as f32;
                let y = if self.place == Place::Bottom { 0.95 - high } else { 0.5 - high / 2.0 };
                let at = |x: f32, y: f32, w: f32, h: f32| format!("x = \"{x:.4} * safezoneW + safezoneX\"; y = \"{y:.4} * safezoneH + safezoneY\"; w = \"{w:.4} * safezoneW\"; h = \"{h:.4} * safezoneH\";");
                let plain = |t: &str| t.chars().filter(|c| !c.is_control()).collect::<String>().replace('"', "\"\"");
                let mut buttons = String::new();
                for (i, e) in list.iter().enumerate() {
                    let run = match e.act {
                        Act::Resume => "closeDialog 0;",
                        Act::Weather => "0 setOvercast ((overcast + 0.25) % 1.01); forceWeatherChange;",
                        Act::Time => "skipTime 1;",
                        Act::Rain => "0 setRain (if (rain > 0.5) then {0} else {1}); forceWeatherChange;",
                        Act::Repair => "(vehicle player) setDamage 0;",
                        Act::Flip => "(vehicle player) setVectorUp surfaceNormal getPos vehicle player;",
                        Act::Hud => "showHUD !shownHUD;",
                        Act::Website => "hint TORQ_site;",
                        _ => "closeDialog 0; endMission 'END1';",
                    };
                    buttons += &format!("        class Entry{i}: TORQ_Button {{ idc = {}; text = \"{}\"; {} action = \"{}\"; }};\n", 1600 + i, plain(&e.text), at(x + 0.008, y + 0.1 + (h + 0.005) * i as f32, w - 0.016, h), run.replace("TORQ_site", &format!("'{}'", self.website.replace(['\'', '"'], ""))));
                }
                text("menu.hpp", format!("// Include this file in description.ext or config.cpp. Open the menu with: createDialog \"TORQ_Menu\";\nclass TORQ_Text {{ type = 0; idc = -1; style = 0; font = \"RobotoCondensed\"; sizeEx = {:.4}; colorText[] = {}; colorBackground[] = {{0,0,0,0}}; text = \"\"; }};\nclass TORQ_Button {{ type = 1; idc = -1; style = 0; font = \"RobotoCondensed\"; sizeEx = {:.4}; colorText[] = {}; colorBackground[] = {{0,0,0,0}}; colorBackgroundActive[] = {}; colorFocused[] = {}; colorDisabled[] = {{1,1,1,0.3}}; colorBackgroundDisabled[] = {{0,0,0,0}}; colorShadow[] = {{0,0,0,0}}; colorBorder[] = {{0,0,0,0}}; borderSize = 0; offsetX = 0; offsetY = 0; offsetPressedX = 0; offsetPressedY = 0; soundEnter[] = {{\"\",0,1}}; soundPush[] = {{\"\",0,1}}; soundClick[] = {{\"\",0,1}}; soundEscape[] = {{\"\",0,1}}; }};\n\nclass TORQ_Menu {{\n    idd = 77100;\n    movingEnable = 0;\n    class controlsBackground {{\n        class Shade: TORQ_Text {{ {} colorBackground[] = {{0,0,0,{:.2}}}; }};\n        class Surface: TORQ_Text {{ {} colorBackground[] = {}; }};\n    }};\n    class controls {{\n        class Title: TORQ_Text {{ text = \"{}\"; sizeEx = {:.4}; {} }};\n        class Subtitle: TORQ_Text {{ text = \"{}\"; {} }};\n{buttons}    }};\n}};\n", self.size / 540.0, f(self.letters, 1.0), self.size / 540.0, f(self.letters, 1.0), f(self.accent, 0.95), f(self.accent, 0.6), at(0.0, 0.0, 1.0, 1.0), self.dim, at(x, y, w, high), f(self.surface, self.solid), plain(&self.title), self.size / 320.0, at(x + 0.008, y + 0.01, w - 0.016, 0.05), plain(&self.subtitle), at(x + 0.008, y + 0.058, w - 0.016, 0.03)));
                text("initPlayerLocal.sqf", format!("// {} opens the menu.\nwaitUntil {{ !isNull findDisplay 46 }};\n(findDisplay 46) displayAddEventHandler [\"KeyDown\", {{\n    params [\"\", \"_key\"];\n    if (_key == {}) then {{ createDialog \"TORQ_Menu\"; true }} else {{ false }};\n}}];\n", self.key.to_uppercase(), dik(&self.key)));
                text("description.ext", "#include \"menu.hpp\"\n".into());
            }
        }
        Ok(out)
    }

    fn minecraft(&self, name: &str, picture: Option<&Image>) -> Result<Vec<(String, Vec<u8>)>> {
        let mut out = Vec::new();
        let png = |w: u32, h: u32, f: &dyn Fn(u32, u32) -> [u8; 4]| Image { width: w, height: h, rgba: (0..h).flat_map(|y| (0..w).flat_map(move |x| f(x, y))).collect() }.to_png();
        let with = |c: [u8; 3], a: f32| [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8];
        let round = (self.round / 3.5).min(9.0);
        // A button with round corners: how much of a point belongs to it
        let button = move |x: u32, y: u32, fill: [u8; 4], line: [u8; 4]| {
            let (x, y, w, h) = (x as f32 + 0.5, y as f32 + 0.5, 200.0, 20.0);
            let (dx, dy) = ((round - x).max(x - (w - round)).max(0.0), (round - y).max(y - (h - round)).max(0.0));
            let out = (dx * dx + dy * dy).sqrt() - round;
            let edge = x.min(y).min(w - x).min(h - y);
            if round > 0.0 && out > 0.0 { [0; 4] } else if edge < 1.0 || (round > 0.0 && out > -1.0) { line } else { fill }
        };
        let base = "assets/minecraft/textures/gui/";
        for (state, fill, line) in [
            ("button", with(self.surface, self.solid), with(self.letters, 0.25)),
            ("button_highlighted", with(self.accent, 0.9), with(self.accent, 1.0)),
            ("button_disabled", with(self.surface, self.solid * 0.4), with(self.letters, 0.1)),
        ] {
            out.push((format!("{base}sprites/widget/{state}.png"), png(200, 20, &|x, y| button(x, y, fill, line))?));
            out.push((format!("{base}sprites/widget/{state}.png.mcmeta"), b"{\n  \"gui\": { \"scaling\": { \"type\": \"nine_slice\", \"width\": 200, \"height\": 20, \"border\": 10 } }\n}\n".to_vec()));
        }
        // What lies behind menus
        for (file, a) in [("menu_background", self.solid), ("inworld_menu_background", self.solid * 0.6), ("menu_list_background", self.solid * 0.4), ("inworld_menu_list_background", self.solid * 0.3)] {
            out.push((format!("{base}{file}.png"), png(16, 16, &|_, _| with(self.surface, a))?));
        }
        if let Some(p) = picture {
            // Six sides around the camera. The picture goes around the four walls, floor and ceiling take its lower and upper edge.
            let side = 1024u32;
            let pixel = |u: f32, v: f32| -> [u8; 4] {
                let (x, y) = (((u.rem_euclid(1.0)) * p.width as f32) as u32, (v.clamp(0.0, 0.999) * p.height as f32) as u32);
                let i = ((y.min(p.height - 1) * p.width + x.min(p.width - 1)) * 4) as usize;
                [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], 255]
            };
            for n in 0..6u32 {
                let file = png(side, side, &|x, y| {
                    let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
                    // The picture there and back again, so that the walls meet without an edge
                    let fold = |t: f32| if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 };
                    match n {
                        0..=3 => pixel(fold((n as f32 + u) / 4.0).min(0.999), v),
                        4 => pixel(0.5, 0.0),
                        _ => pixel(0.5, 0.999),
                    }
                })?;
                out.push((format!("{base}title/background/panorama_{n}.png"), file));
            }
        }
        let texts: serde_json::Map<String, serde_json::Value> = [("menu.singleplayer", self.entries.first().map(|e| e.text.clone())), ("menu.game", Some(self.title.clone())), ("menu.returnToGame", self.entries.iter().find(|e| e.act == Act::Resume).map(|e| e.text.clone())), ("menu.options", self.entries.iter().find(|e| e.act == Act::Game).map(|e| e.text.clone())), ("menu.quit", self.entries.iter().find(|e| e.act == Act::Quit).map(|e| e.text.clone()))]
            .into_iter()
            .filter(|t| t.0 != "menu.singleplayer")
            .filter_map(|(k, v)| Some((k.to_owned(), serde_json::Value::String(v.filter(|v| !v.is_empty())?))))
            .collect();
        for language in ["en_us", "de_de"] {
            out.push((format!("assets/minecraft/lang/{language}.json"), serde_json::to_vec_pretty(&texts).map_err(|e| crate::Error(e.to_string()))?));
        }
        out.push(("assets/minecraft/texts/splashes.txt".into(), format!("{}\n", self.subtitle.replace(['\r', '\n'], " ")).into_bytes()));
        out.extend(crate::tuner::Title::Minecraft.profile().extra(name, &[]));
        Ok(out)
    }
}

/// myMenu to my-menu, as the page needs it
fn kebab(id: &str) -> String {
    id.chars().flat_map(|c| if c.is_ascii_uppercase() { vec!['-', c.to_ascii_lowercase()] } else { vec![c] }).collect()
}

/// Number of a key in Arma
fn dik(key: &str) -> u32 {
    let key = key.to_uppercase();
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return if n <= 10 { 58 + n } else { 76 + n };
    }
    let rows = [("1234567890", 2), ("QWERTYUIOP", 16), ("ASDFGHJKL", 30), ("ZXCVBNM", 44)];
    rows.iter().find_map(|(r, from)| r.find(&key).map(|i| from + i as u32)).unwrap_or(63)
}

const FIVEM_JS: &str = include_str!("menu/fivem.js");
const FIVEM_LUA: &str = include_str!("menu/fivem.lua");
const GTA6_LUA: &str = include_str!("menu/gta6.lua");
const MTA_LUA: &str = include_str!("menu/mta.lua");
const GMOD_LUA: &str = include_str!("menu/gmod.lua");
const BEAM_JS: &str = include_str!("menu/beam.js");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_gets_its_menu() {
        let picture = Image { width: 64, height: 32, rgba: vec![200; 64 * 32 * 4] };
        let d = Design { title: "Ni\"ce <b>".into(), ..Design::default() };
        for (target, name, _) in TARGETS {
            let files = d.build(target, "My Menu", Some(&picture)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!files.is_empty());
            let mut names: Vec<_> = files.iter().map(|f| f.0.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), files.len(), "{name}");
            for (path, data) in &files {
                assert!(!data.is_empty(), "{path}");
                if path.ends_with(".json") || path.ends_with(".mcmeta") {
                    serde_json::from_slice::<serde_json::Value>(data).unwrap_or_else(|e| panic!("{path}: {e}"));
                }
                if path.ends_with(".html") {
                    assert!(!String::from_utf8_lossy(data).contains("<b>"), "{path}");
                }
            }
        }
        assert!(Design { entries: Vec::new(), ..Design::default() }.build(For::Mta, "a", None).is_err());
        assert!(Design { key: "a b".into(), ..Design::default() }.check().is_err());
        assert_eq!((dik("F5"), dik("F11"), dik("T")), (63, 87, 20));
        assert_eq!(kebab("myMenu"), "my-menu");
        assert!(looks().iter().all(|l| l.1.check().is_ok()));
    }

    /// With the folder in TORQSMITH_LUA the scripts are written there, for a check with a Lua compiler.
    #[test]
    fn scripts_for_a_look() {
        let Ok(folder) = std::env::var("TORQSMITH_LUA") else { return };
        for (i, (target, ..)) in TARGETS.iter().enumerate() {
            let all = ACTS.iter().map(|a| Entry { text: a.1.into(), icon: "▶".into(), act: a.0 }).collect();
            for (path, data) in (Design { entries: all, ..Design::default() }).build(*target, "My Menu", None).unwrap() {
                let file = std::path::Path::new(&folder).join(format!("{i}_{}", path.replace('/', "_")));
                std::fs::write(file, data).unwrap();
            }
        }
    }
}
