"""Private single-model AirLLM worker. Launched by Tandem with Python -I."""
import hmac
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import re
import sys
import time

from airllm import AutoModel
from transformers import TextStreamer

folder, port, context, auth = sys.argv[1:]
folder = Path(folder)
secret = Path(auth).read_text().strip()
limit = int(context)

# AirLLM enables remote model code internally. Accept only conventional,
# local safetensors checkpoints without custom model/tokenizer mappings.
for name in ("config.json", "tokenizer_config.json"):
    path = folder / name
    if path.exists() and "auto_map" in json.loads(path.read_text(encoding="utf-8")):
        raise ValueError("Models requiring custom Python code are unsupported.")
if any(folder.glob("*.py")) or any(folder.glob("pytorch_model.bin*")):
    raise ValueError("Use a safetensors checkpoint without Python or pickle files.")
index = folder / "model.safetensors.index.json"
if index.exists():
    for name, shard in json.loads(index.read_text(encoding="utf-8"))["weight_map"].items():
        if not re.fullmatch(r"[\w.-]+\.safetensors", shard) or not (folder / shard).is_file():
            raise ValueError("Missing or invalid model shard.")
        if not re.fullmatch(r"[\w.-]+", name):
            raise ValueError("Invalid tensor name.")
elif not (folder / "model.safetensors").is_file():
    raise ValueError("Missing model.safetensors")

model = AutoModel.from_pretrained(str(folder), max_seq_len=limit)
tokenizer = model.tokenizer


class Stream(TextStreamer):
    def __init__(self, send):
        super().__init__(tokenizer, skip_prompt=True, skip_special_tokens=True)
        self.send = send
        self.start = None
        self.count = 0

    def put(self, value):
        if not self.next_tokens_are_prompt:
            self.start = self.start or time.monotonic()
            self.count += 1
        super().put(value)

    def on_finalized_text(self, text, stream_end=False):
        data = {"choices": [{"delta": {"content": text}}]}
        if self.count > 1:
            rate = (self.count - 1) / max(0.001, time.monotonic() - self.start)
            data["timings"] = {"predicted_per_second": rate}
        self.send(data)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def authorized(self):
        if hmac.compare_digest(self.headers.get("Authorization", ""), "Bearer " + secret):
            return True
        self.send_error(401)
        return False

    def reply(self, code, body):
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())

    def do_GET(self):
        if self.authorized():
            self.reply(200, {"data": [{"id": "tandem", "device": str(model.device)}]})

    def event(self, data):
        self.wfile.write(("data: " + json.dumps(data) + "\n\n").encode())
        self.wfile.flush()

    def do_POST(self):
        if not self.authorized():
            return
        started = False
        try:
            length = int(self.headers.get("Content-Length", 0))
            if not 0 < length <= 8_000_000:
                raise ValueError("Invalid message size")
            body = json.loads(self.rfile.read(length))
            inputs = tokenizer.apply_chat_template(
                body["messages"], add_generation_prompt=True, return_tensors="pt",
                return_dict=True, enable_thinking=False
            ).to(model.device)
            remaining = limit - inputs["input_ids"].shape[1]
            if remaining < 1:
                raise ValueError("Context full. Increase context or start a new chat.")
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            started = True
            model.generate(**inputs, max_new_tokens=min(1024, remaining, max(1, int(body.get("max_tokens", 1024)))), use_cache=True,
                           streamer=Stream(self.event), do_sample=False)
            self.event({"choices": [{"delta": {}, "finish_reason": "stop"}]})
            self.wfile.write(b"data: [DONE]\n\n")
        except ConnectionError:
            return
        except Exception as error:
            data = {"error": {"message": str(error)[:600]}}
            if started:
                self.event(data)
            else:
                self.reply(400, data)


HTTPServer(("127.0.0.1", int(port)), Handler).serve_forever()

