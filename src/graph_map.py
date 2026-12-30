"""Local structural extraction only. Run isolated, with a private scratch cwd."""
import contextlib
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import sys

root, manifest, saved = map(Path, sys.argv[1:4])
budget = int(sys.argv[4])
root = root.resolve(strict=True)
# Rust supplies only approved project-relative names from the path index.
fingerprints = {}
for name in json.loads(manifest.read_bytes()):
    path = root / name
    try:
        if path.resolve(strict=True) != path or not path.is_file():
            continue
        with path.open("rb") as stream:
            data = stream.read(2 * 1024 * 1024 + 1)
        if len(data) <= 2 * 1024 * 1024 and b"\0" not in data:
            fingerprints[name] = hashlib.sha256(data).hexdigest()
    except OSError:
        continue

old = {}
if saved.is_file() and saved.stat().st_size <= budget and sys.argv[5] == "refresh":
    try:
        with gzip.open(saved, "rb") as f:
            old = json.loads(f.read(96 * 1024 * 1024 + 1))
        if old.get("version") != 1 or old.get("root") != str(root):
            old = {}
    except (ValueError, OSError, EOFError, AttributeError):
        old = {}

before = old.get("hashes", {})
changed = {p for p, h in fingerprints.items() if h != before.get(p)}
# File additions/deletions or renames can change ambiguous imports anywhere.
if before.keys() != fingerprints.keys():
    changed = set(fingerprints)
nodes = old.get("nodes", [])
edges = old.get("edges", [])
if changed:
    by_id = {n["id"]: n["source_file"] for n in nodes}
    # Refresh direct neighbours too so renamed callees drop stale links.
    adjacent = set()
    for edge in edges:
        a, b = by_id.get(edge["source"]), by_id.get(edge["target"])
        if a in changed or b in changed:
            adjacent.update((a, b))
    changed.update(adjacent.intersection(fingerprints))
    nodes = [n for n in nodes if n["source_file"] in fingerprints and n["source_file"] not in changed]
    retained = {n["id"] for n in nodes}
    edges = [e for e in edges if e["source"] in retained and e["target"] in retained]
    with contextlib.redirect_stdout(sys.stderr):
        from graphify.extract import extract
        fresh = extract([root / p for p in sorted(changed)], root=root,
                        cache_root=Path.cwd(), parallel=False,
                        resolution_context_nodes=nodes, resolution_context_edges=edges)
    if fresh.get("failed_sources"):
        raise RuntimeError("Could not parse %d files. Check the Graphify runtime." % len(fresh["failed_sources"]))
    for node in fresh["nodes"]:
        name = node.get("source_file", "").replace("\\", "/")
        if name not in fingerprints or not node.get("id") or not node.get("label"):
            continue
        nodes.append(dict(id=node["id"], label=str(node["label"])[:160],
                          source_file=name, source_location=str(node.get("source_location", ""))[:30],
                          file_type="code", **{k: True for k in ("_callable", "_callable_class") if node.get(k)}))
    known = {n["id"] for n in nodes}
    seen = set()
    for e in fresh["edges"]:
        a, b, rel = e.get("source"), e.get("target"), e.get("relation", "")
        if a not in known or b not in known or a == b or (a, b, rel) in seen:
            continue
        seen.add((a, b, rel))
        edges.append(dict(source=a, target=b, relation=rel[:64],
                          confidence="EXTRACTED" if e.get("confidence") == "EXTRACTED" else "INFERRED"))
elif not fingerprints:
    nodes, edges = [], []

if len(nodes) > 120000 or len(edges) > 400000:
    raise ValueError("Too many symbols or connections. Open a smaller project folder.")
if changed or not fingerprints:
    payload = json.dumps(dict(version=1, root=str(root), hashes=fingerprints, nodes=nodes, edges=edges),
                         separators=(",", ":")).encode()
    if len(payload) > 96 * 1024 * 1024:
        raise ValueError("Graph is too large. Open a smaller project folder.")
    packed = gzip.compress(payload, compresslevel=3)
    if len(packed) > budget:
        raise ValueError("Graph exceeds this project’s storage limit. Raise the limit or narrow the project.")
    # Rust publishes only after validating the output and checking for cancellation.
    Path("new.gz").write_bytes(packed)

def line(n):
    match = re.search(r"\d{1,8}", n["source_location"])
    return int(match[0]) if match else 1

ids = {n["id"]: i for i, n in enumerate(nodes)}
json.dump(dict(files=len(fingerprints), parsed=len(changed),
               nodes=[(n["label"], n["source_file"], line(n)) for n in nodes],
               edges=[(ids[e["source"]], ids[e["target"]], e["relation"], e["confidence"] != "EXTRACTED")
                      for e in edges]), sys.stdout, separators=(",", ":"))
