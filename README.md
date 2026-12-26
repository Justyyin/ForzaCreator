<p align="center"><img src="docs/pictures/banner.png" alt="ForzaCreator" width="100%"></p>

<p align="center"><b>English</b> &nbsp;·&nbsp; <a href="README.de.md">Deutsch</a></p>

<p align="center">
<a href="https://github.com/Justyyin/ForzaCreator/releases/latest"><img src="https://img.shields.io/github/v/release/Justyyin/ForzaCreator?style=flat-square&color=0a84ff&label=version" alt="Version"></a>
<img src="https://img.shields.io/badge/macOS-12%2B-48484c?style=flat-square&logo=apple&logoColor=white" alt="macOS 12%2B">
<img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20ARM64-48484c?style=flat-square&logo=linux&logoColor=white" alt="Linux x86__64 %7C ARM64">
<img src="https://img.shields.io/badge/Rust-open%20source-48484c?style=flat-square&logo=rust&logoColor=white" alt="Rust open source">
<a href="#credits-and-licenses"><img src="https://img.shields.io/badge/license-MIT%20%2B%20AGPL--3.0-48484c?style=flat-square" alt="license MIT %2B AGPL--3.0"></a>
</p>

<p align="center"><b><a href="https://github.com/Justyyin/ForzaCreator/releases/latest/download/ForzaCreator-macos.zip">Download for Mac</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/ForzaCreator/releases/latest/download/forzacreator-linux-x86_64.tar.gz">Linux x86_64</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/ForzaCreator/releases/latest/download/forzacreator-linux-aarch64.tar.gz">Linux ARM64</a></b> &nbsp;·&nbsp; <a href="https://github.com/Justyyin/ForzaCreator/releases">All versions</a></p>

ForzaCreator opens cars, models, textures, lights, liveries and car databases of the Forza games, shows them in 3D, changes them and writes them back. One app, more than 30 tools, no installation of anything else. It is the Rust rebuild of ForzaTech Studio EXT.

> [!IMPORTANT]
> This is an unofficial fan project. It is not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios or Microsoft. It contains no game files, no keys and does not decrypt anything. You need your own copy of the game. Mods can violate its terms of service, you use them at your own risk, I used Claude Code for it!

## Contents

