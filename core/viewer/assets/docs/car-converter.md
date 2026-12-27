# Auto Car and Car Converter

## Forza Car Converter

The page **Forza Car Converter** in the menu lists every game a car can go to. Choose the car, choose the game, and it opens there.

## Auto Car

**Auto Car** does all steps with one press:

1. It reads the car: ZIP, `.carbin`, `.modelbin`, `.glb`, `.fbx`, `.obj` or a model of another game.
2. It finds wheels, doors, hood, trunk, bumpers and glass by their names.
3. It takes triangles away until the game can draw the car. Paint keeps more of them than hidden parts.
4. It writes models, textures and all files the game needs.
5. It checks the result and packs it. `Update.md` lists what was done, `Error.md` every problem with its solution.

GTA 6, GTA 5 and GTA 4 have a page of their own for it. In the other games it is the tab **Car** of the mods page.

## The base car

GTA 5, GTA 4 and GTA 6 need a car of the game as the base. It gives skeleton, collision, doors, lamps and damage. Best is one with the same number of doors and about the same length.

## Good to know

- Name the meshes of the wheels `wheel` in your 3D program if they are not found.
- Carbon becomes a picture, because other games do not draw it by themselves.
- Convert only cars you made or may use.
