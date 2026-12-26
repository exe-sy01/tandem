"""Read-only Blender bridge. Tandem supplies a unique local preview directory."""
import bpy
from mathutils import Vector
import json
import time
from pathlib import Path

folder = Path(__TANDEM_FOLDER__)
scene_id = bpy.context.scene.as_pointer()
previous = None


def snapshot(graph=None):
    objects = []
    budget = 6000
    vertex_budget = 24000
    if graph is None:
        graph = bpy.context.evaluated_depsgraph_get()
    for obj in bpy.context.view_layer.objects:
        if obj.type != "MESH" or not obj.visible_get():
            continue
        item = obj.evaluated_get(graph)
        mesh = item.data
        mat = item.matrix_world
        verts = mesh.vertices
        count = len(mesh.polygons)
        if not count:
            continue
        box = count > budget or len(verts) > vertex_budget or len(mesh.loops) > 32000
        if box:
            points = [list(mat @ Vector(p)) for p in item.bound_box]
            faces = [[0,1,2,3],[4,7,6,5],[0,4,5,1],[1,5,6,2],[2,6,7,3],[3,7,4,0]]
        else:
            points = [list(mat @ v.co) for v in verts]
            faces = [list(p.vertices) for p in mesh.polygons if len(p.vertices) <= 64]
            budget -= count
            vertex_budget -= len(verts)
        material = item.active_material
        color = None
        if material:
            rgb = material.diffuse_color
            if material.node_tree:
                node = next((n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
                if node and node.inputs.get("Base Color"):
                    rgb = node.inputs["Base Color"].default_value
            color = [round(255 * min(1, max(0, v)) ** (1 / 2.2)) for v in rgb[:3]]
        objects.append(dict(name=obj.name, points=points, faces=faces, bounds=box, color=color))
        if len(objects) >= 64:
            break
    return dict(scene=bpy.context.scene.name, file=Path(bpy.data.filepath).name or "Unsaved", objects=objects)


def update():
    global previous
    try:
        if (not __TANDEM_ONESHOT__ and time.time() - (folder / "active").stat().st_mtime > 12) or bpy.context.scene.as_pointer() != scene_id:
            return None
        data = json.dumps(snapshot(), allow_nan=False, separators=(",", ":"))
        if data != previous:
            tmp = folder / "pending"
            tmp.write_text(data, encoding="utf-8")
            tmp.replace(folder / "scene.json")
            previous = data
        (folder / "heartbeat").touch()
        return 1.5
    except FileNotFoundError:
        return None
    except PermissionError:
        return 2.0


# Re-pasting the connection replaces its timer instead of creating a second publisher.
key = "tandem_" + folder.name
old = bpy.app.driver_namespace.get(key)
if old and bpy.app.timers.is_registered(old):
    bpy.app.timers.unregister(old)
if update() is not None and not __TANDEM_ONESHOT__ and not bpy.app.background:
    bpy.app.driver_namespace[key] = update
    bpy.app.timers.register(update, first_interval=1.5)

