# Tutorial: your first mod

This replaces the hood of a car. Other parts work the same way.

You need the decrypted files of the game, a 3D program such as Blender, and about an hour.

## 1. Look at the car

Set the game folder under **Settings > Game Setup**. Open the car ZIP from `media/cars` in the **3D Viewer** and click the hood. Its file name is on the right, for example `hood_a.modelbin`. Write it down.

## 2. Take it to Blender

Click **Export**, choose FBX and **only the selected part**. Change it in Blender. Keep the names of the materials: they decide how the part looks in the game.

- Export from Blender as FBX at scale 1.00.
- Do not move the origin, or the part ends up in another place.

## 3. Make a project

Open **Projects**, click **New** and choose the same car ZIP under **Based on**. Drop your FBX on the page. If it has the name of the file in the car, it takes its place; otherwise type the name in **Name in mod**.

Textures go the same way: drop a PNG and it becomes a `.swatchbin`.

## 4. Build

Click **Build Mod** and choose a new name. The app converts the files, enters new models into the carbin and checks the result.

Next to the ZIP you find `Update.md` with all changes and `Error.md` with every problem and its solution.

## 5. Look at the result

Click **Open in 3D Viewer**. Compare it with the original in the split view. Correct what `Error.md` lists as an error; warnings are worth a look.

## 6. Try it in the game

Keep a copy of the original ZIP, then put yours in its place. Mods can lead to a ban online, so test offline.

## When something is wrong

| In the game | Look here |
|---|---|
| The part is missing | Carbin Editor: path, draw groups and levels of detail |
| It is black | Modelbin Creator: missing normals or an empty color layer |
| No rain or dirt on it | Carbin Editor: weather flags. Modelbin Creator: leave UV4 empty |
| The game crashes | Mod Validator with the right target game |

More in the **Errors FAQ**.
