# Livery

Opens, draws and exports vinyl groups and the liveries of whole cars. The formats and the way of working come from Forza Livery Studio by Arstz (AGPL-3.0).

## Files

- **Open** reads projects (`.3so`) and the files of the games: `C_group` for a vinyl group, `C_livery` for a whole car.
- **Save** writes a `.3so` project. Forza Livery Studio can open it too.
- **Export for the game** writes `C_group` or `C_livery` and `header` into a folder you choose.

Vinyl groups and liveries that their creator locked cannot be opened.

## Whole cars

Open the `C_livery` of a car and choose the side with **Side**. The windows can only be painted in FH6. When you export, sides you did not touch, the paint and everything else stay exactly as they were. The game allows 3000 layers on the top, left and right, and 1000 on every other side.

Liveries of FH2, FH3 and Motorsport 5 to 7 can be exported too.

## 3D preview on the car

1. Click **3D preview on the car**, then **Open car**.
2. Choose a car ZIP, an unpacked folder or a model.
3. Draw below. The car above follows every change.

The folder `LiveryMasks` of the car tells where each side lies. Models without it are only covered roughly. A vinyl group lies on the side you choose under **Shown on**.

## Shapes

Simple shapes are built in. The exact shapes and letters belong to the game and are not part of this app. If you have Forza Livery Studio, choose its folder once and all shapes appear.

## Drawing

- Click a shape on the right to add it.
- Drag it to move it, drag a corner to scale it, drag the dot above it to turn it. Shift scales both directions on their own.
- A double click goes into a group.
- **Mask** cuts out the layers below.
- **Place picture** puts any picture on the shown side, and the 3D preview shows it at once. A picture can also be dropped on the page. Move, turn and scale it like a shape. Click **Place** above the car and then a spot on it to move the picture there, also to another side.
- The games know no pictures. On export every picture is rebuilt from squares. **Show it as the game will** shows the result; **Colors** and **Most shapes** set how fine it gets. The project keeps the original picture.
- **Picture to shapes** rebuilds a picture from squares of few colors. It suits logos and pixel art.

## New, paint and filling

- **New** starts a vinyl group or a livery for a car of eight games. For a car you need its number (ordinal), which the Car Editor shows.
- **Paint** on the right sets color and finish of each part of the car.
- **Draw and fill** makes a filled shape from an outline you draw. **Fill area** fills an area that other layers enclose.
- With the folder of Forza Livery Studio, the logos of the game appear as pictures.

## Save of the game

**Save of the game** opens the save folder of the Microsoft Store version and adds the livery to it (FH3, FH4, FH5 and FM7; vinyl groups for FH4 and FH5), or the `User_` folder of the Azimuth emulator (liveries for FH2, FH3, FM5 and FM6). Close the game first. In the Microsoft Store version, the index of the save is copied next to its folder before it changes.

## Drawing tools

- **Draw and fill** closes an outline and fills it. **Line** draws a line with a width. **Round** makes curves through the points.
- **Pick color** takes a color from the layers or the guide picture.
- **Guide** lays a picture under or over the drawing. It is not saved in the project.
- **Snap** stops moved layers at the edges and middles of others.
- With several layers selected: align them, or make the gaps between them equal.
- Ctrl+C, Ctrl+X and Ctrl+V copy layers, also to another side of the car. Ctrl+A selects all. Arrow keys nudge by 1, with Shift by 10.
- **SVG** writes the shown side as a vector picture for other programs.
