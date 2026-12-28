#!/usr/bin/env python3
"""Isolated Chrome smoke of real phase Worker / React / Three presentation.

Runs a local mock of IPC, not the native desktop host and not any model. Use
CHROMIUM_PATH to select the actual browser binary or a sandbox-appropriate
Chrome headless shell wrapper. The production native read has separate tests.
"""
import argparse
import json
import os
import pathlib
import shutil
import socket
import subprocess
import time
import urllib.request
from playwright.sync_api import sync_playwright

root = pathlib.Path(__file__).resolve().parent.parent
args = argparse.ArgumentParser()
args.add_argument("--out", type=pathlib.Path, required=True)
out = args.parse_args().out.resolve()
out.mkdir(parents=True, exist_ok=True)
app = root / "apps/desktop"
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
url = f"http://127.0.0.1:{port}/.p1-stage-smoke.html"
html = app / ".p1-stage-smoke.html"
entry = app / ".p1-stage-smoke.tsx"
if html.exists() or entry.exists():
    raise SystemExit("Expected a clean local smoke workspace")
server = None
try:
    html.write_text('<!doctype html><meta charset="UTF-8"><title>Phase viewport QA</title>'
                    '<div id="root"></div><script type="module" src="/.p1-stage-smoke.tsx"></script>')
    shutil.copyfile(root / "bench/tomoai_stage_viewport_fixture.tsx", entry)
    with (out / "vite.log").open("w") as log:
        server = subprocess.Popen(["node", str(app / "node_modules/vite/bin/vite.js"),
                                   "--host", "127.0.0.1", "--port", str(port), "--strictPort"], cwd=app,
                                  stdout=log, stderr=subprocess.STDOUT)
        for _ in range(100):
            try:
                with urllib.request.urlopen(url, timeout=1):
                    break
            except OSError:
                if server.poll() is not None:
                    raise RuntimeError("Vite exited; see vite.log")
                time.sleep(.1)
        else:
            raise RuntimeError("Vite did not become ready")
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"), headless=True,
                                        args=["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            page = browser.new_page(viewport={"width":1100,"height":1100})
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.goto(url, wait_until="networkidle")
            page.get_by_text("Model and source permissions", exact=False).click()
            page.get_by_label("Send prompt to configured model").check()
            page.get_by_label("Modeling prompt").fill("Synthetic native phase response fixture")
            page.get_by_role("button", name="Send", exact=True).click()
            page.wait_for_function("qa.metrics().phase===1 && qa.metrics().rendered")
            first = page.evaluate("qa.metrics()")
            page.evaluate("window.scrollTo(0,0)")
            page.mouse.click(*page.evaluate("qa.pixel()"))
            page.wait_for_function("qa.metrics().clicks===1")
            assert not page.evaluate("qa.metrics().conflict")
            page.locator("#toggle-layer").click()
            page.wait_for_function("qa.metrics().layer===false")
            page.locator("#toggle-layer").click()
            page.wait_for_function("qa.metrics().layer===true")
            page.mouse.move(420,215)
            page.mouse.down(button="right")
            page.mouse.move(510,252,steps=8)
            page.mouse.up(button="right")
            page.mouse.move(420,220)
            page.mouse.down(button="middle")
            page.mouse.move(440,237,steps=5)
            page.mouse.up(button="middle")
            page.mouse.wheel(0,-295)
            page.wait_for_function("(previous)=>JSON.stringify(qa.metrics().camera)!==JSON.stringify(previous)", arg=first["camera"])
            before = page.evaluate("qa.metrics()")
            page.evaluate("qa.advance()")
            page.wait_for_function("qa.metrics().phase===2 && qa.metrics().rendered")
            second = page.evaluate("qa.metrics()")
            assert second["revision"]==37 and second["undo"]==2 and not second["conflict"]
            assert max(abs(a-b) for a,b in zip(before["camera"],second["camera"]))<1e-10, (before,second)
            assert first["firstBuffer"] is not None and first["firstBuffer"]==second["firstBuffer"]
            assert len(second["calls"])==2 and second["calls"][-1]["base"]==1
            assert sum(second["counts"].values()) + second["pendingMeshes"] == 1500, second
            assert not errors, errors
            page.screenshot(path=out / "phase-2.png")
            page.evaluate("qa.newRevision()")
            page.wait_for_function("!qa.metrics().staged && qa.metrics().conflict")
            result={"browser":browser.version,"first":first,"afterOrbit":before,"second":second,
                    "staleAfterMutation":page.evaluate("qa.metrics()"),"pageErrors":errors}
            (out / "result.json").write_text(json.dumps(result, indent=2)+"\n")
            print(json.dumps({"stages":[128,1500],"browser":browser.version,"pageErrors":errors}))
            browser.close()
finally:
    if server is not None:
        server.terminate()
        server.wait(timeout=10)
    html.unlink(missing_ok=True)
    entry.unlink(missing_ok=True)
