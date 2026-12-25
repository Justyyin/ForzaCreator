# ForzaCreator - Tutorial

This tutorial explains how every feature works, what to watch out for, and what
currently does not work. It is written for the Open Beta line (1.0.0.x).
Keep an eye on the **Change Logs** entry in the footer for what changed between
versions.

---

## 1. First Start - Game Setup

Almost every tool benefits from a configured game directory. Do this first.

1. Open **Settings** (gear icon, bottom left) and go to **Game Setup**, or use
   the **Game Setup** button on the Home page.
2. Point **Forza Horizon 4**, **Forza Horizon 5** and/or **Forza Horizon 6** to
   the root folder of the installation - the folder that contains `media\`.
3. Save. The app validates the folder (it checks for the game executables and
   the `media` folder) and remembers it.

**What works:**
- Automatic detection: the app searches all Steam
  libraries (including secondary drives) and the common install folders on
  every fixed drive. In most cases pressing "auto detect" is enough.
- The header shows a live status dot: **green** = connected to a game folder
  (FH5/FH6 + path), **red** = not connected. Click it to jump straight back
  into Game Setup.

**Watch out:**
- If you move the game to another drive or folder, the status turns red -
  simply run Game Setup again.
- The Xbox/MS Store version installs into `XboxGames` - detection covers it,
  but you can also pick the folder manually.

**Why it matters:** with a configured game root the app can resolve
`game:\media\...` paths on its own - material lookup in the 3D Viewer, the
Materials & Shaders workspace, and the automatic in-game path detection in the
Carbin Editor all depend on it.

---

## 2. 3D Viewer (Model View)

The interactive viewport for previewing car models and scenes.

**Loading:**
- Drag & drop `.modelbin`, `.carbin`, `.lightsbin`, locator/animation files or
  whole `.zip` archives onto the page, or use **Open**.
- Multiple files open in tabs; each tab is its own scene.

**The scene tree (left):**
- Every entry has a checkbox that shows/hides that mesh, model, light group or
  locator in the viewport. Parent checkboxes cascade to their children.
- **Model Properties > Mesh Enable** shows and toggles the visibility of the
  current selection - it stays in sync with the tree checkboxes. With several
  meshes selected (Ctrl+Click) it toggles all of them at once.
- Use the **Target Scope** dropdown next to the model selector to switch
  between a single mesh and the whole model when editing transforms.

**Editing:**
- Position / Rotation / Scale / Pivot Offset in Model Properties; the gizmo in
  the viewport moves the selection directly.
- **Materials**: assign a different material or tweak material options and
  texture transformations. Changes are previewed live.
- **Names**: rename meshes and materials; the new names are written into the
  file when the modelbin is saved.
- **UV Maps**: inspect the UV channels of the selected mesh.
- Toggles for grid, single-color mode, bone & mesh pivot markers, locators,
  skeleton display and animation playback (where applicable).
- **Export**: save the visible scene (or selection) as FBX or OBJ.

**What works:** LOD filtering, damage meshes, carbin model instances,
manufacturer color previews, car paint with correct flake UV tiling.

**Watch out:**
- Very large modelbins can stutter briefly while GPU buffers upload. The
  remaining synchronous load paths are being migrated to asynchronous
  streaming for the 1.1 line.
- Renames are only written to disk when you save the file - closing without
  saving discards them.

**What does not work (yet):**
- The viewport runs on the wgpu renderer (Metal, Vulkan or OpenGL). 

---

## 3. Modelbin Editor

Inspect and modify `.modelbin` files: materials, meshes, skeletons, vertex
layouts and shader parameters.

**Use it when** you need to change material bindings or shader parameters of an
existing modelbin without rebuilding it from scratch.

**Watch out:** keep a backup of the original file - the editor writes the file
in place when you save.

---

## 4. Modelbin Creator

Build a new `.modelbin` from imported geometry (FBX/OBJ).

**Workflow:**
1. Import geometry and pick the LOD layout.
2. Assign materials per mesh. Meaningful material names in the source file
   (body, glass, tyres, lights) make this much faster.
3. Set render flags (opaque, decal, transparent, shadow, ...) and mirror /
   normal options if the model comes from another coordinate system.
4. Build and save.

**Watch out:**
- LOD flag names must match the game's expectations (LOD0 ... LOD5, LODS).
- If normals look inverted, use Recalculate Normals or Flip Faces - do not
  apply both unless you know the source was double-flipped.

---

## 5. Carbin Editor

Edit `.carbin` files - the scene graph that tells the game which models a car
consists of.

**What you can edit:**
- Parts (non-upgradable and upgradable) and the models attached to them.
- Per-model draw groups (exterior, cockpit, shadow, hood, reflection, ...),
  LOD flags, Horizon ID and version (FH5/FH6).
- AO swatchbin links - copy them from a donor carbin or pick a swatchbin file.
- The skeleton path (`game:\media\cars\<car>\scene\_skeleton.modelbin`).

**Adding models:**
- Pick a `.modelbin` from anywhere on disk. If it lives inside a configured
  game folder (e.g. you picked an original file from
  `media\cars\NIS_SilviaK_92\scene\`), the editor detects the real in-game
  `game:\...` path automatically and adds the model without asking.
- Files outside any known game folder still show the manual "Set Model Path"
  prompt - custom mod files usually belong under
  `game:\media\cars\<yourcar>\scene\`.
- Picking a `.carbin` imports models from it via a searchable picker.

**Watch out:**
- Draw groups decide when the game draws a part (exterior vs cockpit vs
  shadow). Wrong groups are the most common reason a part does not show.
- Horizon IDs must stay unique per car - use Duplicate and let the editor
  assign the next free ID.
- Saving writes the carbin in place; keep a backup when experimenting.

---

## 6. Conversion Tool

Batch-convert car scene assets (modelbins, materials, carbin references)
between game versions - primarily FH6 to FH5.

**Watch out:**
- Converted modelbins can carry material parameters that behave differently in
  the target game; check transparency in the 3D Viewer before shipping.
- The advanced VLay blob patch and ordinal/name swapping are expert options -
  leave them at their defaults unless a conversion specifically needs them.

---

## 7. Materials & Shaders Workspace

Edit shader parameters and material libraries across multiple assets.

**What works:** the workspace resolves `game:\...` paths against your
configured game folder, so materials are loaded straight out of the game
archives. Build a material library once and reuse material blobs (especially
shader parameters) across any modelbin.

**Watch out:** material changes are saved per file - saving from the workspace
writes the material file, it does not retro-patch modelbins that reference it
unless you run the assign/save flow there.

---

## 8. Material Extractor

View and edit individual material definitions extracted from model bundles.

**Use it when** you want to see exactly which shader parameters one material
carries, or to export a material blob for reuse in the Modelbin Creator.

---

## 9. Manufacturer Colors

Browse and edit manufacturer paint colors (the in-game paint presets).

**Watch out:** manufacturer paint previews in the 3D Viewer use a dedicated
channel-4 overlay; how a color looks in the viewport can differ slightly from
the game's showroom lighting.

---

## 10. Swatchbin Editor

View, edit and create `.swatchbin` texture atlas files (PC and Xbox variants).

**Watch out:** swatchbins are referenced by path from materials and carbins -
renaming a swatchbin file breaks those references.

---

## 11. Lights Editor

Configure car scene lighting: light entries, colors, positions and presets.

**Watch out:** lights belong to a scene - preview them in the 3D Viewer with
the corresponding lightsbin loaded before saving.

---

## 12. Physics Definition Creator

View and edit physics body definitions bound to car models.

**Watch out:** physics definitions are tightly coupled to the model's bone
names - renaming bones in a modelbin without updating the physics definition
(or vice versa) breaks the binding.

---

## 13. Zip Viewer / Create Zip

Package files into a zip archive ready for deployment, or inspect/extract
existing minizip-based game archives.

**Use it when** you need to see what a game zip actually contains, or to build
the final archive layout for a mod.

---

## 14. FXB Editor

Browse FXB files and inspect their property tree.

**What it is:** a viewer/editor for ForzaTech binary property files - read-only
inspection for most entries.

---

## 15. BXML Editor, Car Scene XML, String Tables

- **BXML Editor**: open and edit Binary XML asset files (car configuration
  data, tuning entries, ...).
- **Car Scene XML**: view and edit the XML scene descriptions.
- **String Tables**: browse and search game string tables (localisation data).

**Watch out:** XML/BXML files are often referenced from carbins by exact path
and name - keep both in sync when renaming.

---

## 16. Auto-Save & Session Restore

**What works:**
- Auto-save takes a snapshot of your current work every 100 seconds by default.
- You can switch auto-save off or set any interval from 10 to 3600 seconds in
  **Settings**; the setting applies immediately and is stored per user.
- If the app crashes, the next start offers to **restore the session** from the
  last snapshot.

**Watch out:** session restore currently covers the Modelbin Creator; other
pages keep their unsaved-changes prompt but do not snapshot yet.

---

## 17. Updates

The **Update** entry in the nav bar checks this GitHub repository for a newer
release (including pre-releases) and offers a download link. The app also
checks silently at startup and every 6 hours while it runs - the info bar
appears on its own when an update exists.

---

## Known Issues & Limitations (Open Beta)

Being upfront about what does not work saves you hours:

- Very large models can briefly freeze the UI while loading/GPU buffers
  upload; asynchronous streaming for the remaining load paths is planned.
- Mesh and material renames are written on save; closing without saving
  discards them.
- Session restore (crash recovery) currently supports the Modelbin Creator.

---

## Support & Bug Reports

- **Discord**: Paris Club (`discord.gg/fh5`) - ask in the modding channels.
- **GitHub**: issues and releases at `github.com/Justyyin/ForzaCreator`.
- When reporting a bug, write what you did, the text of the error window and the name of the
  file. Start the app in a terminal to see more: `ForzaCreator.app/Contents/MacOS/forzacreator`
  on a Mac, `forzacreator` on Linux.
