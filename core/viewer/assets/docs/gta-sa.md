# GTA San Andreas and MTA

- **San Andreas 3D Viewer**: `.dff` and `.col`, with the `.txd` beside them.
- **San Andreas Car Studio**: paint, livery, wheels, textures, driving and lights.
- **Model Converter**: any model becomes a car, an object, a weapon or a wheel with textures and collision. Doors, hood and trunk become parts of their own.
- **IMG Archives**: extract, replace, add and rebuild.
- **TXD Textures**: look at, replace, add and export.
- **Handling & Vehicles**: `handling.cfg`, `vehicles.ide` and `carcols.dat`.
- **San Andreas Characters**: every person of the game in 3D. Change the textures of a copy or use another `.dff`, and save it for the game or as an MTA resource.
- **San Andreas Mod Manager**: checks, installs, orders, switches off and removes mods.
- **MTA Resource**: models, handling and scripts as a resource for your server.

## Sound and neon

Under **Physics & sound** and **Lights** the studio writes a line for `handling.cfg` and a finished resource in the folder `mta`. In MTA the car gets its own engine sound that follows the turns, headlights in color and neon. The plain game gets the folder `moonloader` with a script: neon and six loops of the engine that are mixed by the turns. Copy its content into the folder `moonloader` of your game. It needs a loader for Lua scripts, and the engine of the game is still heard under the new sound. Headlights keep their color there.

## Mod manager

- **San Andreas:** choose the folder of the game. Mods go into the folder `modloader`; the files of the game stay as they are. The mod loader itself (`modloader.asi`) has to be installed. When two mods have the same file, the later one wins. Scripts in a folder `moonloader` of a mod are put in and taken out with it.
- **MTA server:** choose the folder `resources`. Resources are switched on and off in `mtaserver.conf`, which is copied to the backups first.
- Programs and scripts in a mod are named before you install it. They cannot be checked.
- Removed mods are moved to a folder of their own. Nothing is deleted.

A file with the name of a car of the game, such as `sultan.dff`, takes the place of that car. Any other name takes the place of the Infernus; change `MODEL` in the scripts for another one.