| Start | Tools | Details |
| :-- | :-- | :-- |
| [New in 0.6.0](#new-in-060) | [Projects and notes](#projects-and-notes) | [Games and files](#games-and-files) |
| [Install](#install) | [3D Viewer](#3d-viewer) | [Your files are safe](#your-files-are-safe) |
| [Your first mod](#your-first-mod) | [Light Editor](#light-editor) · [Lamps and paints](#lamps-displays-and-paints) · [Livery](#livery) · [Wheel Maker](#wheel-maker) | [Shortcuts and command line](#shortcuts-and-command-line) |
| [Questions](#questions) | [Assistant](#assistant) · [Car database](#car-database-and-saves) | [Known limits](#known-limits) |
| [Credits and licenses](#credits-and-licenses) | [All tools](#all-tools) | [For developers](#for-developers) |

## New in 0.6.0

Checked with a complete, real Forza Horizon 6 car mod: a Porsche 911 Turbo S with 103 models and 105 textures. Every model and texture that is read and written again without changes comes out byte for byte the same. All pictures of cars on this page show it.

| | |
| :-- | :-- |
| **Real surfaces** | Carbon, forged carbon, leather, metal, tires, brake discs, logos and emblems, drawn with the roughness, relief and alpha textures of the car. |
| **Carbon or forged carbon?** | Click a part, and the 3D Viewer says what it is made of and which textures it uses. |
| **Xbox textures** | Cube maps, volumes and lists of pictures can be opened and replaced one by one. |
| **Auto Carbin** | Never removes entries of a car, so paint values stay. |
| **Animations** | The page says which bones a clip moves, and when no part hangs on them. |
| **Tidier menu** | Update stands in the list. Help, Support and Change Logs are in the settings. |

The full list is in the [change log](core/viewer/assets/docs/changelogs.md).

## Install

<table>
<tr>
<td width="50%" valign="top">

**Mac** · macOS 12 or later, Apple and Intel

1. Download [ForzaCreator-macos.zip](https://github.com/Justyyin/ForzaCreator/releases/latest/download/ForzaCreator-macos.zip) and open it.
2. Move the app to *Applications*.
3. Open it once, then allow it under *System Settings > Privacy & Security > Open Anyway*. The app has no paid Apple certificate.

[More about the Mac version](MacOS%20ForzaCreator)

</td>
<td width="50%" valign="top">

**Linux** · glibc 2.28 or later, Vulkan or OpenGL

1. Download the package for [x86_64](https://github.com/Justyyin/ForzaCreator/releases/latest/download/forzacreator-linux-x86_64.tar.gz) or [ARM64](https://github.com/Justyyin/ForzaCreator/releases/latest/download/forzacreator-linux-aarch64.tar.gz).
2. Unpack it.
3. Run `./install.sh` in the folder. No root needed.

[More about the Linux version](Linux%20ForzaCreator)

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
> Drop any file on the window and it opens in the right tool. Cmd+K (Ctrl+K on Linux) finds every tool and recent file.

## Projects and notes

![Projects](docs/pictures/projects.png)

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

![Auto Carbin](docs/pictures/auto-carbin.png)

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

![Animation](docs/pictures/animation.png)

Open a car first, then *Settings > Animation > Open animation*. `.clipd` and `.gr2` hold the movement, `.skeld` the skeleton. The page tells how many tracks found a bone of the car which bones the clip moves, and lets you play, stop, repeat and slow down. The picture shows the rev counter of the car running with its own animation.

</details>

## Light Editor

![Light Editor](docs/pictures/light-editor.png)

Cockpit lights, single lights and strips on a car, with colors, gradients and patterns. The colors of the car's own lamps can be changed too. You always get a new ZIP; the original stays as it was.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lamps.png" alt="Lamps"><br><b>Lamps</b><br>Working beams for headlights and taillights you built yourself. They are copies of the car's own lights and switch with them.</td>
<td width="50%" valign="top"><img src="docs/pictures/star-dots.png" alt="Star dots"><br><b>Star dots</b><br>A starlight roof, your logo in dots, or both. The result is an OBJ for the Modelbin Creator.</td>
</tr>
</table>

## Lamps, displays and paints

New after 0.6.0. Each page changes one thing of a car, shows it in 3D and saves it into the car. The files are written and read back correctly, but have not been tried in the game yet.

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
- **Your own pictures:** put any picture on the car, move it with a click in 3D. For the game it is built from shapes (new after 0.6.0)
- **Arrange:** layers, groups, masks, align, distribute, snap, copy between sides
- **See:** every change at once on a 3D car
- **Export:** for the game, as SVG, or straight into saves of the Microsoft Store version (FH3, FH4, FH5, FM7) and of Azimuth (FH2, FH3, FM5, FM6)

Sides you do not change stay the same byte for byte. Before writing, the app reads the new file back and compares it. Liveries locked by their creator are not opened.

## Wheel Maker

![Wheel Maker](docs/pictures/wheel-maker.png)

Turns a wheel model from FBX, OBJ or GLB into a replacement for a stock Forza Horizon 6 rim. It finds the axis, splits the wheel into zones, adds finishes, logos, engravings and baked shadows, and composes the menu picture with your own text.

The list names all 527 rims of Forza Horizon 6. With the game folders set, the rims of Forza Horizon 5 and 6 open in 3D, and one of Forza Horizon 5 can become a new rim for 6 (new after 0.6.0).

## Assistant

![Assistant](docs/pictures/assistant.png)

Chat with Claude, Codex or Gemini, or give them a list of tasks for your mod. The page starts the command line program of the provider with your own account; ForzaCreator stores no keys. Connect an Obsidian vault, and chats, tasks and saved files are kept there as notes. The picture shows an example.

> [!NOTE]
> What you write and the files the assistant reads are sent to that provider. It only changes files if you allow it.

## Car database and saves

![Save Editor](docs/pictures/save-editor.png)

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

Cmd+K (Ctrl+K on Linux) searches tools and files, F1 shows all shortcuts.

```text
forzacreator [FILE]                         open the window
forzacreator --info FILE                    list models, meshes and textures
forzacreator --export-obj OUT.obj FILE      export the visible model
forzacreator --render OUT.png FILE [SCENE]  save a picture of the 3D view
forzacreator --extract FOLDER FILE.zip      unpack a car archive
```

`FORZACREATOR_CAMERA=yaw,pitch,distance,x,y,z` and `FORZACREATOR_SIZE=width,height` set the view of `--render`. The close-ups on this page were made this way.

## Known limits

> [!NOTE]
> This is a beta. What has not been tested is written here openly.

- Tested with one complete car mod of Forza Horizon 6 and with files the original C# program made for nine games, not yet with a wide range of real game files.
- The 3D Viewer does not run the shaders of the game. It draws surfaces from their textures and values, so the picture comes close to the game but is not identical.
- Encrypted files straight from the game folder cannot be read.
- Encrypted saves and databases have to be decrypted with the original Forza Mod Tool on Windows first, and encrypted there again.
- ZIPs with method 22 are encrypted with keys of the game. ForzaCreator contains no keys, so it cannot open them.
- Xbox textures: a new picture needs an existing Xbox texture, whose size and format it takes over.
- Car liveries, damage and the lights of own lamp models have only been tested with files made for that purpose, not with files of the game or in the game.
- Liveries can be saved straight into saves of the Microsoft Store version and of Azimuth. The saves of FH6 and of the Steam versions are not publicly described; use *Export for the game* there.
- For packed `.gr2` files of consoles, the app tries every known byte order. If none gives readable data, it says so.
- The Save Editor, saving into a save of the game, the Conversion Tool's copying of materials, packed `.gr2` files and Xbox textures have only been tested with files made for that purpose.
- Auto Carbin chooses the part of a new model by its file name, so check it.
- The Assistant follows the documentation of the three programs, but has not been tried with a real account yet.
- The Conversion Tool cannot convert shaders. A material whose shader is missing in the target game is replaced by the most similar one there, and the log says so.
- The Linux packages were built on a Mac and have not been started on a real Linux computer yet.
- The Mac app has no Apple certificate, so macOS asks before the first start.

## For developers

The complete source code is in this repository: about 70,000 lines of Rust and a small C++ bridge for animations. Nothing is loaded from elsewhere at run time and there are no closed parts.

### Build it yourself

You need [Rust](https://rustup.rs). On a Mac also the Xcode Command Line Tools, on Linux a C compiler.

```bash
git clone https://github.com/Justyyin/ForzaCreator.git
```

```bash
cd ForzaCreator
```

Mac:

```bash
./mac/build.sh
```

Linux:

```bash
./linux/build.sh
```

The result is in `dist`. Tests: `cargo test`. Without a window: `forzacreator --help`.

### How it fits together

```mermaid
flowchart LR
    mac["mac"] --> viewer
    linux["linux"] --> viewer["core/viewer<br>window, pages, 3D view"]
    viewer --> formats["core/formats<br>file formats"]
    viewer --> gamedb["core/gamedb<br>car database"]
    viewer --> livery["core/livery<br>liveries"]
    viewer --> acl["core/acl<br>animations"]
```

<details>
<summary><b>Folders</b></summary>

| Folder | Content |
| --- | --- |
| `core/formats` | File formats: reading, writing, converting, checking. Knows no window and no graphics card |
| `core/gamedb` | The car database: browsing, changing, merging |
| `core/livery` | Liveries and vinyl groups (AGPL-3.0) |
| `core/acl` | Reads compressed animations (C++, MIT) |
| `core/viewer` | Window, pages, 3D view, command line, help texts |
| `mac`, `linux` | Small start programs with what differs between the systems, and the packaging |
| `tools/reference` | Makes the test files with the original C# code |

`mac` and `linux` use `core/viewer`, which uses the other parts. Never the other way round. That is why the formats can be used in other programs too.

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
3. `page_tests.rs` then draws it without a window. With `FORZACREATOR_PICTURES=folder` you get a picture of every page.

</details>

<details>
<summary><b>Tests</b></summary>

```bash
cargo test --workspace
```

More than 170 tests run without the game. The sample files in `core/formats/tests/data` contain no game data; the original C# program wrote them, and the tests compare both programs with each other.

</details>

## Questions

<details>
<summary><b>Will there be a Windows version?</b></summary>

No. ForzaCreator is made for Mac and Linux only, and a Windows version is not planned.

</details>

<details>
<summary><b>macOS says the developer cannot be checked.</b></summary>

Open *System Settings > Privacy & Security* and click *Open Anyway*. You only do this once.

</details>

<details>
<summary><b>A file is reported as encrypted.</b></summary>

Files straight from the game folder often are. ForzaCreator does not decrypt anything.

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

Please open an [issue](https://github.com/Justyyin/ForzaCreator/issues/new/choose) with the game, the file name and what you did. Please do not attach game files.

</details>

## Credits and licenses

ForzaCreator is developed by [Justyn](https://github.com/Justyyin) · [justyin-dev.de](https://justyin-dev.de/)

It builds on the work of others: ForzaTech Studio by D3FEKT, ForzaTools by Nenkai, research by Doliman100, tests by DYXiCZ, the [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) by JXRDN and Draff and [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) by Arstz. Details are in [third-party.txt](core/viewer/assets/third-party.txt).

- The code is under the [MIT License](LICENSE), except `core/livery` and `livery_page.rs` and `livery_car.rs` in `core/viewer/src`, which are under the [AGPL-3.0](core/livery/LICENSE).
- The finished app contains both and is therefore passed on under the AGPL-3.0.

Forza, Forza Horizon and Forza Motorsport are trademarks of Microsoft.
