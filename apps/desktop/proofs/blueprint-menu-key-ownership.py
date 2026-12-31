#!/usr/bin/env python3
"""Real split-view focus regression. Serve TOMO3D, then pass its URL and Chromium."""
import argparse
import json
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

PARSER = argparse.ArgumentParser(description=__doc__)
PARSER.add_argument("url")
PARSER.add_argument("--chromium", required=True)
PARSER.add_argument("--authority", choices=["ordinary", "exact"], required=True)
ARGS = PARSER.parse_args()
if urlsplit(ARGS.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
    PARSER.error("Use a loopback URL.")

# Read-only observation: record successful native mutations, never inject a model edit.
OBSERVE = """
window.nativeEdits = [];
const send = Worker.prototype.postMessage;
const pending = new WeakMap();
Worker.prototype.postMessage = function(message, ...rest) {
  let requests = pending.get(this);
  if (!requests) {
    requests = new Map();
    pending.set(this, requests);
    this.addEventListener('message', ({data}) => {
      const request = requests.get(data.id);
      if (!request) return;
      requests.delete(data.id);
      if (typeof data.output !== 'string') return;
      const reply = JSON.parse(data.output);
      if (reply.ok) window.nativeEdits.push({op:request.op, revision:reply.revision});
    });
  }
  if (typeof message?.input === 'string') {
    const request = JSON.parse(message.input);
    if (request.protocolVersion === 2 && ['execute','undo','redo'].includes(request.op))
      requests.set(message.id, request);
  }
  return send.call(this, message, ...rest);
};
"""


def run(browser, profile):
    page = browser.new_page(viewport={"width": 1600, "height": 950}, locale="en-US")
    page.set_default_timeout(120000)
    page.add_init_script(OBSERVE)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto(ARGS.url, wait_until="commit")
    canvas = page.locator(".viewport3d canvas").first
    cmd = page.locator(".command-bar__input")
    canvas.wait_for()
    def issue(text):
        cmd.fill(text)
        cmd.press("Enter")

    def save():
        with page.expect_download() as download:
            issue("Save")
        return json.loads(Path(download.value.path()).read_text())

    log = page.locator(".command-bar__log-text")
    if ARGS.authority == "exact":
        # Create in Rhino first, then test both profiles on the native document.
        issue("Box Width=2m Depth=3m Height=4m")
        page.wait_for_function("window.nativeEdits.some(edit=>edit.op==='execute'&&edit.revision===1)")
    else:
        # A genuine ordinary document, not a fallback attributed to the kernel.
        project = {
            "app":"TOMO3D", "schemaVersion":2, "name":"Blueprint focus witness",
            "savedAt":"", "meshes":[],
            "curves":[{"id":"ordinary-line","name":"Original line","layer":"Default",
                       "kind":"Line","closed":False,"points":[{"x":0,"y":0,"z":0},{"x":3,"y":2,"z":0}]}],
            "layers":[{"name":"Default","color":[150,160,175]}],"activeLayer":"Default",
            "blueprint":{"version":"1","name":"Focus QA","description":"","nodes":[],"wires":[]},
        }
        page.get_by_label("Open TOMO3D project").set_input_files({
            "name":"ordinary-focus.tomo3d.json","mimeType":"application/json",
            "buffer":json.dumps(project).encode(),
        })
        expect(log.filter(has_text="Opened project").last).to_be_visible()
    baseline = save()
    if ARGS.authority == "exact":
        assert baseline["kernelRevision"] == 1 and baseline["kernelCheckpoint"]
    else:
        assert [curve["id"] for curve in baseline["curves"]] == ["ordinary-line"]
    expect(page.get_by_role("group", name="Layout mode")).to_be_visible()
    page.get_by_role("group", name="Layout mode").get_by_role("button", name="Split", exact=True).click()
    page.get_by_role("combobox", name="Controls", exact=True).select_option(profile)
    graph = page.locator(".bp-canvas")
    menu = page.locator(".bp-menu")
    nodes = graph.locator(".bp-node")
    graph.wait_for()
    before = nodes.count()

    def open_menu():
        graph.click(button="right", position={"x": 26, "y": 30})
        expect(menu).to_be_visible()
        expect(menu.get_by_role("textbox", name="Search nodes")).to_be_focused()

    def assert_graph_focus(case):
        expect(menu).to_be_hidden()
        focus = page.evaluate("document.activeElement.className || document.activeElement.tagName")
        assert focus.split() == ["bp-canvas"], f"{profile}/{case}: menu left activeElement at {focus!r}"

    # Confirm a real node insertion, then continue editing by keyboard.
    open_menu()
    menu.get_by_role("textbox", name="Search nodes").fill("math.add")
    menu.locator(".bp-menu__item").filter(has_text="math.add").first.click()
    expect(nodes).to_have_count(before + 1)
    assert_graph_focus("insert")
    page.keyboard.press("Control+z")
    expect(nodes).to_have_count(before)
    page.keyboard.press("Control+y")
    expect(nodes).to_have_count(before + 1)

    for name in ("Escape", "close-button"):
        open_menu()
        if name == "Escape":
            page.keyboard.press("Escape")
        else:
            menu.get_by_role("button", name="Close menu").click()
        assert_graph_focus(name)
        page.keyboard.press("Control+z")
        expect(nodes).to_have_count(before)
        page.keyboard.press("Control+y")
        expect(nodes).to_have_count(before + 1)

    # The graph history hotkeys must not change the saved CAD geometry.
    after = save()
    if ARGS.authority == "exact":
        assert page.evaluate("window.nativeEdits") == [{"op":"execute","revision":1}]
        assert after["kernelRevision"] == 1 and after["kernelCheckpoint"] == baseline["kernelCheckpoint"]
    else:
        assert after["curves"] == baseline["curves"]
        assert not any("Undo:" in text for text in log.all_text_contents())
    assert not errors, errors
    print(f"{ARGS.authority}/{profile}: insertion, Esc and close button preserve graph Undo/Redo and the CAD model", flush=True)
    page.close()


with sync_playwright() as playwright:
    browser = playwright.chromium.launch(executable_path=ARGS.chromium,
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    try:
        for profile in ("rhino", "sketchup"):
            run(browser, profile)
    finally:
        browser.close()
