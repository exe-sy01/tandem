"""Tandem Blender recording hooks. The mesh sampler is embedded at installation."""
import bpy
import json
import os
import time
from pathlib import Path
from contextlib import contextmanager
from bpy.app.handlers import persistent
from mathutils import Vector

# SAMPLER

root = Path(__file__).resolve().parents[2] / "recordings"
key = "tandem_record_" + root.parent.name
busy = False
last = 0
previous = None
take = None
size = 0
number = 0
disabled = False


def capture(graph=None, force=False):
    global busy, last, previous, take, size, number, disabled
    if busy or disabled or (root.parent / "paused").exists():
        return
    if not force and (number >= 100 or (number >= 8 and previous and len(previous) > 250000)) and time.monotonic() - last < 0.16:
        return
    busy = True
    try:
        if not bpy.context.scene or bpy.app.is_job_running("RENDER"):
            return
        scene = snapshot(graph)
        if not scene["objects"] and previous is None:
            return
        data = json.dumps(scene, allow_nan=False, separators=(",", ":")).encode()
        if previous == data or len(data) > 8000000:
            return
        if take is None:
            root.mkdir(parents=True, exist_ok=True)
            size = sum(f.stat().st_size for f in root.glob("*/*.json") if f.is_file())
            take = root / (time.strftime("%Y-%m-%d %H-%M-%S") + "-%d-%d" % (os.getpid(), time.time_ns()))
            take.mkdir()
        if size + len(data) > 512 * 1024 * 1024 or number >= 2000:
            (take / "full").touch()
            disabled = True
            return
        tmp = take / "pending"
        tmp.write_bytes(data)
        tmp.replace(take / ("%06d.json" % number))
        size += len(data)
        number += 1
        previous = data
        last = time.monotonic()
    except Exception as exc:
        print("Tandem preview skipped:", exc)
    finally:
        busy = False


@persistent
def changed(scene, graph):
    if graph and graph.mode == 'VIEWPORT' and scene == bpy.context.scene:
        capture(graph)


@persistent
def checkpoint(*args):
    capture(force=True)


def register():
    for hooks, fn in [(bpy.app.handlers.depsgraph_update_post, changed),
                      (bpy.app.handlers.save_pre, checkpoint),
                      (bpy.app.handlers.render_init, checkpoint)]:
        if fn not in hooks:
            hooks.append(fn)


def unregister():
    for hooks, fn in [(bpy.app.handlers.depsgraph_update_post, changed),
                      (bpy.app.handlers.save_pre, checkpoint),
                      (bpy.app.handlers.render_init, checkpoint)]:
        if fn in hooks:
            hooks.remove(fn)


@contextmanager
def record():
    # A normal agent-launched Blender already has the startup hooks.
    for fn in bpy.app.handlers.depsgraph_update_post:
        state = getattr(fn, "__globals__", {})
        if state.get("key") == key:
            yield state["checkpoint"]
            state["checkpoint"]()
            return
    # Combine nearby MCP calls without leaving any callbacks installed between them.
    cached = bpy.app.driver_namespace.get(key)
    if cached and time.monotonic() - cached[0] < 300 and cached[1] is not record:
        with cached[1]() as save:
            yield save
        return
    register()
    try:
        checkpoint()
        yield checkpoint
    finally:
        unregister()
        checkpoint()
        bpy.app.driver_namespace[key] = (time.monotonic(), record)

