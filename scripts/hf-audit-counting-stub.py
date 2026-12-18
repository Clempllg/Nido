#!/usr/bin/env python3
"""Local Hugging Face stand-in that counts requests by kind (audit B10). No network use.

Usage: hf-audit-counting-stub.py <port> <fixtures_dir> <counts.json>
Serves recorded fixtures for every repo id; writes the counters to <counts.json> on each
request so the file can be read while the server runs.
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

port, fixtures, out = int(sys.argv[1]), sys.argv[2], sys.argv[3]
model = open(f"{fixtures}/hf_model_qwen2.5-0.5b.json").read()
tree = open(f"{fixtures}/hf_tree_qwen2.5-0.5b.json").read()
counts, log = {}, []


def search_body(limit: int) -> str:
    items = [
        {
            "id": f"org{i}/Model{i}-7B-GGUF",
            "author": f"org{i}",
            "downloads": 1_000_000 - i,
            "likes": i,
            "tags": ["gguf", "text-generation"],
            "pipeline_tag": "text-generation",
            "gated": False,
            "lastModified": "2026-01-01T00:00:00.000Z",
        }
        for i in range(limit)
    ]
    return json.dumps(items)


class H(BaseHTTPRequestHandler):
    def do_GET(self):  # noqa: N802
        p = self.path.split("?")[0]
        if p == "/api/models":
            kind, body = "search", search_body(40)
        elif p.endswith("/tree/main"):
            kind, body = "tree", tree
        elif p.startswith("/api/models/"):
            repo = p[len("/api/models/"):]
            kind = "model_info"
            body = json.loads(model)
            body["id"] = body["modelId"] = repo
            body = json.dumps(body)
        else:
            kind, body = "other", "{}"
        counts[kind] = counts.get(kind, 0) + 1
        log.append(self.path)
        json.dump({"counts": counts, "total": sum(counts.values())}, open(out, "w"))
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *a):
        pass


HTTPServer(("127.0.0.1", port), H).serve_forever()
