"""Run against a fresh, disposable PostgreSQL DB supplied via DATABASE_URL."""
import contextlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
from urllib.error import HTTPError
from urllib.request import Request, urlopen

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


@contextlib.contextmanager
def service(args, env):
    with subprocess.Popen(args, env=env, stdout=subprocess.PIPE, text=True) as child:
        try:
            url = child.stdout.readline().strip()
            if not url.startswith("http://127.0.0.1:"):
                raise RuntimeError(f"service did not start: {args[0]}")
            yield url
        finally:
            child.terminate()
            child.wait(timeout=10)


def main(out):
    env = dict(os.environ, POLY_SQLITE=str(out / "local.sqlite"), PORT="0", CATALOG_PORT="0")
    profile = "mac" if platform.system() == "Darwin" else "web"
    subprocess.run(["cargo", "run", "--locked", "--", "build", HERE / "poly.json", profile, out / "app"],
                   cwd=ROOT, check=True)
    app = out / "app"
    support = app / "support"
    host = support / "host/target/debug/catalog-host"
    mac = [host, app / "mac/profile.json"]
    web = [host, app / "web/profile.json"]

    def rows(args):
        return json.loads(subprocess.check_output(args + ["list"], env=env))

    def save_http(url, catalog_id):
        req = Request(url + "/bookmarks", data=json.dumps({"id": catalog_id}).encode(),
                      headers={"Content-Type": "application/json"})
        with urlopen(req, timeout=10) as response:
            assert response.status == 201

    with service([sys.executable, support / "catalog.py"], env) as catalog:
        env["CATALOG_URL"] = os.getenv("EXTERNAL_CATALOG_URL", catalog)
        if rows(web):
            raise RuntimeError("test requires a fresh PostgreSQL bookmarks table")
        if platform.system() == "Darwin":
            result = subprocess.check_output([app / "mac/CatalogApp", "--save-and-list", "atlas"], env=env)
            assert b"atlas World Atlas" in result
        else:
            subprocess.run(mac + ["save", "atlas"], env=env, check=True)
        with service(web + ["serve"], env) as url:
            assert json.load(urlopen(url + "/bookmarks")) == []
            assert b"Catalog bookmarks" in urlopen(url).read()
            if os.environ.get("BROWSER_TEST"):
                subprocess.run(["node", HERE / "test_browser.cjs", url], check=True)
            else:
                save_http(url, "field-guide")
            save_http(url, "atlas")
            save_http(url, "atlas")
            try:
                save_http(url, "absent")
            except HTTPError as err:
                assert err.code == 422
            else:
                raise AssertionError("unknown catalog ID accepted")
            assert len(json.load(urlopen(url + "/bookmarks"))) == 2
    # Direct new clients to the stopped fixture for a reproducible outage.
    env["CATALOG_URL"] = catalog
    atlas = {"catalog_id": "atlas", "saved_title": "World Atlas"}
    assert rows(mac) == [atlas]
    assert rows(web) == [atlas, {"catalog_id": "field-guide", "saved_title": "Field Guide"}]
    assert subprocess.run(mac + ["save", "field-guide"], env=env).returncode != 0
    assert rows(mac) == [atlas]
    print("Shared catalog, isolated SQLite/Postgres stores, retries, restart and offline reads passed.")


if __name__ == "__main__":
    if not os.environ.get("DATABASE_URL"):
        sys.exit("Set DATABASE_URL to a fresh disposable PostgreSQL database.")
    with tempfile.TemporaryDirectory(prefix="poly-adapters-") as tmp:
        main(Path(tmp))
