# Errors FAQ

Every error, warning and failure ForzaCreator can show, why it happens and how to fix it. Use the search of your viewer (Ctrl+F) with the code or the first words of the message.

- [App errors](#app-errors)
- [Start and window problems](#start-and-window-problems)
- [Modelbin Creator and in-game look](#modelbin-creator-and-in-game-look)
- [Mod Validator findings](#mod-validator-findings)
- [Still stuck](#still-stuck)

## App errors

These messages appear in an error window. Every window has Copy details and Open log folder.

### Wrong File Type: This file cannot be opened.

**Why it happens:** "the file" is not a (shown in the message) file. The detected content looks like (shown in the message).

**How to fix it:** Use a file with the extension (shown in the message), or pick the file again with Browse.

### Wrong Game: This file is for a different game.

**Why it happens:** "the file" contains data for (shown in the message), but the current project targets (shown in the message).

**How to fix it:** Switch the target game, or use a file that matches the current target.

### Corrupt File: This file appears to be damaged.

**Why it happens:** "the file" could not be read. The data ends unexpectedly or does not match the expected format ((shown in the message)).

**How to fix it:** Re-export or re-download the file and try again. If the file came from a mod, contact its author.

### File Locked: The file is in use.

**Why it happens:** "the file" is currently opened by another program (for example the game or an editor) and cannot be accessed.

**How to fix it:** Close the other program and try again.

### Access Denied: Access to the file was denied.

**Why it happens:** The system refused access to "the file". The file may be write-protected or owned by another user account.

**How to fix it:** Check the file properties, or run the app from a folder you own (not Program Files).

### Path Not Found: The folder or file was not found.

**Why it happens:** "the file" does not exist (anymore). It may have been moved, renamed or deleted.

**How to fix it:** Check the path in the game setup and pick the folder again.

### Invalid Json: The JSON content is invalid.

**Why it happens:** The file "the file" is not valid JSON, or required fields are missing ((shown in the message)).

**How to fix it:** Check the file with a JSON validator, or export a fresh template with Save to JSON and edit that.

### No Game Path: No game folder is configured.

**Why it happens:** This action needs the installation folder of the file.

**How to fix it:** Open Setup and select the game folder, then try again.

### Out Of Memory: Not enough memory.

**Why it happens:** The operation needed more memory than the system could provide while working on "the file".

**How to fix it:** Close other programs and large files in the app, then try again. Very large tracks need more RAM.

### Disk Full: The drive is full.

**Why it happens:** There is not enough free space to write "the file".

**How to fix it:** Free up space on the drive or choose a different target folder.

### Path Too Long: The path is too long.

**Why it happens:** "the file" is longer than the system allows for this operation.

**How to fix it:** Move the files to a short folder such as C:\Mods and try again.

### Unsupported Format: This format or version is not supported.

**Why it happens:** "the file" uses a format, compression or version this tool cannot read ((shown in the message)).

**How to fix it:** Make sure the file is decrypted and comes from a supported game (FH2 to FH6, FM5 to FM2023). Files from other games can often be converted with the Conversion Tool first.

### Missing Component: A required program file is missing.

**Why it happens:** A component the app needs could not be loaded ((shown in the message)).

**How to fix it:** Extract the full release archive again, or use the self-contained release, which includes all runtimes.

## Start and window problems

### The app opens but stays empty or shows "Cannot locate resource"

**Why it happens:** The program files do not belong together, usually because the exe was renamed or files from two versions are mixed. WinUI looks for its resource file (.pri) under the name of the exe.

**How to fix it:** Does not concern Mac and Linux.

### "Game not found" or a grey game status in the title bar

**Why it happens:** No game folder is set up, or the drive with the game is not connected.

**How to fix it:** Open Settings > Game folders and pick the game folder (the one that contains "media"). The dot turns green when the game is found.

### The 3D Viewer stays black or falls back to HelixToolkit

**Why it happens:** The experimental Direct3D 11 renderer could not start on this graphics card or driver.

**How to fix it:** Settings > Show advanced settings > Renderer: choose HelixToolkit. Update the graphics driver. On laptops set "High performance" for ForzaCreator in Windows graphics settings.

### Textures are missing in the 3D Viewer

**Why it happens:** Shared textures live in the game library, not in the car ZIP.

**How to fix it:** Set up the game folder. In the 3D Viewer, Materials > Textures: keep Use Library Textures on.

### ZIPs from the game cannot be read

**Why it happens:** Game archives use LZX compression (method 21); the decoder xcompress64.dll is missing.

**How to fix it:** Does not concern Mac and Linux.

## Modelbin Creator and in-game look

### The part is 100 times too big or too small

**Why it happens:** The FBX unit was not what the builder expected. Blender exports at scale 1.00 are converted from the file unit to metres.

**How to fix it:** Export from Blender at scale 1.00. Tick Ignore FBX units only for files made for the old 0.01 workflow.

### Black spots or a black part in game or in the preview

**Why it happens:** An empty vertex color layer (all black) or missing normals were written.

**How to fix it:** Remove the empty color layer in Blender, or leave Keep source data 1:1 off. The builder replaces empty layers and calculates missing normals.

### Rain, wetness, splashes, dirt or snow do not show

**Why it happens:** The game tiles its weather textures over UV4, a projection from above with 20 units per metre. The carbin entry also needs the weather flags.

**How to fix it:** Leave UV4 empty in your model so the builder writes the game projection, tick Interior part only for cockpit parts, and use Weather Flags in the Carbin Editor.

### Seams, lines or blocky reflections between parts

**Why it happens:** Normals or tangents differ where two parts meet, or a UV channel has no area.

**How to fix it:** Leave Recalculate Normals on, run 3D Preview and Mesh Check and fix the parts it marks.

### The part is invisible up close or far away

**Why it happens:** Its LOD flags do not include the level the game draws.

**How to fix it:** Keep All LODs on, or set LOD0 for the main meshes in the Modelbin Editor.

## Mod Validator findings

Errors (red) usually stop the mod from loading, warnings (yellow) can cause wrong looks, info (blue) is for your information. Every finding in the Mod Validator shows the same explanation.

### Archive (ZIP)

**ARC-001**  
Why it happens: The ZIP or folder could not be opened at all, so nothing inside it was checked.  
How to fix it: Make sure the file is not open in another program and is a real ZIP. Re-create it with Zip Viewer > Create Zip if it was built with another tool.

**ARC-002**  
Why it happens: A file inside the ZIP is damaged: its checksum or size does not match. The game may crash or show missing parts.  
How to fix it: Rebuild the ZIP from your source files with Create Zip. If the source file itself is damaged, export it again from the tool you made it with.

**ARC-003**  
Why it happens: A file in the ZIP uses a compression method this app cannot read, so it was not checked.  
How to fix it: Rebuild the ZIP with Create Zip, which uses a method the game and this app both read.

**ARC-004**  
Why it happens: The file uses the game's LZX compression, but the decompressor (xcompress64.dll) is missing, so it could not be read.  
How to fix it: Only concerns the Windows version; here the decoder is built in.

**ARC-005**  
Why it happens: A file name in the ZIP tries to leave the mod folder or uses a reserved Windows name. Games and tools refuse such entries.  
How to fix it: Rename the file inside the mod folder and rebuild the ZIP.

**ARC-006**  
Why it happens: The same file name appears more than once in the ZIP. Which copy the game loads is not defined.  
How to fix it: Remove the extra copies and rebuild the ZIP so every file exists once.

**ARC-007**  
Why it happens: Some files are compressed. This is normal and only listed for information.  
How to fix it: Nothing to do.

**ARC-008**  
Why it happens: A MiniZip container (track or world data). Its contents are not checked by this version.  
How to fix it: Nothing to do for car mods.

**ARC-009**  
Why it happens: A ZIP inside the ZIP. Its contents were not checked.  
How to fix it: If it belongs to the mod, extract it and validate it on its own.

### Damaged or incomplete files

**COR-001**  
Why it happens: The file is empty (0 bytes). The game cannot load it.  
How to fix it: Export or copy the file again; it was probably interrupted while saving.

**COR-002**  
Why it happens: The file is not a valid game bundle, so it could not be read.  
How to fix it: Export it again with the tool that made it, or take the original file from the game and redo your change.

**COR-003**  
Why it happens: The file opened, but some parts inside it could not be read. Those parts may be missing or broken in game.  
How to fix it: Open the file in the Modelbin Editor and save it again, or rebuild it from the source. If it is an original game file, it is a reader limitation and can be ignored.

**COR-004**  
Why it happens: A material inside the modelbin could not be read. The mesh using it may show the wrong look or none at all.  
How to fix it: Re-assign the material in the Modelbin Editor or rebuild the modelbin. Empty placeholder materials of original ProxyLOD files are recognised and no longer reported.

**COR-005**  
Why it happens: The carbin could not be read, so the car scene is broken.  
How to fix it: Open it in the Carbin Editor; if it does not open, go back to your last working copy and redo the changes.

**COR-006**  
Why it happens: The carbin was read, but extra bytes follow the scene. That usually means a damaged or wrongly converted file.  
How to fix it: Open the carbin in the Carbin Editor and save it again; the editor writes a clean file.

**COR-007**  
Why it happens: The swatchbin contains no usable texture.  
How to fix it: Create it again in the Swatchbin Editor from your image.

**COR-008**  
Why it happens: The modelbin has no model or mesh data, so nothing of it can be drawn. Skeleton modelbins are not reported; they hold only bones.  
How to fix it: Rebuild the modelbin; the file is probably incomplete.

**COR-009**  
Why it happens: The modelbin's header says it has a different number of meshes or materials than it really contains.  
How to fix it: Open and save it in the Modelbin Editor, or rebuild it with the Modelbin Creator.

### Dependencies between files

**DEP-001**  
Why it happens: Other files point to this file, but the file itself is broken, so all of them are affected.  
How to fix it: Fix or replace this file first; the other findings about it usually disappear then.

**DEP-002**  
Why it happens: Files that nothing in the mod points to. Files the game loads by their folder (livery masks, ProxyLOD, damage, wiper, gauge and UI textures) are left out of this list.  
How to fix it: Click Show all to see every file. Remove the ones you do not need; keep files the game loads by name on its own.

**DEP-003**  
Why it happens: The carbin and a modelbin it uses come from different games. Mixed versions often crash or show nothing.  
How to fix it: Convert the modelbin to the carbin's game with the Conversion Tool.

### Duplicate files

**DUP-001**  
Why it happens: Two files end up at the same path once slashes are cleaned up. Only one of them can be used.  
How to fix it: Keep one copy and delete the other.

**DUP-002**  
Why it happens: A reference matches several files in the mod; which one the game takes is unclear.  
How to fix it: Use the full game path in the reference or remove the extra files.

**DUP-003**  
Why it happens: This file replaces an original game file at the same path. That is how most mods work.  
How to fix it: Nothing to do if that is intended.

**DUP-004**  
Why it happens: Several carbins use the same media name or ordinal, so the game can mix up the cars.  
How to fix it: Give each carbin its own media name and ordinal in the Carbin Editor.

### Encryption

**ENC-001**  
Why it happens: The file is still encrypted the way the game ships it. A mod must contain the decrypted file.  
How to fix it: Take the file from an extracted (decrypted) game folder or from a tool that decrypts it.

### Levels of detail (LOD)

**LOD-001**  
Why it happens: Meshes with no level of detail switched on are never drawn (for example turned off with Mesh Enable).  
How to fix it: If they should be visible, enable their LOD flags in the Modelbin Editor.

**LOD-002**  
Why it happens: A mesh uses LOD flag bits the game does not know. 0xFFFF (every level, used by ProxyLOD) is valid and not reported.  
How to fix it: Set the LOD flags again in the Modelbin Editor (LODS and LOD0 to LOD5 only).

**LOD-003**  
Why it happens: No visible mesh is drawn at LOD0, so the part may be invisible up close. Models made only for lower levels (names with LOD, like InteriorLOD) are not reported.  
How to fix it: Enable LOD0 on the main meshes in the Modelbin Editor.

### Materials

**MAT-001**  
Why it happens: A mesh asks for a material id that does not exist in the modelbin. It renders wrong or not at all.  
How to fix it: Assign an existing material to the mesh in the Modelbin Editor.

**MAT-002**  
Why it happens: The carbin names a material that the modelbin does not have, so that override does nothing.  
How to fix it: Fix the material index name in the Carbin Editor to match a material of the modelbin.

**MAT-003**  
Why it happens: The carbin's material indexes do not fit the modelbin.  
How to fix it: Re-pick the materials for this model in the Carbin Editor.

**MAT-004**  
Why it happens: The modelbin has materials the carbin does not list. They keep their default look.  
How to fix it: Nothing to do unless you want to override them in the Carbin Editor.

**MAT-005**  
Why it happens: The same material key is listed several times; only the last one counts.  
How to fix it: Remove the duplicate entries in the Carbin Editor.

**MAT-006**  
Why it happens: A material setting does not fit the model.  
How to fix it: Check the material assignment in the Modelbin Editor.

### Game paths

**PATH-001**  
Why it happens: A path is empty, so the game has nothing to load.  
How to fix it: Pick the file again in the Carbin Editor or Modelbin Editor.

**PATH-002**  
Why it happens: A path points to your own PC (like C:\Users\...). The game cannot load files from there.  
How to fix it: Replace it with the game path (game:\media\...) in the Carbin Editor or Modelbin Editor.

**PATH-003**  
Why it happens: The path contains '..' or characters the game does not accept.  
How to fix it: Rewrite the path with plain folder names under game:\media\.

**PATH-004**  
Why it happens: The path mixes '/' and '\' or starts with 'game:/'. Original game files mix separators too and the game reads them, so mixed separators are only Info; other tools may still trip over them.  
How to fix it: Click Fix: every '/' becomes '\'. The file keeps its size and nothing else changes. Doubled separators or a missing game:\ prefix have to be fixed by hand.

**PATH-005**  
Why it happens: The reference and the file differ only in upper or lower case. Windows does not mind, but it is easy to mix up.  
How to fix it: Optional: make the spelling match.

**PATH-006**  
Why it happens: Several files differ only in upper or lower case. On Windows only one of them can exist.  
How to fix it: Rename or delete the duplicates.

**PATH-007**  
Why it happens: The path is not under media\, where the game looks for mod files.  
How to fix it: Move the file under media\ and update the path.

### References

**REF-001**  
Why it happens: The carbin uses a modelbin that is neither in the mod nor in the game. The part will be missing.  
How to fix it: Add the modelbin to the mod or fix the model path in the Carbin Editor.

**REF-002**  
Why it happens: The carbin's skeleton is missing. The car may not load.  
How to fix it: Add the skeleton modelbin or fix the skeleton path in the Carbin Editor.

**REF-003**  
Why it happens: The ambient occlusion texture is missing; the part looks flat but works.  
How to fix it: Add the AO swatchbin or pick another one in the Carbin Editor.

**REF-004**  
Why it happens: A material points to a .materialbin that is neither in the mod nor in the game. The mesh renders wrong.  
How to fix it: Add the materialbin or pick an existing material in the Modelbin Editor.

**REF-005**  
Why it happens: The file was found only by its name in another folder. Whether the game finds it there is not sure.  
How to fix it: Move the file to the folder the path names, or fix the path.

**REF-006**  
Why it happens: A texture used by a material is missing.  
How to fix it: Add the swatchbin or change the texture path in the material.

**REF-007**  
Why it happens: A materialbin points to a shader that is neither in the mod nor in the game.  
How to fix it: Use a materialbin that refers to an existing shader.

**REF-008**  
Why it happens: Some references point to the game and could not be checked (no game folder or database set).  
How to fix it: Set the game folder in Setup and build the database, then validate again.

**REF-009**  
Why it happens: A material has neither a materialbin link nor its own parameters, so it has no look.  
How to fix it: Assign a material in the Modelbin Editor.

### Shaders

**SHD-002**  
Why it happens: Some texture parameters have no path. They use the shader's default texture.  
How to fix it: Usually fine; set a path if the part looks wrong.

**SHD-003**  
Why it happens: Some texture parameters have no path. They use the shader's default texture.  
How to fix it: Usually fine; set a path if the part looks wrong.

### Unsupported files

**UNS-001**  
Why it happens: Files of a type this validator does not know. They are packed but not checked.  
How to fix it: Nothing to do unless the files are not needed; then remove them to keep the mod small.

### VAL

**VAL-001**  
Why it happens: Some data had an unexpected layout and was skipped while following references.  
How to fix it: Usually harmless; if parts are missing in game, rebuild the file mentioned here.

### Game versions

**VER-001**  
Why it happens: The modelbin is from another game than the target you picked.  
How to fix it: Convert it with the Conversion Tool to the target game.

**VER-002**  
Why it happens: The mod mixes modelbins from different games.  
How to fix it: Convert all modelbins to the same game with the Conversion Tool.

**VER-003**  
Why it happens: The carbin is from another game than the target you picked.  
How to fix it: Convert the carbin with the Conversion Tool.

**VER-004**  
Why it happens: The carbin and the modelbins come from different games.  
How to fix it: Convert them to the same game with the Conversion Tool.

**VER-005**  
Why it happens: The texture is in the Xbox tiled format, but the mod is for PC. It shows as noise in game.  
How to fix it: Convert the swatchbin to PC in the Swatchbin Editor or the Conversion Tool.

**VER-006**  
Why it happens: FH4 and FH5 share these versions, so the game cannot be told apart. Only for information.  
How to fix it: Nothing to do.

### Weather and flags (car check)

**WEA-001**  
Why it happens: The red vertex color is one mid value on every vertex of these meshes (builds before 1.0.1.0 wrote red 128). The game reads the height of each vertex from red (height above the ground times 0.5), so dirt and snow cannot build up from the ground on them. Original body parts have this ramp; small hidden parts may be 0 or 1 on purpose and are not reported.  
How to fix it: Open the modelbin in the Modelbin Editor and press Fix weather data: it writes the height into red without building the part again. Building it again with the Modelbin Creator of version 1.0.1.0 or newer does the same. Interior parts are white on purpose and are not reported.

**WEA-002**  
Why it happens: UV4 of these meshes is a copy of another UV layout, the livery layout that builds before 1.0.1.0 wrote there. The game tiles rain, wetness, splash, dirt and snow textures over UV4, so they are stretched over the whole part instead of tiling like on the neighbouring parts. Lights, emblems and engine parts of original cars have their own UV4 and are not reported.  
How to fix it: Open the modelbin in the Modelbin Editor and press Fix weather data: it writes the projection into UV4 without building the part again. Building it again with the Modelbin Creator (TC4 off in Import UV channels) does the same.

**WEA-003**  
Why it happens: These meshes have no UV4, so the game has nothing to place rain, wetness, dirt and snow with.  
How to fix it: Build the part again with the Modelbin Creator; it always writes UV4.

**WEA-004**  
Why it happens: This exterior model takes no weather or damage effect. Original exterior parts take all of them; only hidden parts such as underbody pieces have them off.  
How to fix it: If the part is visible, switch Snow, Dirt, Wet and rain, Damage and Scratches on in the Carbin Editor, or use Weather and damage > Set all like FH6.

**WEA-005**  
Why it happens: This interior model has dirt switched on. No interior model of the original cars takes dirt (they take snow and scratches, some also damage or rain).  
How to fix it: Use Weather and damage > Set all like FH6 in the Carbin Editor, or switch dirt off for this model.

**WEA-006**  
Why it happens: An effect is switched on in the carbin, but the modelbin has no data that makes it work (no height in the red vertex color for dirt, no projected UV4 for wetness). The flag changes nothing in game.  
How to fix it: Press Fix weather data in the Modelbin Editor, build the modelbin again with the Modelbin Creator of version 1.0.1.0 or newer, or switch the flag off.

### General

**WRN-001**  
Why it happens: Leftover system or editor files (Thumbs.db, .DS_Store, .bak and similar).  
How to fix it: Delete them before packing the mod.

**WRN-002**  
Why it happens: A very large file. It works, but makes the mod slow to download and load.  
How to fix it: Check whether textures can be smaller or meshes simpler.

**WRN-003**  
Why it happens: The file is larger than the check limit, so it was not fully checked.  
How to fix it: Nothing to fix; results for this file are incomplete.

## Still stuck

Open Support in the menu: copy the details of the error window,  write on Discord to jsyxn or by email to info@justyin-dev.de.
