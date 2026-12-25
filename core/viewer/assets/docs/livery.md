# Livery

Opens, draws and exports vinyl groups and the liveries of whole cars. The formats and the way of working come from Forza Livery Studio by Arstz (AGPL-3.0).

## Files

- **Open** reads projects (`.3so`) and the files of the games: `C_group` for a vinyl group, `C_livery` for a whole car.
- **Save** writes a `.3so` project. Forza Livery Studio can open it too.
- **Export for the game** writes `C_group` or `C_livery` and `header` into a folder you choose.

Vinyl groups and liveries that their creator locked cannot be opened.

## Whole cars

Open the `C_livery` of a car and choose the side with **Side**. The windows can only be painted in FH6. When you export, sides you did not touch, the paint and everything else stay exactly as they were. The game allows 3000 layers on the top, left and right, and 1000 on every other side.

Liveries of FH2, FH3 and Motorsport 5 to 7 can be viewed and saved as a project, but not exported.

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
- **Picture to shapes** rebuilds a picture from squares of few colors. It suits logos and pixel art.

## Not available yet

- Making a car livery from nothing: start from a livery of the game.
- Writing straight into a save game.
- Changing the paint. The color in the preview is not saved.
- Pictures of the game's own logos. They appear as frames.
