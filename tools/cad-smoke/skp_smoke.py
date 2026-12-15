"""TOMO3D browser smoke. Python 3.10+, playwright + Chromium, built web app.
python skp_smoke.py model.skp --dist apps/desktop/dist [--empty empty.skp]
Env alternatives: TOMO_SKP_FIXTURE, TOMO_DIST, TOMO_SKP_EMPTY, CHROMIUM_PATH.
Fixtures are read through the product file chooser, never served or committed.
"""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
from threading import Thread

from playwright.sync_api import sync_playwright


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def replay(page, url, fixture, empty):
    page.set_default_timeout(60000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(url) else r.abort())
    page.goto(url)
    bar = page.locator(".command-bar__input")
    page.locator(".viewport3d canvas").first.wait_for()

    def command(text):
        bar.fill(text)
        bar.press("Enter")

    def save():
        with page.expect_download() as download:
            command("Save")
        data = json.loads(download.value.path().read_text(encoding="utf-8"))
        data.pop("savedAt", None)
        return data

    def choose(path, expected):
        with page.expect_file_chooser() as chooser:
            command("ImportSKP")
        chooser.value.set_files(path)
        result = page.locator(".command-bar__log-text").filter(has_text=expected).last
        result.wait_for(state="attached")
        return result.text_content()

    command("Box 2 3 4")
    base = save()
    assert len(base["meshes"]) == 1 and not base["curves"], "Missing seed Box"
    message = choose(fixture, re.compile(r"^ImportSKP: imported "))
    match = re.search(r"imported (\d+) mesh\(es\), (\d+) curve\(s\)", message)
    assert match, "Missing import counts"
    meshes, curves = map(int, match.groups())
    imported = save()
    assert meshes + curves > 0
    assert len(imported["meshes"]) == meshes + 1 and len(imported["curves"]) == curves
    assert imported["meshes"][0] == base["meshes"][0], "Import changed seed Box"
    print("PASS ImportSKP:", meshes, "meshes,", curves, "curves added")
    if empty:
        choose(empty, re.compile(r"^ImportSKP: No importable SketchUp geometry"))
        assert save() == imported, "Rejected import changed saved project"
        print("PASS empty SKP rejected, project unchanged")
    command("Undo")
    restored = save()
    for key in ("meshes", "curves", "layers", "activeLayer"):
        assert restored[key] == base[key], f"Undo failed: {key}"
    assert not errors, errors
    print("PASS single Undo restored original geometry and layers")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture", nargs="?", default=os.getenv("TOMO_SKP_FIXTURE"), type=Path)
    parser.add_argument("--empty", default=os.getenv("TOMO_SKP_EMPTY"), type=Path)
    parser.add_argument("--dist", default=os.getenv("TOMO_DIST", "apps/desktop/dist"), type=Path)
    parser.add_argument("--chromium", default=os.getenv("CHROMIUM_PATH"))
    args = parser.parse_args()
    if not (args.dist / "index.html").is_file():
        parser.error("--dist must contain a TOMO3D web build")
    if not args.fixture or not args.fixture.is_file() or (args.empty and not args.empty.is_file()):
        parser.error("Provide an existing SKP and optionally a controlled empty SKP")
    if not __debug__:
        parser.error("Do not run with -O; the smoke test requires assertions")
    handler = partial(Quiet, directory=str(args.dist.resolve()))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            browser = pw.chromium.launch(executable_path=args.chromium,
                args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--disable-dev-shm-usage"])
            page = browser.new_page(locale="en-US", viewport={"width": 1320, "height": 780},
                                    device_scale_factor=0.45, accept_downloads=True, service_workers="block")
            replay(page, f"http://127.0.0.1:{server.server_port}/", args.fixture, args.empty)
            browser.close()
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()

