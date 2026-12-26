<p align="center"><img src="core/viewer/assets/icon.png" width="128" alt="ForzaCreator logo"></p>
<h1 align="center">ForzaCreator</h1>
<p align="center">Tools for Forza Horizon and Forza Motorsport files, for Mac and Linux.<br><a href="README.de.md">Deutsch</a> · <a href="https://github.com/Justyyin/ForzaCreator/releases">Download</a></p>

![Neon Light](docs/pictures/neon-light.png)

ForzaCreator opens cars, models, textures, lights, liveries and car databases of the Forza games, shows them in 3D, changes them and writes them back. It is the Rust rebuild of ForzaTech Studio EXT.

> [!IMPORTANT]
> This is an unofficial fan project. It is not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios or Microsoft. It contains no game files, no keys and does not decrypt anything. You need your own copy of the game. Mods can violate its terms of service; you use them at your own risk.

**Contents:** [Install](#install) · [What it can do](#what-it-can-do) · [Games and files](#games-and-files) · [Your files are safe](#your-files-are-safe) · [Shortcuts and command line](#shortcuts-and-command-line) · [Known limits](#known-limits) · [Build it yourself](#build-it-yourself) · [The source code](#the-source-code) · [Questions](#questions) · [Credits and licenses](#credits-and-licenses)

## Install

| System | Folder | Package |
| --- | --- | --- |
| Mac, macOS 12 or later, Apple and Intel | [MacOS ForzaCreator](MacOS%20ForzaCreator) | `ForzaCreator-macos.zip` |
| Linux, x86_64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-x86_64.tar.gz` |
| Linux, ARM64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-aarch64.tar.gz` |

Each folder has its own instructions.

## What it can do

Everything below is part of one app. Drop a file anywhere on the window and it opens in the right tool.

### 3D Viewer
![3D Viewer](docs/pictures/3d-viewer.png)

- Opens car ZIPs, unpacked folders, `.modelbin`, `.carbin`, FBX, OBJ and GLB.
- Eight scenes: Dark, Sunset, Day, Overcast, Night, Studio, Winter and Neon. Sky, horizon, ground, grid, reflection, sun, shadow and tone can be changed one by one.
- Fog, rain, falling snow and snow on the ground. Snow never lies on the car.
- Moves, turns and scales parts and saves them into the files, with undo. Exploded view, UV maps, wireframe, normals, LODs, skeleton, locators, lights and collision shapes.
- Shows the damaged shape of parts, the tires and the factory paints of a car.
- Splits the view: original next to your changes, or top, front and side at once.
- Exports FBX, GLB, OBJ and PNG.

![Winter scene](docs/pictures/winter.png)

**How to:** click *Open* and choose a car ZIP. Drag to turn the view, hold Shift and drag to move it, scroll to zoom. Click a part to select it and change it with the buttons at the top left. *Settings* on the right holds scene, light, weather and animation. *Save* writes your changes into the files.

#### Animations
![Animation](docs/pictures/animation.png)

Open a car first, then *Settings > Animation > Open animation*. `.clipd` and `.gr2` hold the movement, `.skeld` the skeleton. The page tells how many tracks found a bone of the car and lets you play, stop, repeat and slow down.

### Neon Light
![Neon Light](docs/pictures/neon-light.png)

Underglow with one click, strips that follow the body, single lights, gradients and patterns. Changes the colors of the car's own lamps too.

1. Click *Open car* and choose a car ZIP that contains `Lights.bin` and `LightPresets.bin`.
2. Click *Underglow*. Four strips appear and are selected.
3. Choose color, brightness and glow on the right.
4. Click *Save car*. You get a new ZIP; the original stays as it was.

#### Star dots
![Star dots](docs/pictures/star-dots.png)

Covers a roof or any other surface with small dots, as a starry sky, as a logo or both. The result is an OBJ. Turn it into a modelbin with the Modelbin Creator, add it to the car with the Carbin Editor and give it a glowing material.

#### Lamps
![Lamps](docs/pictures/lamps.png)

Gives working light to a headlight or taillight model you built yourself. The lights are copies of the car's own and switch with them. Choose the lamp to copy from, choose your model, click the outer face of the lamp and set how it aims.

### Livery
![Livery](docs/pictures/livery.png)

Opens and saves vinyl groups (`C_group`), the liveries of whole cars (`C_livery`) and `.3so` projects, with layers, groups, masks and transforms. Turns pictures into shapes, fills outlines and areas, changes the paint, and starts new liveries for eight games.

1. Click *Open* and choose the file `C_livery` or `C_group` of the game, or a `.3so` project.
2. With a whole car, choose the side with *Side*.
3. Click *3D preview on the car*, then *Open car*. The car shows every change while you draw.
4. Click *Export for the game* and choose an empty folder, or *Save of the game* to put the livery straight into a save of the Microsoft Store version (FH3, FH4, FH5, FM7) or of the Azimuth emulator (FH2, FH3, FM5, FM6). The app keeps a backup of the save index next to it.

Sides you do not change stay byte for byte as they were. Before a file is written, the app reads it back and compares it; if something does not match, nothing is saved. Liveries locked by their creator are not opened.

### Wheel Maker
![Wheel Maker](docs/pictures/wheel-maker.png)

Turns a wheel model from FBX, OBJ or GLB into a replacement for a stock Forza Horizon 6 rim: finds the axis, splits it into zones, adds finishes, logos, engravings and baked shadows, and draws the menu picture.

1. Add your wheel and check in the preview that it looks outwards.
2. Pick the stock rim it replaces.
3. Look through the zones: rim, lip, hub, lugs and so on.
4. Convert. You get a ZIP with the name of the stock rim.

### Editors
![Carbin Editor](docs/pictures/carbin-editor.png)
![Modelbin Editor](docs/pictures/modelbin-editor.png)
![Lights Editor](docs/pictures/lights-editor.png)

| Tool | Purpose |
| --- | --- |
| Carbin Editor | Parts, models, paths and weather flags of a car |
| Lights Editor | Head, tail and brake lights with their presets |
| Manufacturer Colors | Factory paint colors |
| Physics Definition Creator | Collision shapes |
| Modelbin Editor | Meshes, materials and LOD flags |
| Modelbin Creator | Builds modelbins from FBX, OBJ and GLB |
| Conversion Tool | Converts cars and models between games, copies missing materials along and adds the vertex data the shaders need |
| Swatchbin Editor | Views, creates and replaces textures (BC1, BC3, BC4, BC5, BC7) |
| Material Extractor, Materials & Shaders, FXB Editor | Materials, shader values and effects |
| Mod Validator | Finds errors before the game does |
| Zip Viewer | Opens, unpacks and builds the ZIPs of the game, also with LZX |
| Car Editor, DB Browser, Merge Database | The car database: prices, engine swaps, power, wheels, tires, suspension, widebody kits, SQL, and carrying mods over to a new game version |
| Save Editor | Credits, skill points, wheelspins, settings and garage of a decrypted FH6 save or an FH2 save of Azimuth |
| BXML Editor, Car Scene XML, String Tables | XML and text files |

### Save Editor
![Save Editor](docs/pictures/save-editor.png)

Open a decrypted `C_ProfileData` of FH6 or the `User_` folder of an FH2 save, change the values and click *Save a copy*. The original is never changed. Online play with changed saves can lead to a ban.

### Updates
Once a day the app asks GitHub for the version number of the latest release. If there is a newer one it asks you, loads the package, checks its SHA-256 and replaces itself. You can switch this off on the Update page. Nothing about you or your files is sent.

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
| `.clipd`, `.skeld`, `.gr2` | Animations | yes, see limits | no |
| `.slt`, `.sqlite`, `.db` | Car database, decrypted | yes | yes |
| `C_ProfileData` | Save of FH6, decrypted | yes | yes |
| `commit` with `data` | Save of FH2 (Azimuth) | yes | yes |
| `.fbx`, `.obj`, `.glb` | Models of 3D programs | yes | yes |

## Your files are safe

- Before the app writes over a file it makes a backup in its settings folder. If the backup fails, nothing is written.
- Neon Light and the Wheel Maker always make a new file.
- Everything happens on your computer. The app goes online only for the update check.

## Shortcuts and command line

Cmd+K (Ctrl+K on Linux) searches tools and files, F1 shows all shortcuts.

```text
forzacreator [FILE]                         open the window
forzacreator --info FILE                    list models, meshes and textures
forzacreator --export-obj OUT.obj FILE      export the visible model
forzacreator --render OUT.png FILE [SCENE]  save a picture of the 3D view
forzacreator --extract FOLDER FILE.zip      unpack a car archive
```

## Known limits

- Tested with files made by the original C# program for nine games, not yet with a wide range of real game files.
- Encrypted files straight from the game folder cannot be read.
- Encrypted saves and databases have to be decrypted with the original Forza Mod Tool on Windows first, and encrypted there again.
- ZIPs with method 22 cannot be read; nobody has described the format.
- Xbox textures: cube maps, volumes and textures with several layers cannot be read. A new picture needs an existing Xbox texture, whose size and format it takes over.
- Car liveries, animations, damage and the lights of own lamp models have only been tested with files made for that purpose, not with files of the game or in the game.
- Liveries can be saved straight into saves of the Microsoft Store version and of Azimuth. The saves of FH6 and of the Steam versions are not publicly described; use *Export for the game* there.
- For packed `.gr2` files of consoles, the app tries every known byte order. If none gives readable data, it says so.
- The Save Editor, saving into a save of the game, the Conversion Tool's copying of materials, packed `.gr2` files and Xbox textures have only been tested with files made for that purpose.
- The Conversion Tool cannot convert shaders. A material whose shader is missing in the target game is replaced by the most similar one there, and the log says so.
- The Linux packages were built on a Mac and have not been started on a real Linux computer yet.
- The Mac app has no Apple certificate, so macOS asks before the first start.

## Build it yourself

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

## The source code

The complete source code is open and in this repository: about 41,000 lines of Rust and a small C++ bridge for animations. Nothing is loaded from elsewhere at run time and there are no closed parts.

### Structure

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

### The way of a car through the program

1. `formats/zip.rs` opens the archive and unpacks single files, including LZX.
2. `formats/scene.rs` looks for the `.carbin`, reads which models belong to the car (`carbin.rs`) and where they sit.
3. `formats/bundle.rs` opens the container of each `.modelbin`; `model.rs` reads meshes and bones, `material.rs` the surfaces.
4. `viewer/loader.rs` loads the textures on several threads, so the window stays usable.
5. `viewer/view.rs` decides what is visible, `render.rs` draws it with wgpu, `shader.wgsl` does light, reflection and weather.
6. On saving, `edit.rs` and `formats/transform.rs` change only the bytes that belong to the change.

### Where to find what

| You want to change | Look here |
| --- | --- |
| Look of the app, colors, buttons | `viewer/src/theme.rs` |
| Undo, dialogs, input fields for all pages | `viewer/src/kit.rs` |
| Menu, search words, which tool opens which file | `viewer/src/data.rs` |
| Scenes and weather | `viewer/src/view.rs`, `shader.wgsl` |
| Neon Light | `viewer/src/neon_page.rs` and folder `neon_page`, `formats/src/neon.rs`, `stardots.rs`, `lamps.rs` |
| Livery files | `livery/src/game.rs` (vinyl group), `car.rs` (whole car), `project.rs` (`.3so`) |
| Livery on the car | `livery/src/sides.rs`, `viewer/src/livery_car.rs` |
| Animations | `formats/src/animation.rs`, `viewer/src/motion_panel.rs` |
| Conversion between games | `formats/src/convert.rs` |
| Updates | `viewer/src/update.rs` |

### Rules the code follows

- **One description for both directions.** `formats/codec.rs` describes many formats once and uses that for reading and writing, so the two cannot drift apart.
- **Unknown data stays.** What the program does not understand is kept and written back unchanged.
- **Broken files give an error, not a crash.** Every read checks the length first.
- **No pretending.** Functions that do not exist yet are visible but switched off.

### Add a page

1. Write a type that implements `ToolPage` from `kit.rs`: `show` draws the page, `open` takes a file.
2. Add it to `tool` in `app.rs` and to `TOOLS` in `data.rs`.
3. `page_tests.rs` then draws it without a window. With `FORZACREATOR_PICTURES=folder` you get a picture of every page.

### Tests

```bash
cargo test --workspace
```

More than 100 tests run without the game. The sample files in `core/formats/tests/data` contain no game data; the original C# program wrote them, and the tests compare both programs with each other.

## Questions

**Will there be a Windows version?** No. ForzaCreator is made for Mac and Linux only, and a Windows version is not planned.

**macOS says the developer cannot be checked.** Open *System Settings > Privacy & Security* and click *Open Anyway*. You only do this once.

**A file is reported as encrypted.** Files straight from the game folder often are. ForzaCreator does not decrypt anything.

**The livery lies wrong on the car.** Use the car ZIP of the game: its folder `LiveryMasks` tells where each side belongs. Other models are only covered roughly.

**A saved car does not show in the game.** Check it with the *Mod Validator* and keep the name of the original file.

**Something is broken or missing.** Please open an [issue](https://github.com/Justyyin/ForzaCreator/issues) with the game, the file name and what you did. Please do not attach game files.

## Credits and licenses

ForzaCreator is developed by [Justyn](https://github.com/Justyyin) · [justyin-dev.de](https://justyin-dev.de/)

It builds on the work of others: ForzaTech Studio by D3FEKT, ForzaTools by Nenkai, research by Doliman100, tests by DYXiCZ, the [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) by JXRDN and Draff and [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) by Arstz. Details are in [third-party.txt](core/viewer/assets/third-party.txt).

- The code is under the [MIT License](LICENSE), except `core/livery` and `livery_page.rs` and `livery_car.rs` in `core/viewer/src`, which are under the [AGPL-3.0](core/livery/LICENSE).
- The finished app contains both and is therefore passed on under the AGPL-3.0.

Forza, Forza Horizon and Forza Motorsport are trademarks of Microsoft.
