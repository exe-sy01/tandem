"""Bootstrap a temporary uv when the system only has a stock Python."""
import hashlib
import io
import json
import platform
import sys
import urllib.request
import zipfile
from pathlib import Path

wheels = {
    "win_amd64": "88a2190810684830a1ba4bb1cf8fb06b0308988a1589559404259d295260891c",
    "manylinux_2_17_x86_64.manylinux2014_x86_64": "4366dd740ac9ad3ec50a58868a955b032493bb7d7e6ed368289e6ced8bbc70f3",
    "manylinux_2_28_aarch64": "33e50f208e01a0c20b3c5f87d453356a5cbcfd68f19e47a28b274cd45618881c",
}
tag = ("win_amd64" if sys.platform == "win32" else
       "manylinux_2_28_aarch64" if platform.machine() == "aarch64" else
       "manylinux_2_17_x86_64.manylinux2014_x86_64")
with urllib.request.urlopen("https://pypi.org/pypi/uv/0.9.30/json", timeout=35) as f:
    wheel = next(w for w in json.load(f)["urls"] if w["filename"].endswith("-" + tag + ".whl"))
if not wheel["url"].startswith("https://files.pythonhosted.org/"):
    raise ValueError("Unexpected uv download host")
with urllib.request.urlopen(wheel["url"], timeout=90) as f:
    data = f.read(48 * 1024 * 1024)
if hashlib.sha256(data).hexdigest() != wheels[tag]:
    raise ValueError("uv download failed verification")
dest = Path(sys.argv[1])
with zipfile.ZipFile(io.BytesIO(data)) as z:
    dest.write_bytes(z.read(next(n for n in z.namelist() if n.endswith("/" + dest.name))))
dest.chmod(0o700)
