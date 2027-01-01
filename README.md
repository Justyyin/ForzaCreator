<p align="center"><img src="docs/pictures/banner.png" alt="Torqsmith" width="100%"></p>

<p align="center"><b>English</b> &nbsp;·&nbsp; <a href="README.de.md">Deutsch</a></p>

<p align="center">
<img src="https://img.shields.io/badge/version-0.10.0-0a84ff?style=flat-square" alt="version 0.10.0">
<img src="https://img.shields.io/badge/macOS-12%2B-48484c?style=flat-square&logo=apple&logoColor=white" alt="macOS 12%2B">
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-48484c?style=flat-square" alt="Windows 10 and 11">
<img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20ARM64-48484c?style=flat-square&logo=linux&logoColor=white" alt="Linux x86__64 %7C ARM64">
<img src="https://img.shields.io/badge/Rust-open%20source-48484c?style=flat-square&logo=rust&logoColor=white" alt="Rust open source">
<a href="#credits-and-licenses"><img src="https://img.shields.io/badge/license-MIT%20%2B%20GPL%20%2B%20AGPL--48484c?style=flat-square" alt="license MIT %2B AGPL--3.0"></a>
</p>

<p align="center"><b><a href="https://github.com/Justyyin/Torqsmith/raw/main/MacOS%20Torqsmith/Torqsmith-macos.zip">Download for Mac</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Windows%20Torqsmith/torqsmith-windows-x86_64.zip">Windows</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-x86_64.tar.gz">Linux x86_64</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-aarch64.tar.gz">Linux ARM64</a></b> &nbsp;·&nbsp; <a href="https://github.com/Justyyin/Torqsmith/releases">All versions</a></p>

Torqsmith is one app to look at, change and build mods. It started as the Rust rebuild of ForzaTech Studio EXT for the Forza games and now has menus of its own for **GTA 6, GTA 5 and FiveM, GTA 4, GTA San Andreas and MTA, Assetto Corsa, Assetto Corsa Rally, Assetto Corsa EVO, BeamNG.drive, ETS 2 and ATS, Minecraft, Garry's Mod, Arma 3, DayZ and Cyberpunk 2077**.

It shows cars in 3D, paints them, puts your own pictures, rims, headlights and neon on them, sets how they drive, sound and break, and writes them in the form of the game. A car of Forza can become a mod for the other games.

**On this page:** what works for which game, how to install it, every tool with pictures, and openly what has not been tested.

> [!IMPORTANT]
> This is an unofficial fan project. It is not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios or Microsoft. It contains no game files and no secret keys. Encrypted archives stay closed, with one exception: for GTA VI the app reads the key from the program of your own copy while it runs. The packages of Assetto Corsa EVO are only scrambled with a pattern that is publicly documented. You need your own copy of each game. Mods can violate its terms of service, you use them at your own risk, I used Claude Code for it!

## Contents

