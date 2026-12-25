# Getting Started with ForzaCreator

ForzaCreator is a native app for macOS and Linux, written in Rust, for viewing, editing, and converting Forza Motorsport and Forza Horizon game asset files.

## The fastest way in

- **First Mod Guide** (in the menu and on the start page) walks from the game files to a finished mod, one step at a time. Each step opens the tool you need.
- **Drop a file anywhere.** A car ZIP, modelbin, carbin, texture, FBX or OBJ dropped on the window opens in the tool that fits it. For a car ZIP you choose between the 3D Viewer, the Mod Validator, the Carbin Editor and the Lights Editor.
- **Ctrl+K** jumps to the search box: type a tool, a task such as "texture" or "check", or part of a recent file name.
- **Recent files** on the start page open the last files again with one click.
- The **status bar** at the bottom shows the current tool and the last message.

The menu is grouped by task: **Car** (Carbin Editor, Lights Editor, Manufacturer Colors, Physics Definition Creator), **Models** (Modelbin Editor, Modelbin Creator, Conversion Tool), **Textures & Materials**, **Check & Package** (Mod Validator, Zip Viewer), **More Tools** and **Help**.

---

## System Requirements

| Requirement | Details |
|---|---|
| macOS | 12 or newer, Apple silicon or Intel |
| Linux | 64-bit PC (x86_64) or ARM (aarch64), glibc 2.28 or newer |
| Graphics | Metal on the Mac, Vulkan or OpenGL on Linux |

---

## Installation

- **macOS:** move `ForzaCreator.app` to Applications. On the first start, right-click it and choose Open, because it is not signed with an Apple developer certificate.
- **Linux:** unpack the archive and run `./install.sh`. It installs for the current user, without root. `./install.sh --remove` removes it again.

---

## First Launch - Game Setup

On first launch you will be taken to the **Home** page. Before using any editor you should configure your game directories so that the app can resolve asset paths correctly.

1. Click the **Game Setup** button in the bottom bar on the Home page, or navigate to **Settings, Game Setup** from the nav bar.
2. In the Setup page, point each game entry to the root installation folder of the corresponding Forza title (e.g. the folder that contains `media\` or `content\`).
3. Click **Save**.

**Recommended:** 
Click the Build Database button to build a database file of game assets for faster backend browsing. 

**Recommended:** 
Use the material library to build a library of materials from the game files.
This allows you to easily reuse and edit material blobs across any modelbin, especially the material shader parameters.

The app stores these paths in a local settings file (`SettingsConfig`) so they persist between sessions.

---

## Opening Files

Most editors support **drag-and-drop**. Simply drag a supported file directly onto the page.

Alternatively, each page has an **Open** button (or a file picker button in the toolbar) that opens a standard file dialog.

---

## Navigation

Use the **left navigation bar** (NavigationView) to switch between tools. See the [Navigation Guide](navigation.md) for a full breakdown of every page.


---

## Page Descriptions

| Page | Description |
|---|---|
| **Home** | Landing page with quick-launch tiles and links to documentation. |
| **3D Viewer** | Interactive 3D viewport for previewing model assets. Supports meshes, skeletons, locators, and animations. |
| **Carbin Editor** | Open and edit `.carbin` bundle archives that define a car's scene graph, parts hierarchy, and model references. |
| **Modelbin Editor** | Inspect and modify `.modelbin` files - materials, meshes, skeletons, vertex layouts, and shader parameters. |
| **Wheel Maker** | Turn a wheel model (OBJ or FBX) into a replacement for a stock FH6 rim, with fitment, finishes and baked ambient occlusion. |
| **Swatchbin Editor** | View, edit, and create `.swatchbin` texture atlas files. Supports Xbox and PC format variants. |
| **FXB Viewer** | Browse FXB files and inspect their property tree. |
| **Materials** | View and edit individual material definitions extracted from model bundles. |
| **Materials & Shaders** | Workspace for editing shader parameters and material libraries across multiple assets. |
| **Lights Editor** | Configure car scene lighting - edit light entries and presets. |
| **Physics Definition** | View and edit physics body definitions for car models. |
| **String Tables** | Browse and search game string tables (localisation data). |
| **BXML Editor** | Open and edit Binary XML (BXML) asset files. |
| **Conversion Tool** | Batch convert car scene assets between game versions. |
| **Create Zip** | Package files into a Zip archive for deployment or sharing. Supports extraction of minizip. |
| **Create Modelbin** | Build a new `.modelbin` file from imported geometry and materials. |
| **Game Setup** | Configure game installation directories used for asset path resolution. |

---

## Updating the App

Replace the application folder with the contents of a newer release. Settings and preferences are stored separately and will not be lost.
