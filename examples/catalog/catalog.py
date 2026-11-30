"""Development implementation of the shared remote catalog HTTP contract."""
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ITEMS = {"atlas": "World Atlas", "field-guide": "Field Guide"}


class Catalog(BaseHTTPRequestHandler):
    def do_GET(self):
        item = self.path.removeprefix("/items/")
        if self.path != "/items/" + item or item not in ITEMS:
            self.send_error(404)
            return
        data = json.dumps({"id": item, "title": ITEMS[item]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", int(os.getenv("CATALOG_PORT", "8040"))), Catalog)
    print("http://127.0.0.1:" + str(server.server_port), flush=True)
    server.serve_forever()
