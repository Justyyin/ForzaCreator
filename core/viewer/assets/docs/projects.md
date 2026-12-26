# Projects

A project keeps everything that belongs to a mod in one file: models, textures, their settings and the car it is based on.

1. Click **New** and give it a name and a game.
2. **Choose car ZIP** if the mod changes a car. The mod becomes a copy of that ZIP with your files in it.
3. Drop your files on the page. FBX, OBJ and glTF become modelbins, pictures become textures, everything else is copied. A file with the name of one in the car replaces it.
4. Click **Build Mod**.

The build converts everything, writes the mod and checks it. The original car ZIP is never changed.

- **Auto Carbin** enters new models into the carbin of the car and corrects its lists of materials.
- **Build again when a file changes** follows your 3D program: save there, and the mod is built.
- `Update.md` and `Error.md` next to the mod list all changes and problems. They can be opened from the page after a build.
- The `.fcproject` file can be moved together with its folder.