| Start | Other games | Forza | Details |
| :-- | :-- | :-- | :-- |
| [Supported games](#supported-games) | [Overview](#mods-for-other-games) | [Forza Mods](#forza-mods) · [Game Tuner](#game-tuner) · [Projects and notes](#projects-and-notes) | [Games and files](#games-and-files) |
| [New in 0.10.0](#new-in-0100) | [Car studios](#car-studios) | [3D Viewer](#3d-viewer) | [Your files are safe](#your-files-are-safe) |
| [Install](#install) | [From Forza to other games](#from-forza-to-other-games) | [Light Editor](#light-editor) · [Lamps and paints](#lamps-displays-and-paints) | [Shortcuts and command line](#shortcuts-and-command-line) |
| [Your first mod](#your-first-mod) | [Mods pages](#mods-pages) · [New tools](#new-tools-for-all-games) | [Livery](#livery) · [Wheel Maker](#wheel-maker) | [Known limits](#known-limits) |
| [Questions](#questions) | [Every game in detail](#every-game-in-detail) | [Assistant](#assistant) · [Car database](#car-database-and-saves) · [All tools](#all-tools) | [For developers](#for-developers) · [Credits](#credits-and-licenses) |

## Supported games

| Game | 3D viewer | Car studio | Car from Forza | Also |
| :-- | :-- | :-- | :-- | :-- |
| **Forza Horizon** 2 to 6, **Forza Motorsport** 5, 6, 7, 2023 | yes | yes | yes | all Forza tools below |
| **GTA 6** | yes | yes | yes | archives, vehicles, characters, clothes, movements, sounds, scripts, mod manager |
| **GTA 5 and FiveM** | yes | yes | yes | textures, handling, finished FiveM resources |
| **GTA 4** (PC) | yes | yes | yes | archives, textures, handling |
| **GTA San Andreas and MTA** | yes | yes | yes | characters, animations, maps, archives, textures, handling, MTA resources, mod manager |
| **Assetto Corsa** | yes | yes | yes | cars, skins, tracks, suits, apps, weathers |
| **Assetto Corsa Rally** | no | liveries only | no | the game takes no new cars yet |
| **Assetto Corsa EVO** | yes | yes | needs the SDK | packages open, change and pack |
| **BeamNG.drive** | yes | yes | yes | cars, skins, props, scripts, screen apps |
| **ETS 2 and ATS** | yes | yes | model only | paint jobs, engines, gearboxes, accessories |
| **Minecraft** Java and Bedrock | yes | yes | yes | data packs, resource packs, add-ons, skins |
| **Garry's Mod** | yes | yes | yes | weapons, objects, scripts, materials |
| **Arma 3** | yes | yes | yes | uniforms, helmets, vests, flags, scripts |
| **DayZ** | yes | yes | standing object | looks, clothes, objects, scripts |
| **Cyberpunk 2077** | yes | yes | prepared | tweaks, scripts, console mods, clothes |

## New in 0.10.0

| | |
| :-- | :-- |
| **Game Tuner** | Effects, cameras, lamps, menus and sounds of your own game files with sliders, before and after in 3D. |
| **Mod Maker** | More than 50 kinds of mods from a form, for twelve games. |
| **Map Maker** | Place objects from above and save the map for seven games. |
| **Characters and motion** | Own persons for Forza Horizon 6, animations for San Andreas, and clothes, movements and sounds for GTA 6. |
| **Menu Creator** | Own start menus, menus while playing and loading screens. |
| **Plate Designer** | Own license plates with pressed letters, on one car or many. |
| **Telemetry & Setup** | Live data, recordings with advice and a setup calculator. |
| **Graphics Files** | Versions of the libraries for upscaling and frame generation, change and put back. |
| **Upgrade IDs made easy** | Names such as Stock and Level 3 to tick instead of numbers to type. |

The pages for all games are in [New tools for all games](#new-tools-for-all-games), those for Forza in [Game Tuner](#game-tuner).

**Coming from ForzaCreator 0.7.0 or older:** download this version once by hand, the old app does not find it under the new name. Settings and backups are taken over.

The full list is in the [change log](core/viewer/assets/docs/changelogs.md).

## Install

<table>
<tr>
<td width="50%" valign="top">

**Mac** · macOS 12 or later, Apple and Intel

1. Download [Torqsmith-macos.zip](https://github.com/Justyyin/Torqsmith/raw/main/MacOS%20Torqsmith/Torqsmith-macos.zip) and open it.
2. Move the app to *Applications*.
3. Open it once, then allow it under *System Settings > Privacy & Security > Open Anyway*. The app has no paid Apple certificate.

[More about the Mac version](MacOS%20Torqsmith)

</td>
<td width="50%" valign="top">

**Linux** · glibc 2.28 or later, Vulkan or OpenGL

1. Download the package for [x86_64](https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-x86_64.tar.gz) or [ARM64](https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-aarch64.tar.gz).
2. Unpack it.
3. Run `./install.sh` in the folder. No root needed.

[More about the Linux version](Linux%20Torqsmith)

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Windows** · Windows 10 and 11, 64 bit

1. Download [torqsmith-windows-x86_64.zip](https://github.com/Justyyin/Torqsmith/raw/main/Windows%20Torqsmith/torqsmith-windows-x86_64.zip) and unpack it.
2. Put the folder where you like and start `Torqsmith.exe`.
3. If SmartScreen warns, click *More info* and *Run anyway*. The program has no paid certificate.

[More about the Windows version](Windows%20Torqsmith)

</td>
</tr>
</table>

Once a day the app asks GitHub for the latest version number. If there is a newer one, it asks you, checks the SHA-256 of the package and replaces itself. You can switch this off.

## Your first mod

![Start page](docs/pictures/home.png)

1. **Game Setup:** choose the folder of your game. Textures and tires come from there.
2. **3D Viewer:** open a car ZIP, click a part and export it as FBX.
3. **Blender:** change it and export it as FBX at scale 1.00.
4. **Projects:** choose the car ZIP, drop your FBX and textures on the page, click *Build Mod*.
5. **Error.md:** read what the check found and how to solve it.

*Settings > Help* explains every tool.

> [!TIP]
> Drop any file on the window and it opens in the right tool. Cmd+K (Ctrl+K on Windows and Linux) finds every tool and recent file.

## Mods for other games

> [!NOTE]
> The files are written, read back and checked, and a real car, a Porsche 911 Turbo S, was sent through the converter for ten games. **They have not been tried inside these games yet**, because none of them runs on the computer Torqsmith is made on. Please tell what does not work in an [issue](https://github.com/Justyyin/Torqsmith/issues/new/choose).

### Car studios

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-livery.png" alt="Livery"><br><b>Livery</b><br>Your own pictures on the left, right, top, front and back, here for BeamNG.drive</td>
<td width="50%" valign="top"><img src="docs/pictures/studio-lights.png" alt="Headlights and neon"><br><b>Headlights and neon</b><br>Color and brightness, shown at once, here for Garry's Mod</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-physics.png" alt="Physics, damage and sound"><br><b>Physics, damage and sound</b><br>Engine curve, gears, drive, weight, grip and damage, here for Arma 3</td>
<td width="50%" valign="top"><img src="docs/pictures/studio-san-andreas.png" alt="San Andreas and MTA"><br><b>San Andreas and MTA</b><br>A converted car with neon. The plain game gets a script, MTA a finished resource</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-gta6.png" alt="GTA 6"><br><b>GTA 6</b><br>Paint and livery on any car; the mod is built from it with your own copy of the game</td>
<td width="50%" valign="top"><img src="docs/pictures/sa-mods.png" alt="Mod manager for San Andreas and MTA"><br><b>Mod manager for San Andreas and MTA</b><br>Check, install, order, switch off and remove, without changing files of the game</td>
</tr>
</table>

Paint knows matte, satin, gloss, metallic, pearl, chrome, brushed metal, carbon, forged carbon, wood, leather, Alcantara, rubber and camouflage, and about 1000 paints of Forza. Rims of Forza or any other model of a wheel fit themselves to the car.

What each game takes:

| Game | Driving and damage | Engine sound | Smoke | Headlights | Neon |
| :-- | :-- | :-- | :-- | :-- | :-- |
| GTA 5, FiveM | yes | closest one of the game | base car | yes | yes |
| GTA 4 | line for `handling.dat` | base car | base car | no | no |
| San Andreas | line for `handling.cfg` | yes, follows the turns ** | game | no | yes ** |
| MTA | yes | yes, follows the turns | game | yes | yes |
| Assetto Corsa | yes | from a car you choose | exhaust flames | yes * | yes * |
| BeamNG.drive | yes | yes, sounds of the game | yes | yes | yes |
| Garry's Mod | yes | yes, follows the turns | yes | yes | yes |
| Arma 3 | yes | yes, follows the turns | yes | yes | yes |
| Minecraft Bedrock | speed, health | yes | yes | no | no |
| Cyberpunk 2077 | driving, no damage | base car | base car | base car | no |
| ETS 2, ATS, DayZ | car stands still | no | no | no | no |

\* with the graphics extension most players use. GTA 6: paint, livery, parts and lamps; driving, sound and wheels stay those of the base car.

\*\* with a script that needs a loader for Lua scripts in the game. The engine of the game is still heard under it.

### From Forza to other games

![Forza Car Converter](docs/pictures/car-converter.png)

Choose a car and a game. Torqsmith finds wheels, doors, hood, trunk, bumpers and glass, takes triangles away until the game can draw the car, turns carbon into a picture, writes models, textures and all files the game needs, checks the result and packs it. The Porsche goes from about 700,000 triangles to 150,000 in a few seconds.

GTA 6, GTA 5 and GTA 4 need a car of the game as the base. It gives skeleton, collision, doors and damage.

> [!WARNING]
> Convert only cars you made or may use. Content of one game does not belong into another without permission.

### Mods pages

![Mods page](docs/pictures/mods-page.png)

One page for each game: templates, a converted car, models, characters, clothes and items, liveries, all files with an editor, checks with a solution for each problem, and packing as `.zip`, `.scs`, `.gma`, `.pbo`, `.kspkg` or `.mcaddon`. *Modding Tools* lists by function what is built in and which step needs another program.

### The viewer for every game

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/viewer-assetto-corsa.png" alt="Assetto Corsa"><br><b>Assetto Corsa</b><br>The converted car as `.kn5`, with scenes, light and weather</td>
<td width="50%" valign="top"><img src="docs/pictures/viewer-minecraft.png" alt="Minecraft"><br><b>Minecraft</b><br>The same car made of small cubes</td>
</tr>
</table>

It opens `.kn5`, `.dae`, `.pim`, `.p3d`, `.smd`, Bedrock geometry, `.yft`, `.ydr`, `.ydd`, `.wft`, `.wdr`, `.wdd`, `.dff`, `.col`, `.glb`, `.fbx` and `.obj`.

### New tools for all games

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/mod-maker.png" alt="Mod Maker"><br><b>Mod Maker</b><br>Choose a game and a kind of mod, fill in the form, and save a finished mod with its files and the steps to install it</td>
<td width="50%" valign="top"><img src="docs/pictures/map-maker.png" alt="Map Maker"><br><b>Map Maker</b><br>Place, turn and copy objects, in rows, curves and rings</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/menu-creator.png" alt="Menu Creator"><br><b>Menu Creator</b><br>Colors, letters, entries and order of your own menu, shown while you change it</td>
<td width="50%" valign="top"><img src="docs/pictures/sa-animations.png" alt="San Andreas Animations"><br><b>San Andreas Animations</b><br>Cut and change animations, or make them from .glb and .fbx, for the game and MTA</td>
</tr>
</table>

| Page | Games |
| :-- | :-- |
| **Mod Maker** | FiveM, MTA, San Andreas, GTA 4, Assetto Corsa, BeamNG.drive, ETS 2 and ATS, Minecraft, Garry's Mod, Arma 3, DayZ, Cyberpunk 2077. Weapons, clothes, tattoos, people, emotes, sirens, radio, freight, servers, loot, enchantments, missions, game modes and more |
| **Map Maker** | Saves for seven games and opens maps of MTA, San Andreas, GTA 5 and DayZ |
| **GTA 6 Clothes, Motion & Sounds** | Other clothes and colors for the people of the game, own movements from .glb and .fbx, and own or louder and quieter recordings, all in one mod |
| **Game Tuner** | Weather, view, physics, sounds and other values from the files of each game |
| **Graphics Files** | Any game that carries these libraries. Torqsmith contains none of them; you choose the file |

### Every game in detail

<details>
<summary><b>GTA 6</b></summary>

*3D Viewer*, *Car Studio*, *Auto Car*, *Part Editor*, *Archive Browser*, *Vehicle Browser*, *Character Browser*, *File & Texture Editor*, *Scripts*, *Model Swap*, *Mod Manager* and *Setup*. They need your own copy of the game, which is only read. In the car studio you paint any car and give it a livery, and the mod is built from it on the most similar car of the game.

</details>

<details>
<summary><b>GTA 5 and FiveM</b></summary>

*3D Viewer*, *Auto Car*, *Car Studio*, *Files* for mods and open archives, *YTD Textures*, *Handling & Data* and *FiveM Resource*. Auto Car writes a resource that is ready for a server, with a command that puts the car next to you. Encrypted archives of the game and files locked by their creators stay closed.

</details>

<details>
<summary><b>GTA 4</b></summary>

*3D Viewer*, *Auto Car*, *Car Studio*, *Archives*, *WTD Textures* and *Handling & Data* for the PC version. The archives of the game have to be saved without encryption first.

</details>

<details>
<summary><b>GTA San Andreas and MTA</b></summary>

*3D Viewer*, *Car Studio*, *Model Converter* for cars, objects, weapons and wheels, *IMG Archives*, *TXD Textures*, *Handling & Vehicles*, *Characters*, *MTA Resource* and *Mod Manager*. The character browser shows every person of the game in 3D and saves a new skin as a mod or an MTA resource. The mod manager works with the folder `modloader` of the game and with the resources of an MTA server; what you remove is kept.

</details>

<details>
<summary><b>Assetto Corsa, Rally and EVO</b></summary>

Cars with physics, skins, tracks, driver suits, helmets, Python apps and weathers for Assetto Corsa. Liveries for Rally. Packages of EVO are opened, changed and packed; a new car for EVO goes through the SDK of the game.

</details>

<details>
<summary><b>BeamNG.drive</b></summary>

A car with a frame of nodes and beams, engine, gearbox, steering, brakes, lights and exhaust. Skins, props, objects for maps, Lua extensions and screen apps.

</details>

<details>
<summary><b>ETS 2 and ATS</b></summary>

Paint jobs, engines, gearboxes, cabin accessories and parts. New 3D models go once through the free conversion tools of the maker, which run on Windows.

</details>

<details>
<summary><b>Minecraft</b></summary>

Java: data packs, resource packs, player skins, items and buildings, also the car as a building. Bedrock: add-ons with a car you can ride, creatures and skin packs. Mods in Java code are not made here.

</details>

<details>
<summary><b>Garry's Mod</b></summary>

A car in the spawn menu with damage, rev counter, engine sound, smoke, headlights and neon, without a model compiler. Weapons, objects, figures, looks for players and materials.

</details>

<details>
<summary><b>Arma 3 and DayZ</b></summary>

Arma 3: a car with damage of every part, sound, smoke, lights and neon, uniforms, helmets, vests, flags and scripts. Moving wheels need the addon builder of the game. DayZ: looks, clothes, objects and scripts; a new car stands still there.

</details>

<details>
<summary><b>Cyberpunk 2077</b></summary>

Tweaks, scripts, console mods, clothes, versions of weapons, and the parts and records of a car. The models still have to go into an `.archive` with another program; a list of the steps is in the mod.

</details>

## Forza Mods

![Forza Mods](docs/pictures/forza-mods.png)

The start for everything around Forza: 21 kinds of mods, each with its steps and the tools for it. A finished mod can be opened here too. Next to the original car you see which files are new, changed or missing, the check names problems with a solution, and both go into `Update.md` and `Error.md`.

![Files of a mod compared with the original](docs/pictures/forza-mods-files.png)

## Game Tuner

![Game Tuner with rain before and after](docs/pictures/game-tuner.png)

Finds Forza Horizon 6 on your computer, opens the files that can be changed, and gives every effect a slider with an explanation. Both pictures move while you change something: on the left as the game has it, on the right with your values. They are a sketch of the change, not the picture of the game. A car of your own game can stand in them.

- **Effects:** rain, snow, smoke, dirt, water, fire, fog, and how long water stays on the car
- **Cameras, lamps, sky, menus and start videos**, blinkers with an own rhythm and an emergency brake light
- **Sounds:** turbo, whine, misfires, gearbox and others louder, quieter or silent
- **Into the game:** the changes go into the folder `mediapc`. If it is missing, it is made. One press takes them out again

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/game-tuner-lamps.png" alt="Lamps"><br><b>Lamps</b><br>Emergency brake light and warning lights, for all cars at once</td>
<td width="50%" valign="top"><img src="docs/pictures/plate-designer.png" alt="Plate Designer"><br><b>Plate Designer</b><br>Own plates with pressed letters. Tick the cars that get them</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/forza-characters.png" alt="Forza Characters"><br><b>Forza Characters</b><br>Your own person from a .glb as a driver or an outfit, here with a simple test figure</td>
<td width="50%" valign="top"><img src="docs/pictures/telemetry.png" alt="Telemetry & Setup"><br><b>Telemetry & Setup</b><br>Live data of the game, recordings with advice, and a setup calculator</td>
</tr>
</table>

> [!WARNING]
> Forza does not allow changed game files: its [code of conduct](https://support.forza.net/hc/en-us/articles/360035563914-Forza-Code-of-Conduct) names them, and its protection warns and suspends accounts. Use this at your own risk and not online. Torqsmith only changes files. It does not reach into the running game.

## Projects and notes

A project keeps models, textures, their settings and the car they belong to in one file. *Build Mod* turns FBX, OBJ and GLB into modelbins and pictures into textures, writes the mod and checks it. On request it builds again whenever your 3D program saves.

**Next to every mod lie two files, written by the app itself.** This also works for the single editors, without a project:

```markdown
# Update.md                                # Error.md
- Added `scene/hood_a.modelbin`            - File, date and what is wrong
- Changed `scene/car.carbin`               - Cause: why it happens
- Removed `textures/old.swatchbin`         - Solution: what to do
```

Problems that are gone move to *solved*. The files lie beside the ZIP, never inside it.

### Auto Carbin

A car only shows models that are listed in its `.carbin`. Auto Carbin enters them for you: it reads all modelbins of a car, puts new ones into the right part, takes bone and weather flags over from related models, adds missing materials and corrects wrong paths. It never removes anything, and your other settings stay.

## 3D Viewer

![3D Viewer](docs/pictures/3d-viewer.png)

### What it is made of

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/forged-carbon.jpg" alt="Forged carbon"><br><b>Forged carbon</b><br>Pressed chips, told apart from woven carbon by the texture the car uses</td>
<td width="50%" valign="top"><img src="docs/pictures/wheel-close.jpg" alt="Rims, tires and brakes"><br><b>Rims, tires and brakes</b><br>Calipers, discs, tread and sidewall</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/interior.jpg" alt="Interior"><br><b>Interior</b><br>Leather, woven and forged carbon, gauges and emblems</td>
<td width="50%" valign="top"><img src="docs/pictures/back.jpg" alt="Every side"><br><b>Every side</b><br>Lights, exhausts, spoiler and diffuser</td>
</tr>
</table>

Click a part and *Model Properties* names its surface, for example *Forged carbon* or *Carbon fiber (woven)*, and lists its textures.

> [!TIP]
> Many materials use textures that lie in the shared library of the game and not in the car: leather, carbon, tires, some emblems. Choose the game folder in *Settings > Game folders*, and the viewer loads the real ones. Without it, it draws these surfaces itself and marks the textures with *only in the game*.

### What you can do

| Look | Change | Export |
| :-- | :-- | :-- |
| Car ZIPs, folders, `.modelbin`, `.carbin`, FBX, OBJ, GLB | Move, turn and scale parts | FBX, GLB, OBJ, PNG |
| Fog, rain, snowfall, snow on the ground | Edit UVs | Choose UV channels, colors, textures and LODs |
| Tires, factory paints, damage | Assign materials | Only the selection or everything |
| Skeleton, locators, lights, collision shapes | Undo and redo | Live preview with Blender |
| Split view: original next to your changes | Save one file or all | |

![The eight scenes](docs/pictures/scenes.png)

Eight scenes, and every part of them can be changed: sky, horizon, ground, grid, reflection, sun, shadow and tone.

<details>
<summary><b>Animations</b></summary>

Open a car first, then *Settings > Animation > Open animation*. `.clipd` and `.gr2` hold the movement, `.skeld` the skeleton. The page tells how many tracks found a bone of the car which bones the clip moves, and lets you play, stop, repeat and slow down.

</details>

## Light Editor

![Light Editor](docs/pictures/light-editor.png)

Cockpit lights, single lights and strips on a car, with colors, gradients and patterns. The colors of the car's own lamps can be changed too. You always get a new ZIP; the original stays as it was.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lamps.png" alt="Lamps"><br><b>Lamps</b><br>Working beams for headlights and taillights you built yourself. They are copies of the car's own lights and switch with them.</td>
</tr>
</table>

## Lamps, displays and paints

Each page changes one thing of a car, shows it in 3D and saves it into the car. The files are written and read back correctly, but have not been tried in the game yet.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lamp-glass.png" alt="Lamp Glass"><br><b>Lamp Glass</b><br>Color of the glass and of the lamp behind it, for headlights, reverse lights, taillights and more.</td>
<td width="50%" valign="top"><img src="docs/pictures/license-plate.png" alt="License Plate"><br><b>License Plate</b><br>Lights around the plate: arrangement, colors, brightness and reach.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/display-lights.png" alt="Display Lights"><br><b>Display Lights</b><br>Shift lights, digits and pictures on the displays and the steering wheel.</td>
<td width="50%" valign="top"><img src="docs/pictures/interior-paint.png" alt="Interior Paint"><br><b>Interior Paint</b><br>The cabin follows the paint of the hood, or gets leather, Alcantara, fabric, carbon, wood or any paint of the game.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/rim-paint.png" alt="Rim Paint"><br><b>Rim Paint</b><br>Every paint of the game for the rims, from matte to chrome and camouflage.</td>
</tr>
</table>

## Livery

![Livery](docs/pictures/livery.png)

Opens and saves vinyl groups (`C_group`), liveries of whole cars (`C_livery`) and `.3so` projects.

- **Draw:** shapes, pen, lines, curves, filled areas, pictures turned into shapes
- **Your own pictures:** put any picture on the car, move it with a click in 3D. For the game it is built from shapes
- **Arrange:** layers, groups, masks, align, distribute, snap, copy between sides
- **See:** every change at once on a 3D car
- **Export:** for the game, as SVG, or straight into saves of the Microsoft Store version (FH3, FH4, FH5, FM7) and of Azimuth (FH2, FH3, FM5, FM6)

Sides you do not change stay the same byte for byte. Before writing, the app reads the new file back and compares it. Liveries locked by their creator are not opened.

## Wheel Maker

![Wheel Maker](docs/pictures/wheel-maker.png)

Turns a wheel model from FBX, OBJ or GLB into a replacement for a stock Forza Horizon 6 rim. It finds the axis, splits the wheel into zones, adds finishes, logos, engravings and baked shadows, and composes the menu picture with your own text.

The list names all 527 rims of Forza Horizon 6. With the game folders set, the rims of Forza Horizon 5 and 6 open in 3D, and one of Forza Horizon 5 can become a new rim for 6.

## Assistant

![Assistant](docs/pictures/assistant.png)

Chat with Claude, Codex or Gemini, or give them a list of tasks for your mod. The page starts the command line program of the provider with your own account; Torqsmith stores no keys. Connect an Obsidian vault, and chats, tasks and saved files are kept there as notes. The picture shows an example.

> [!NOTE]
> What you write and the files the assistant reads are sent to that provider. It only changes files if you allow it.

## Car database and saves

| Tool | Purpose |
| :-- | :-- |
| Car Editor | Prices, engine swaps, power, rims, tires, suspension, widebody kits |
| DB Browser | All tables, with search, filters and SQL |
| Merge Database | Carries your changes over to a new version of the game |
| Save Editor | Credits, skill points, wheelspins, settings and garage of a decrypted FH6 save or an FH2 save of Azimuth |
| Animation Swap | Door, hood, wing and suspension animations from another car |

> [!WARNING]
> Online play with changed saves or databases can lead to a ban. Keep copies of your originals.

## All tools

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/carbin-editor.png" alt="Carbin Editor"><br><b>Carbin Editor</b><br>Parts, models, paths and weather flags of a car</td>
<td width="50%" valign="top"><img src="docs/pictures/modelbin-editor.png" alt="Modelbin Editor"><br><b>Modelbin Editor</b><br>Meshes, materials and LOD flags</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lights-editor.png" alt="Lights Editor"><br><b>Lights Editor</b><br>The lamps of a car and their presets, value by value</td>
<td width="50%" valign="top"><img src="docs/pictures/home.png" alt="Everything in one app"><br><b>Everything in one app</b><br>Search, recent files and your pinned tools</td>
</tr>
</table>

| Tool | Purpose |
| :-- | :-- |
| Manufacturer Colors | Factory paint colors |
| Physics Definition Creator | Collision shapes |
| Modelbin Creator | Builds modelbins from FBX, OBJ and GLB, and calculates lower levels of detail |
| Conversion Tool | Converts cars and models between games, copies missing materials along and adds the vertex data the shaders need |
| Swatchbin Editor | Views, creates and replaces textures (BC1, BC3, BC4, BC5, BC7), also single sides of a cube map or slices of a volume |
| Material Extractor, Materials & Shaders, FXB Editor | Materials, shader values and effects |
| Mod Validator | Finds errors before the game does, with a solution for each |
| Zip Viewer | Opens, unpacks and builds the ZIPs of the game, also with LZX |
| Texture Baker, Batch Tool, Backups | Normal maps from fine models, many files at once, and every copy the app made |
| BXML Editor, Car Scene XML, String Tables | XML and text files |

## Games and files

The model formats are tested for Forza Motorsport 5, 6, 7 and 2023 and for Forza Horizon 2, 3, 4, 5 and 6.

| File | What it holds | Read | Write |
| --- | --- | --- | --- |
| Car `.zip` | A whole car | yes, also LZX | yes, also LZX |
| `.minizip` | Archives of the open world | yes | no |
| `.modelbin` | Meshes, materials, bones | yes | yes |
| `.carbin` | Which parts a car consists of | yes | yes |
| `.swatchbin`, `.dds` | Textures | yes, PC and Xbox One | yes, PC and Xbox One |
| `.materialbin`, `.fxb` | Materials and effects | yes | yes |
| `lights.bin`, `lightpresets.bin` | Lamps of a car | yes | yes |
| `manufacturercolors.bin` | Factory paints | yes | yes |
| `physicsdefinition.bin` | Collision shapes | yes | yes |
| `.bxml`, `.xml`, `.str` | Settings and texts | yes | yes |
| `C_group`, `.3so` | Vinyl groups | yes | yes |
| `C_livery` | Livery of a whole car | yes | yes |
| `.clipd`, `.skeld` | Animations and skeletons | yes, see limits | yes, see limits |
| `.gr2` | Animations | yes, see limits | no |
| `.slt`, `.sqlite`, `.db` | Car database, decrypted | yes | yes |
| `C_ProfileData` | Save of FH6, decrypted | yes | yes |
| `commit` with `data` | Save of FH2 (Azimuth) | yes | yes |
| `.fbx`, `.obj`, `.glb` | Models of 3D programs | yes | yes |

## Your files are safe

- Before the app writes over a file it makes a backup in its settings folder. If the backup fails, nothing is written.
- The Light Editor and the Wheel Maker always make a new file.
- Everything happens on your computer. The app goes online only for the update check. The Assistant starts a program of its provider, which sends your questions and the files it reads.

## Shortcuts and command line

Cmd+K (Ctrl+K on Windows and Linux) searches tools and files, F1 shows all shortcuts.

```text
torqsmith [FILE]                         open the window
torqsmith --info FILE                    list models, meshes and textures
torqsmith --export-obj OUT.obj FILE      export the visible model
torqsmith --render OUT.png FILE [SCENE]  save a picture of the 3D view
torqsmith --extract FOLDER FILE.zip      unpack a car archive
```

`TORQSMITH_CAMERA=yaw,pitch,distance,x,y,z` and `TORQSMITH_SIZE=width,height` set the view of `--render`. The close-ups on this page were made this way.

## Known limits

> [!NOTE]
> This is a beta. What has not been tested is written here openly.

- **Other games:** nothing has been tried inside GTA, Assetto Corsa, BeamNG.drive, ETS 2, ATS, Minecraft, Garry's Mod, Arma 3, DayZ or Cyberpunk 2077 yet. Values for driving are converted by experience and need tuning.
- **New in 0.10.0:** the Game Tuner, Forza Characters, the Mod Maker, the Map Maker, the animations and the GTA 6 page for clothes, movements and sounds have not been tried inside the games. The GTA 6 page has not been run with a copy of the game at all. Forza Characters has not been checked against a character file of the game.
- Maps of GTA 5 open and save as text (`.ymap.xml`), not as binary `.ymap`. Animations for GTA 5 (`.ycd`), maps for GTA 4 and archives for Cyberpunk 2077 cannot be written yet.
- Engine sounds are simple loops made by the app, not recordings.

- Tested with one complete car mod of Forza Horizon 6 and with files the original C# program made for nine games, not yet with a wide range of real game files.
- The 3D Viewer does not run the shaders of the game. It draws surfaces from their textures and values, so the picture comes close to the game but is not identical.
- Encrypted files straight from the game folder cannot be read.
- Encrypted saves and databases have to be decrypted with the original Forza Mod Tool on Windows first, and encrypted there again.
- ZIPs with method 22 are encrypted with keys of the game. Torqsmith contains no keys, so it cannot open them.
- Xbox textures: a new picture needs an existing Xbox texture, whose size and format it takes over.
- Car liveries, damage and the lights of own lamp models have only been tested with files made for that purpose, not with files of the game or in the game.
- Liveries can be saved straight into saves of the Microsoft Store version and of Azimuth. The saves of FH6 and of the Steam versions are not publicly described; use *Export for the game* there.
- For packed `.gr2` files of consoles, the app tries every known byte order. If none gives readable data, it says so.
- The Save Editor, saving into a save of the game, the Conversion Tool's copying of materials, packed `.gr2` files and Xbox textures have only been tested with files made for that purpose.
- Auto Carbin chooses the part of a new model by its file name, so check it.
- The Assistant follows the documentation of the three programs, but has not been tried with a real account yet.
- The Conversion Tool cannot convert shaders. A material whose shader is missing in the target game is replaced by the most similar one there, and the log says so.
- The Linux and Windows packages are built on a Mac. The tests also run on Linux and Windows computers of GitHub, but nobody has used the window on a real PC with these systems yet. Please tell how it goes.
- The Windows program has no certificate, so SmartScreen warns before the first start. The window is not transparent there.
- The scripts for San Andreas were run in a test with replaced game functions, not in the game. The character browser was tested with files made for that purpose.
- The Mac app has no Apple certificate, so macOS asks before the first start.

## For developers

The complete source code is in this repository: about 155,000 lines of Rust of its own and a small C++ bridge for animations. Nothing is loaded from elsewhere at run time and there are no closed parts.

### Build it yourself

You need [Rust](https://rustup.rs). On a Mac also the Xcode Command Line Tools, on Linux a C compiler, on Windows the C++ build tools of Visual Studio.

```bash
git clone https://github.com/Justyyin/Torqsmith.git
```

```bash
cd Torqsmith
```

Mac:

```bash
./mac/build.sh
```

Linux:

```bash
./linux/build.sh
```

Windows:

```bash
powershell -ExecutionPolicy Bypass -File windows/build.ps1
```

The result is in `dist`. Tests: `cargo test`. Without a window: `torqsmith --help`.

### How it fits together

```mermaid
flowchart LR
    mac["mac"] --> viewer
    windows["windows"] --> viewer
    linux["linux"] --> viewer["core/viewer<br>window, pages, 3D view"]
    viewer --> formats["core/formats<br>file formats"]
    viewer --> gamedb["core/gamedb<br>car database"]
    viewer --> livery["core/livery<br>liveries"]
    viewer --> gta6["core/gta6<br>GTA VI"]
    viewer --> acl["core/acl<br>animations"]
```

<details>
<summary><b>Folders</b></summary>

| Folder | Content |
| --- | --- |
| `core/formats` | File formats: reading, writing, converting, checking. Knows no window and no graphics card |
| `core/gamedb` | The car database: browsing, changing, merging |
| `core/livery` | Liveries and vinyl groups (AGPL-3.0) |
| `core/gta6` | The engine for GTA VI, with code of other projects in `vendor` (GPL-3.0) |
| `core/acl` | Reads compressed animations (C++, MIT) |
| `core/viewer` | Window, pages, 3D view, command line, help texts |
| `mac`, `linux`, `windows` | Small start programs with what differs between the systems, and the packaging |
| `tools/reference` | Makes the test files with the original C# code |

`mac`, `linux` and `windows` use `core/viewer`, which uses the other parts. Never the other way round. That is why the formats can be used in other programs too.

</details>

<details>
<summary><b>The way of a car through the program</b></summary>

1. `formats/zip.rs` opens the archive and unpacks single files, including LZX.
2. `formats/scene.rs` looks for the `.carbin`, reads which models belong to the car (`carbin.rs`) and where they sit.
3. `formats/bundle.rs` opens the container of each `.modelbin`; `model.rs` reads meshes and bones, `material.rs` the surfaces.
4. `viewer/loader.rs` loads the textures on several threads, so the window stays usable.
5. `viewer/view.rs` decides what is visible, `render.rs` draws it with wgpu, `shader.wgsl` does light, reflection and weather.
6. On saving, `edit.rs` and `formats/transform.rs` change only the bytes that belong to the change.

</details>

<details>
<summary><b>Where to find what</b></summary>

| You want to change | Look here |
| --- | --- |
| Look of the app, colors, buttons | `viewer/src/theme.rs` |
| Undo, dialogs, input fields for all pages | `viewer/src/kit.rs` |
| Menu, search words, which tool opens which file | `viewer/src/data.rs` |
| Scenes and weather | `viewer/src/view.rs`, `shader.wgsl` |
| Update.md and Error.md | `viewer/src/journal.rs` |
| Auto Carbin | `formats/src/autocarbin.rs`, `viewer/src/carbin_auto.rs` |
| Assistant and Obsidian | `viewer/src/assistant.rs`, `assistant_page.rs`, `vault.rs` |
| Light Editor | `viewer/src/neon_page.rs` and folder `neon_page`, `formats/src/neon.rs`, `stardots.rs`, `lamps.rs` |
| Livery files | `livery/src/game.rs` (vinyl group), `car.rs` (whole car), `project.rs` (`.3so`) |
| Livery on the car | `livery/src/sides.rs`, `viewer/src/livery_car.rs` |
| Animations | `formats/src/animation.rs`, `viewer/src/motion_panel.rs` |
| Conversion between games | `formats/src/convert.rs` |
| Mods for other games | `formats/src/games`, `gtav`, `gtaiv`, `gtasa`, `viewer/src/games` |
| Car studios, physics and lights | `viewer/src/studio`, `formats/src/games/drive.rs`, `sound.rs` |
| Forza Mods | `viewer/src/forza_mods.rs` |
| Mod manager for San Andreas and MTA | `viewer/src/gtasa/mods.rs` |
| What differs between the systems | `viewer/src/system.rs` |
| Updates | `viewer/src/update.rs` |

</details>

<details>
<summary><b>Rules the code follows</b></summary>

- **One description for both directions.** `formats/codec.rs` describes many formats once and uses that for reading and writing, so the two cannot drift apart.
- **Unknown data stays.** What the program does not understand is kept and written back unchanged.
- **Broken files give an error, not a crash.** Every read checks the length first.
- **No pretending.** Functions that do not exist yet are visible but switched off.

</details>

<details>
<summary><b>Add a page</b></summary>

1. Write a type that implements `ToolPage` from `kit.rs`: `show` draws the page, `open` takes a file.
2. Add it to `tool` in `app.rs` and to `TOOLS` in `data.rs`.
3. `page_tests.rs` then draws it without a window. With `TORQSMITH_PICTURES=folder` you get a picture of every page.

</details>

<details>
<summary><b>Tests</b></summary>

```bash
cargo test --workspace
```

More than 1000 tests run without the game. The sample files in `core/formats/tests/data` contain no game data; the original C# program wrote them, and the tests compare both programs with each other.

</details>

## Questions

<details>
<summary><b>Windows warns about an unknown publisher.</b></summary>

The program has no paid certificate. Click *More info* and *Run anyway*. You only do this once.

</details>

<details>
<summary><b>macOS says the developer cannot be checked.</b></summary>

Open *System Settings > Privacy & Security* and click *Open Anyway*. You only do this once.

</details>

<details>
<summary><b>A file is reported as encrypted.</b></summary>

Files straight from the game folder often are, and stay closed. Use the files of a mod.

</details>

<details>
<summary><b>The livery lies wrong on the car.</b></summary>

Use the car ZIP of the game: its folder `LiveryMasks` tells where each side belongs. Other models are only covered roughly.

</details>

<details>
<summary><b>A saved car does not show in the game.</b></summary>

Check it with the *Mod Validator* and keep the name of the original file.

</details>

<details>
<summary><b>Something is broken or missing.</b></summary>

Please open an [issue](https://github.com/Justyyin/Torqsmith/issues/new/choose) with the game, the file name and what you did. Please do not attach game files.

</details>

## Credits and licenses

Torqsmith is developed by [Justyn](https://github.com/Justyyin) · [justyin-dev.de](https://justyin-dev.de/)

It builds on the work of others: ForzaTech Studio by D3FEKT, ForzaTools by Nenkai, research by Doliman100, tests by DYXiCZ, the [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) by JXRDN and Draff and [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) by Arstz. Details are in [third-party.txt](core/viewer/assets/third-party.txt).

- `core/gta6` is under the GPL-3.0. The license files of the code it uses lie in [core/gta6/vendor](core/gta6/vendor) and in every package.
- The rest of the code is under the [MIT License](LICENSE), except `core/livery` and `livery_page.rs` and `livery_car.rs` in `core/viewer/src`, which are under the [AGPL-3.0](core/livery/LICENSE).
- The finished app contains all of them and is therefore passed on under the AGPL-3.0.

Forza, Forza Horizon and Forza Motorsport are trademarks of Microsoft. All other names of games belong to their owners. Torqsmith is not affiliated with any of them.
