# Light Editor

Gives light to a car: cockpit lights, single lights and strips, working beams for your own headlight and taillight models, and a starlight roof. It also changes the light color of the lamps the car already has.

## Quick start

1. Click **Open car** and choose a car ZIP. The car needs `Lights.bin` and `LightPresets.bin`.
2. Click **Cockpit** for a light in the cabin, or **Single** and then a place on the car.
3. Choose a color, brightness and glow on the right.
4. Click **Save car** and choose a name. You get a new copy of the ZIP; the original is never changed.
5. Put the copy in place of the car ZIP of the game and look at it there.

## Tools

- **Select**: click a light to select it, drag it to move it. A white dot is a corner of a strip and slides along the body.
- **Single**: one click on the car places one light.
- **Strip**: every click adds a point. With **Follow the surface between points** the strip hugs the body. Return or Esc ends it.
- **Cockpit**: a warm light in the cabin that the cockpit camera shows too. **Inside** above the view looks at it from the driver's seat.

Hold X, Y or Z while dragging to move in one direction only. The arrow keys and Page Up / Page Down nudge the selection.

## Turns on with

New lights are copies of a lamp of the car and switch on with it. Choose the lamp under **Behaviour**. **Plate light** uses the lamp above the license plate.

## Star dots

Covers a surface with small dots, for a starlight roof or a logo.

1. Click **Star dots** and choose a part of the car, or import an OBJ of your surface.
2. Choose stars, a logo or both, then size, distance and colors.
3. Save the dots as an OBJ. Build a modelbin from it with the **Modelbin Creator**, add that to the car with the **Carbin Editor** and give it a glowing material.

The car file itself is not changed by this step.

## Own lamp models

Gives light to a headlight or taillight model you added to the car. The lights are copies of the car's own and switch with them.

1. Click **Lamps**, then choose a lamp of the car to copy from and your model as the receiver.
2. Click the outer face of your lamp and set how it aims.
3. **Save car** writes the lights into a copy of the ZIP.

## Good to know

- The 3D view is an approximation. The game decides how strong a light looks, so test it there.
- What each lamp is for is guessed from its name and place. Check it in the game.
- A ZIP whose light files are packed with LZX cannot be written. Unpack it in the Zip Viewer and open the folder's `.carbin` instead; a backup is made before the files are changed.
