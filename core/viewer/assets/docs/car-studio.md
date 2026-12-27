# Car studios for other games

Every other game has a car studio in its menu, except GTA 6 and Assetto Corsa Rally. It opens a car, changes how it looks and drives, and writes it in the form of that game. The opened files are never changed.

## Two ways

- **Paint** changes a car the game already has. GTA 5, GTA 4 and Assetto Corsa have this way as well, and San Andreas works like this.
- **New mod** makes a new car for the game out of any car: a car ZIP or `.carbin` of Forza, a `.glb`, `.fbx` or `.obj`, or a model of another game.

## The tabs

- **Paint**: color and finish of body, rims, tires, cabin, glass, lamps and plate, from matte to chrome, carbon and camouflage, or one of about 1000 paints of Forza.
- **Livery**: any picture on the left, the right, the top, the front or the back. Place, size, turn and strength can be changed, and pictures lie in layers.
- **Wheels**: a rim of Forza or any other model of a wheel. It gets the size and the place of the old one.
- **Textures**: replace or export any picture of the car.
- **Physics & sound**: engine, torque, idle, redline, gears, drive, weight, grip, brakes, springs, steering, tank and smoke, and how easily body, parts and engine take damage. **File** and **Folder** take the values from a car of the game. What fits the same game is taken over unchanged.
- **Lights**: color and brightness of the headlights, and neon under the car.
- **Mod**: name, author, and the base car if the game needs one.

## What each game takes

| Game | Driving and damage | Engine sound | Smoke | Headlights | Neon |
| --- | --- | --- | --- | --- | --- |
| GTA 5, FiveM | yes | the closest one of the game | from the base car | yes | yes |
| GTA 4 | a line for `handling.dat` | from the base car | from the base car | no | no |
| San Andreas | a line for `handling.cfg` | from the game | from the game | no | no |
| MTA | yes | yes | from the game | yes | yes |
| Assetto Corsa | yes | from a car you choose | exhaust flames | yes, with the graphics extension | yes, with the graphics extension |
| BeamNG.drive | yes | yes, sounds of the game | yes | yes | yes |
| Garry's Mod | yes | yes | yes | yes | yes |
| Arma 3 | yes | yes | yes | yes | yes |
| Minecraft Bedrock | speed and health | yes | yes | no | no |
| Cyberpunk 2077 | driving, no damage | from the base car | from the base car | from the base car | no |
| ETS 2, ATS, DayZ | the car stands still | no | no | no | no |

Assetto Corsa EVO gets the car for Assetto Corsa, which then has to go through the SDK of the game.

## Good to know

- The weight is estimated from the size of the car until you set one or take the values of another car.
- The engine sound is made by the app for the chosen engine. It is a simple loop that follows the turns, not a recording.
- None of this has been tried inside the games yet. Files are written and read back, and checked for errors.
