# Character Converter

Puts your own person into Forza Horizon 6, in the place of an outfit or of a driver. You find it in the menu as **Forza Characters**.

## The model

- **Best:** a `.glb` or `.gltf` with a human skeleton, as Mixamo, Unreal, VRM or Blender make it. The app knows the bones by their names.
- **Without a skeleton:** it works if the person stands with the arms away from the body. The app makes simple bones by the shape. The hands stay stiff.
- **Also:** `.obj`, garments of Forza (`.zip`) and clothes of FiveM (`.ydd`).
- Other files: open them in Blender and export them as glTF.

## Steps

1. Choose the folder of the game. The list on the left shows all outfits and drivers that can be replaced. It is read from your own game.
2. Choose your model. If it looks to the side, press **Turn**.
3. If bones were not found, name them on the right.
4. Look at all four poses. If arms or legs tear, the skeleton or its weights are wrong.
5. **Put into the game** writes to `mediapc`. The files in `media` stay untouched. **Take out** puts everything back. **Export** writes the same folders to a place of your choice.

An **outfit** has to be put on in the game. A **driver** is replaced himself; all his clothes are hidden then, and his entry in `CustomisationAssets.xml` is changed.

## What does not come along

- Movement of the face, and cloth that swings
- Glass and holes: all is solid cloth
- Bumps and shine: only the colors are taken over

Models with more triangles than the limit are made lighter. Drivers of the computer get a quarter of them.

## Good to know

This was not tried in the game yet. The files are checked while they are written, but how a person looks at the wheel you only see in the game. Forza does not allow changed game files: you use this at your own risk, and do not go online with it.
