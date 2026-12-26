# Sends models from Blender to ForzaCreator.
# Copyright (c) 2026 Justyn. MIT License.
#
# Blender: Edit > Preferences > Add-ons > Install from Disk, then choose this file.
# The panel is in the sidebar of the 3D view (N), tab "ForzaCreator".

bl_info = {
    "name": "ForzaCreator",
    "author": "Justyn",
    "version": (1, 0, 0),
    "blender": (3, 6, 0),
    "location": "3D View > Sidebar > ForzaCreator",
    "description": "Sends models to ForzaCreator",
    "category": "Import-Export",
}

import json
import os
import re
import subprocess
import sys

import bpy
from bpy.app.handlers import persistent

PAGES = (
    ("creator", "Modelbin Creator", "Build a modelbin from the model"),
    ("viewer", "3D Viewer", "Only look at the model"),
    ("wheel", "Wheel Maker", "Make a rim from the model"),
    ("bake", "Texture Baker", "Calculate normal map and shadows"),
)


def data_folder():
    """The folder ForzaCreator keeps its data in."""
    own = os.environ.get("FORZACREATOR_DATA_DIR")
    if own:
        return own
    home = os.path.expanduser("~")
    if sys.platform == "darwin":
        return os.path.join(home, "Library", "Application Support", "ForzaCreator")
    config = os.environ.get("XDG_CONFIG_HOME", "")
    return os.path.join(config if os.path.isabs(config) else os.path.join(home, ".config"), "ForzaCreator")


def start_app(context):
    """Brings the app to the front, or starts it."""
    program = bpy.path.abspath(context.preferences.addons[__name__].preferences.program)
    if program and sys.platform == "darwin" and program.rstrip("/").endswith(".app"):
        command = ["open", program]
    elif program:
        command = [program]
    elif sys.platform == "darwin":
        command = ["open", "-b", "de.justyin-dev.forzacreator"]
    else:
        command = ["forzacreator"]
    # A running app on Linux finds the request by itself; a second window is not needed.
    if sys.platform != "darwin" and context.scene.forzacreator.started:
        return
    subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    context.scene.forzacreator.started = True


def export(context, selected_only):
    """Writes the GLB and returns its name."""
    folder = os.path.join(data_folder(), "Blender")
    os.makedirs(folder, exist_ok=True)
    stem = os.path.splitext(os.path.basename(bpy.data.filepath))[0] or "untitled"
    name = re.sub(r"[^\w\-. ]", "_", stem) + ".glb"
    wanted = {
        "filepath": os.path.join(folder, name),
        "export_format": "GLB",
        "use_selection": selected_only,
        "use_visible": not selected_only,
        "export_apply": context.scene.forzacreator.modifiers,
        "export_yup": True,
        "export_animations": False,
        "export_skins": False,
        "export_morph": False,
    }
    # The names of the options change between Blender versions.
    known = bpy.ops.export_scene.gltf.get_rna_type().properties.keys()
    bpy.ops.export_scene.gltf(**{k: v for k, v in wanted.items() if k in known})
    return name


def send(context, page, selected_only):
    name = export(context, selected_only)
    folder = os.path.join(data_folder(), "Blender")
    temporary = os.path.join(folder, "request.tmp")
    with open(temporary, "w", encoding="utf-8") as file:
        json.dump({"file": name, "page": page}, file)
    os.replace(temporary, os.path.join(folder, "request.json"))


class ForzaCreatorSettings(bpy.types.PropertyGroup):
    page: bpy.props.EnumProperty(name="Open in", items=PAGES, default="creator")
    selected_only: bpy.props.BoolProperty(name="Selected objects only", default=False)
    modifiers: bpy.props.BoolProperty(name="Apply modifiers", default=True)
    on_save: bpy.props.BoolProperty(
        name="Update when saving",
        description="Writes the model again whenever the .blend file is saved; ForzaCreator reloads it",
        default=False,
    )
    started: bpy.props.BoolProperty(default=False, options={"HIDDEN", "SKIP_SAVE"})


class ForzaCreatorPreferences(bpy.types.AddonPreferences):
    bl_idname = __name__

    program: bpy.props.StringProperty(
        name="ForzaCreator",
        description="Program to start. Empty: the installed app on a Mac, or 'forzacreator' in the search path on Linux",
        subtype="FILE_PATH",
    )

    def draw(self, _context):
        self.layout.prop(self, "program")


class FORZACREATOR_OT_send(bpy.types.Operator):
    bl_idname = "forzacreator.send"
    bl_label = "Send to ForzaCreator"
    bl_description = "Exports the model and opens it in ForzaCreator"

    def execute(self, context):
        settings = context.scene.forzacreator
        if settings.selected_only and not context.selected_objects:
            self.report({"ERROR"}, "Nothing is selected")
            return {"CANCELLED"}
        if context.mode != "OBJECT":
            bpy.ops.object.mode_set(mode="OBJECT")
        try:
            send(context, settings.page, settings.selected_only)
        except (OSError, RuntimeError) as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        try:
            start_app(context)
        except OSError:
            self.report({"WARNING"}, "The model is ready, but ForzaCreator could not be started. Open it yourself, or set its place in the add-on preferences")
            return {"FINISHED"}
        self.report({"INFO"}, "Sent to ForzaCreator")
        return {"FINISHED"}


class FORZACREATOR_PT_panel(bpy.types.Panel):
    bl_label = "ForzaCreator"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "ForzaCreator"

    def draw(self, context):
        settings = context.scene.forzacreator
        for name in ("page", "selected_only", "modifiers", "on_save"):
            self.layout.prop(settings, name)
        self.layout.operator(FORZACREATOR_OT_send.bl_idname, icon="EXPORT")


@persistent
def after_save(*_):
    settings = getattr(bpy.context.scene, "forzacreator", None)
    if settings and settings.on_save:
        try:
            export(bpy.context, settings.selected_only)
        except (OSError, RuntimeError) as error:
            print("ForzaCreator:", error)


CLASSES = (ForzaCreatorSettings, ForzaCreatorPreferences, FORZACREATOR_OT_send, FORZACREATOR_PT_panel)


def register():
    for cls in CLASSES:
        bpy.utils.register_class(cls)
    bpy.types.Scene.forzacreator = bpy.props.PointerProperty(type=ForzaCreatorSettings)
    bpy.app.handlers.save_post.append(after_save)


def unregister():
    if after_save in bpy.app.handlers.save_post:
        bpy.app.handlers.save_post.remove(after_save)
    del bpy.types.Scene.forzacreator
    for cls in reversed(CLASSES):
        bpy.utils.unregister_class(cls)


if __name__ == "__main__":
    register()
