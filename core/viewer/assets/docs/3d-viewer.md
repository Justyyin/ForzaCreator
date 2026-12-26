# 3D Viewer

Shows cars, parts and models of all supported games, and changes them.

## Opening

Drop a car ZIP, folder, carbin, modelbin, FBX, OBJ or glTF on the window, or use **Open**. Set up the game folder first: tires, shared textures and materials come from there.

## Looking around

| Action | Control |
|---|---|
| Turn, move, zoom | Drag, Shift + drag, scroll |
| Walk | Camera settings > **Walk**, then W A S D |
| Look at the selected part | F |
| Hide, isolate, show all | H, I, U |

**Camera** also sets the clip distances, the inertia and whether the view turns over the top.

## Scene

Eight scenes from Dark to Winter. Sky, ground, sun, shadows, reflection, fog, rain and snow can be changed one by one. The split view shows two states side by side. Click a part, and **Model Properties** names its surface, for example forged carbon or woven carbon, and its textures. *Only in the game* marks textures that lie in the library of the game: choose the game folder in the settings to see the real ones. Animations play from the car or from a gr2 file; the skeleton of the car is linked by itself. If a clip moves nothing, the page names the bones on which parts would have to hang, and the damage slider shows a crashed car if the model has that data.

## Wheels and logos

**Wheels** shows one wheel of the car alone, with its tire and brake. **Whole File** brings the car back. Under **Materials** you choose how brake discs look and open **Logos and Emblems**, where a picture that only the game has can be replaced by the one that belongs to the mod. Both only change the view, never the files.

## Changing

- **Move, turn and scale** a part with its handles, or type the numbers.
- **Materials**: choose another material of the file for a mesh.
- **UV Maps**: move, turn and scale the UVs of a mesh. **From above** checks the layout the game uses for rain and dirt.
- **Lights**: place lights on the car. The **Light Editor** offers more.
- **Save** writes the selected file, **Save All** every changed one. A backup is made first.

## Exporting

OBJ, FBX and glTF. **Export Options** choose the UV channels, vertex colors, textures and levels of detail. **Live preview** reads a file again when Blender or another program saves it.

## Good to know

- The view is an approximation. Paint, glass and lights look different in the game.
- glTF and FBX carry the bones of a model. Animations are not part of an export.
