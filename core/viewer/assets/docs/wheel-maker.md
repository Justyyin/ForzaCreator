# Wheel Maker

The **Wheel Maker** turns a wheel model (OBJ or FBX) into a replacement for one of the stock rims of Forza Horizon 6. The wheel is turned, sized and seated for you, its parts get the finishes of the game, and the ambient occlusion is baked for it. The result is a ZIP with the name of the stock rim, ready to drop into the game or to install with one click.

---

## How a stock rim is built

Knowing this explains every option below.

- Every stock rim is a ZIP in `media/cars/_library/scene/wheels`, named after the rim (for example `5ZI_5ZRCopse.zip`). It holds one modelbin (`<name>_WheelLF.modelbin`) and one ambient occlusion texture (`Textures/AO/..._AO.swatchbin`).
- The rim is stored **normalized**: the spin axis is X, the face sits at X = 0, the barrel runs to X = 1 (the width), and the outer lip is at a radius of 0.1397 m. The game sizes that wheel for every car with two morph targets, one for the width and one for the radius, so one model fits every car.
- Material slots have fixed names (`rim`, `rim2`, `rim3`, `inner_rim`, `lip`, `lug`, `hub`, `center_cap`, `valve_stem`, `detail` ...). A slot takes the player's paint when its material is the wheel paint material.
- UV0 is a projection along the spin axis, UV1 carries the flake texture, UV2 is the ambient occlusion layout and UV4 is constant.

---

## Looking at a rim

**View Rim** opens a rim ZIP, a wheel `.modelbin` or a whole car and shows the wheel in 3D as it is, with its own materials, its tire and, in a car, its brake. The eye beside a stock rim does the same. **Edit this rim** takes the shown rim into the list.

**Logos and emblems** lists the pictures that only the game has. They appear when the folder of the game is set. Without it, choose the picture that belongs to the mod. It is kept for this mod, is only shown in the app and never written into the car. **Brake discs** sets how the discs look while the texture of the game is missing.

---

## Converting a wheel

1. **Add the wheel.** Drop one or more OBJ or FBX files on the page, or use **Add wheels**. A wheel named like a stock rim is matched to it.
2. **Check the preview.** It shows the wheel from the outside, the way the game places it. The spin axis, the face side, the size and the width are found from the shape. The lip radius is found as the largest radius reached all the way around, so bolts that stick out past the lip do not count.
3. **Pick the rim it replaces.** Search the stock rims in the box, or choose one in the **Rim library** tab. The converted rim is built on the skeleton, the materials and the motion blur of that rim.
4. **Look at the zones.** Every part of the model goes into one zone. The names are guessed from the part names; change a zone in the list when the guess is wrong. A model that is one single mesh can be split into its pieces automatically.
5. **Convert.** The ZIP is written to the output folder. **Install** copies it into the game; **Put back** restores what it replaced.

---

## Editing a stock rim

Tick **Open a clicked rim for editing** in the **Rim library** and click a rim. It opens as a wheel, with its zones as the game has them. Change the zones, the finish, the levels of detail, the motion blur or the ambient occlusion, convert, and install: the rim is written back over the same stock rim. To change the shape (spokes, depth, lip), use **Export OBJ**: the wheel is saved at real size with one object per zone, you change it in a 3D tool, and you drop the OBJ back into the Wheel Maker. The zones survive the trip because the objects are named after them.

---

## Logo, engraving and the menu picture

**Logo.** A PNG with a transparent background goes on the face of the rim and keeps its own colors. Set its place in percent of the rim (right, up), its width, the turn, the gap off the surface in millimetres and the zone it sits on (automatic picks the zone with the most surface under the picture). Sticker relief (none, raised edge, bubbles), gloss and light, and the presets Matte, Satin, Gloss and Chrome change how it looks. The logo is a thin patch with a material of its own, so the paint under it stays as it is.

**Engraving.** A shape cut into the surface: the brightness of the picture is the depth. It is a patch with a relief of its own.

Both patches have their textures in the replacement ZIP under `Textures/Decal`, and the materials point at them. This is the part to test in the game first: if a logo does not show, tell what you see.

**Game menu picture.** The picture the game shows for a rim in its menus. **Compose** draws it: the rim render or your own image on a background, with text you drag into place. **Install menu picture** writes it into both UI texture sheets of the game (`Upgrade_Parts.zip`, 200 and 400 pixels). The sheets are kept as they were the first time, and **Restore menu pictures** puts them back.

**Zone chips.** Select a part in the list and click a chip to move it into a zone. Paintable zones take the player's paint; fixed zones keep their finish.

---

## Options

| Option | What it does |
|---|---|
| Spin axis, Flip face | Use them when the preview shows the wheel the wrong way round or on the wrong axis. |
| Keep the UV map of my model | Uses the first UV channel of the model. Off: the stock projection, which suits paint and engravings. |
| Bake the ambient occlusion | Shadows between spokes, around lugs and in the barrel, baked from your model into the 512 by 512 texture of the stock rim. Quality Fast, Normal or High. |
| Use my own map | A grey image replaces the bake. It has to follow the UV2 layout of the stock rims. |
| Finish | Rim body (paintable zones) and hardware take the game's own materials copied from the stock rims: in-game paint, chrome, steel or black. |
| LOD0 to LOD3 | The stock rims are drawn up to LOD3. |
| Motion blur | Copies the blur discs of the stock rim, so the rim blurs at speed. |

---

## Installing and taking it back

The first time a rim is installed, the stock ZIP is kept as the original. Every later install keeps the file it replaces as well, so **Put back** goes one step back and the stock rim is never lost. The **My conversions** tab lists every conversion with the file, the number of vertices and whether it is installed.

---

## The check

The page tells you what needs a second look before you convert: no target rim yet, more vertices than the game handles (over 1,000,000 is refused, over 300,000 is heavy because every wheel of every car in view draws it), parts that stick out past the lip, a very flat or very deep wheel (a tire or part of the car may be in the model), missing normals or UVs, and no paintable part.

---

## Good to know

- The preview is a shape preview. The shader of the game is the truth: test one wheel in the game before you convert a whole set.
- Dish rims keep their proportions: the width of the model is stretched to the normalized width, and the game scales it to the width of the car.
- A model with split normals or sheets drawn from both sides is handled; normals that the OBJ file does not carry are calculated per part with hard edges.

## Menu picture

**Compose a menu picture** puts the rim on a background of your choice, with up to four texts. Save it as PNG, or use it directly for the replaced rim.

## Rims of both games

The list shows all rims of Forza Horizon 6 by name. With the game folder in the settings they come with pictures, open in 3D and can be replaced or edited. **Forza Horizon 5** lists the rims in the folder of that game. The pencil turns one into a new wheel for Forza Horizon 6; choose the rim it should replace if there is none of the same name. ForzaCreator contains no rim models itself.
