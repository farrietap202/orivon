"""Blender headless 3D procedural scene generator (invoked out-of-process via `blender --background --python`)."""
import sys

def main():
    try:
        import bpy  # type: ignore
    except ImportError:
        print("Blender bpy runtime not present; execute via `blender --background --python blender_scene.py`")
        return 0
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=3, radius=1.2, location=(0, 0, 0))
    bpy.ops.object.light_add(type="AREA", location=(4, -4, 5))
    bpy.ops.object.camera_add(location=(0, -6, 2))
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE_NEXT"
    scene.render.resolution_x = 1280
    scene.render.resolution_y = 720
    if len(sys.argv) > 1:
        scene.render.filepath = sys.argv[-1]
        bpy.ops.render.render(write_still=True)
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
