<p align="center"><img src="core/viewer/assets/icon.png" width="128" alt="ForzaCreator logo"></p>
<h1 align="center">ForzaCreator</h1>
<p align="center">Tools for Forza Horizon and Forza Motorsport files, for Mac and Linux.<br><a href="README.de.md">Deutsch</a> · <a href="https://github.com/Justyyin/ForzaCreator/releases">Download</a> · <a href="docs/WINDOWS-PLAN.md">Plan for Windows</a></p>

![Neon Light](docs/pictures/neon-light.png)

ForzaCreator opens cars, models, textures, lights, liveries and car databases of the Forza games, shows them in 3D, changes them and writes them back. It is the Rust rebuild of ForzaTech Studio EXT.

> [!IMPORTANT]
> This is an unofficial fan project. It is not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios or Microsoft. It contains no game files, no keys and does not decrypt anything. You need your own copy of the game. Mods can violate its terms of service; you use them at your own risk.

## Install

| System | Folder | Package |
| --- | --- | --- |
| Mac, macOS 12 or later, Apple and Intel | [MacOS ForzaCreator](MacOS%20ForzaCreator) | `ForzaCreator-macos.zip` |
| Linux, x86_64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-x86_64.tar.gz` |
| Linux, ARM64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-aarch64.tar.gz` |

Each folder has its own instructions.

## What it can do

### 3D Viewer
![3D Viewer](docs/pictures/3d-viewer.png)

- Opens car ZIPs, unpacked folders, `.modelbin`, `.carbin`, FBX, OBJ and GLB.
- Eight scenes: Dark, Sunset, Day, Overcast, Night, Studio, Winter and Neon. Sky, horizon, ground, grid, reflection, sun, shadow and tone can be changed one by one.
- Fog, rain, falling snow and snow on the ground. Snow never lies on the car.
- Moves, turns and scales parts and saves them into the files, with undo. Exploded view, UV maps, wireframe, normals, LODs, skeleton, locators, lights and collision shapes.
- Plays animations (`.clipd`, `.skeld`, `.gr2`) and shows the damaged shape of parts.
- Exports FBX, GLB, OBJ and PNG.

![Winter scene](docs/pictures/winter.png)

### Neon Light
Underglow with one click, strips that follow the body, single lights, gradients and patterns. Changes the colors of the car's own lamps. Saves a copy of the car ZIP and leaves the original alone.

![Star dots](docs/pictures/star-dots.png)

Star dots cover a roof or any other surface with small dots, in patterns or as a logo. Own headlight and taillight models get working lights copied from the car.

### Livery
![Livery](docs/pictures/livery.png)

Opens and saves vinyl groups (`C_group`), the liveries of whole cars (`C_livery`) and `.3so` projects, with layers, groups, masks and transforms. A 3D preview shows the livery on a car while you draw. Sides you do not change stay byte for byte as they were. Turns pictures into shapes.

### Wheel Maker
![Wheel Maker](docs/pictures/wheel-maker.png)

Turns a wheel model from FBX, OBJ or GLB into a replacement for a stock Forza Horizon 6 rim: finds the axis, splits it into zones, adds finishes, logos, engravings and baked shadows, and draws the menu picture.

### More tools

| Tool | Purpose |
| --- | --- |
| Carbin Editor | Parts, models, paths and weather flags of a car |
| Lights Editor | Head, tail and brake lights with their presets |
| Manufacturer Colors | Factory paint colors |
| Physics Definition Creator | Collision shapes |
| Modelbin Editor | Meshes, materials and LOD flags |
| Modelbin Creator | Builds modelbins from FBX, OBJ and GLB |
| Conversion Tool | Converts cars and models between games |
| Swatchbin Editor | Views, creates and replaces textures (BC1, BC3, BC4, BC5, BC7) |
| Material Extractor, Materials & Shaders, FXB Editor | Materials, shader values and effects |
| Mod Validator | Finds errors before the game does |
| Zip Viewer | Opens, unpacks and builds the ZIPs of the game |
| Car Editor, DB Browser, Merge Database | The car database: prices, engine swaps, power, wheels, SQL, and carrying mods over to a new game version |
| BXML Editor, Car Scene XML, String Tables | XML and text files |

### Updates
Once a day the app asks GitHub for the version number of the latest release. If there is a newer one it asks you, loads the package, checks its SHA-256 and replaces itself. You can switch this off on the Update page. Nothing about you or your files is sent.

## Known limits

- Tested with files made by the original C# program for nine games, not yet with a wide range of real game files.
- Encrypted files straight from the game folder cannot be read.
- ZIPs with LZX (method 21) can be read but not written; method 22 is unknown.
- Xbox textures cannot be read.
- Car liveries, animations, damage and the lights of own lamp models have only been tested with files made for that purpose, not with files of the game or in the game.
- Liveries of FH2, FH3 and Motorsport 5 to 7 can be viewed, but not written back.
- `.gr2` animations with Granny compression or from consoles cannot be read.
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

| Folder | Content |
| --- | --- |
| `core/formats` | File formats, without a window |
| `core/gamedb` | The car database |
| `core/livery` | Liveries and vinyl groups (AGPL-3.0) |
| `core/acl` | Reads compressed animations (C++, MIT) |
| `core/viewer` | Window, pages, 3D view, command line |
| `mac`, `linux` | Start programs and packaging |
| `tools/reference` | Makes the test files with the original C# code |

## Credits and licenses

ForzaCreator is developed by [Justyn](https://github.com/Justyyin) · [justyin-dev.de](https://justyin-dev.de/)

It builds on the work of others: ForzaTech Studio by D3FEKT, ForzaTools by Nenkai, research by Doliman100, tests by DYXiCZ, the [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) by JXRDN and Draff (with permission) and [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) by Arstz. Details are in [third-party.txt](core/viewer/assets/third-party.txt).

- The code is under the [MIT License](LICENSE), except `core/livery` and `livery_page.rs` and `livery_car.rs` in `core/viewer/src`, which are under the [AGPL-3.0](core/livery/LICENSE).
- The finished app contains both and is therefore passed on under the AGPL-3.0.

Forza, Forza Horizon and Forza Motorsport are trademarks of Microsoft.
