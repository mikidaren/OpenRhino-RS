#!/usr/bin/env python3
"""Verify one physical Blueprint group drag, cancellable and undoable as one edit."""
import json
import os
from pathlib import Path
import runpy
import sys

from playwright.sync_api import expect, sync_playwright

history = runpy.run_path(str(Path(__file__).with_name("blueprint-canvas-history.py")))
Graph, NODES, WIRES = history["Graph"], history["NODES"], history["WIRES"]
ARGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
POSITIONS = """() => Object.fromEntries([...document.querySelectorAll('.bp-node[data-bp-id]')]
    .map(n => [n.dataset.bpId, [parseFloat(n.style.left), parseFloat(n.style.top)]]))"""


def positions(page):
    return page.evaluate(POSITIONS)


def exact_positions(page, expected):
    page.wait_for_function(f"expected => JSON.stringify(({POSITIONS})()) === JSON.stringify(expected)",
                           arg=expected, timeout=30000)


def start_drag(graph):
    graph.key("Escape")
    graph.select("wide")
    graph.select("box", shift=True)
    assert set(graph.page.locator(".bp-node.is-selected").evaluate_all(
        "(nodes) => nodes.map(n => n.dataset.bpId)")) == {"wide", "box"}
    x, y = graph.point('[data-bp-id="wide"] .bp-node__title')
    graph.page.mouse.move(x, y)
    graph.page.mouse.down()
    return x, y


def move(graph, location, amount, after):
    x, y = location
    dx, dy = amount
    graph.page.mouse.move(x + dx, y + dy)
    graph.page.wait_for_function(
        """previous => parseFloat(document.querySelector('[data-bp-id=wide]').style.left) !== previous""",
        arg=after["wide"][0],
    )
    return positions(graph.page)


def save(page):
    page.get_by_role("button", name="Arrange ▾", exact=True).click()
    with page.expect_download() as export:
        page.get_by_title("Download graph as .orbp JSON", exact=True).click()
    return Path(export.value.path()).read_bytes()


def open_file(page, name, content):
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name": name, "mimeType": "application/json", "buffer": content,
    })
    expect(page.locator(".command-bar__log-text").filter(has_text=name)).to_contain_text(
        "0 meshes, 0 curves, 5 blueprint nodes", timeout=60000,
    )
    if not page.locator(".bp-canvas").is_visible():
        page.get_by_role("button", name="Blueprint", exact=True).click()


def drag_and_cancel(browser, url):
    graph = Graph(browser, url)
    page = graph.page
    original = positions(page)
    paths = graph.state()[1]
    anchor = start_drag(graph)
    middle = move(graph, anchor, (25, 16), original)
    assert graph.state()[1] != paths and len(graph.state()[1]) == len(paths)
    expect(graph.button("Undo")).to_be_disabled()  # Moving the pointer does not commit.
    page.wait_for_timeout(650)  # Cross the previous timeout while the pointer is held.
    final = move(graph, anchor, (63, 41), middle)
    for axis in (0, 1):
        assert abs((final["wide"][axis] - original["wide"][axis])
                   - (final["box"][axis] - original["box"][axis])) < 0.002
    assert all(final[name] == original[name] for name in ("slider", "deep", "extra"))
    page.mouse.up()
    expect(graph.button("Undo")).to_be_enabled()
    graph.key("Control+z")
    exact_positions(page, original)
    expect(graph.button("Undo")).to_be_disabled()
    expect(graph.button("Redo")).to_be_enabled()

    anchor = start_drag(graph)
    move(graph, anchor, (48, 32), original)
    graph.key("Escape")
    exact_positions(page, original)
    page.mouse.move(anchor[0] + 70, anchor[1] + 50)
    page.mouse.up()
    exact_positions(page, original)
    expect(graph.button("Undo")).to_be_disabled()
    expect(graph.button("Redo")).to_be_enabled()

    anchor = start_drag(graph)
    move(graph, anchor, (36, 29), original)
    page.mouse.move(*anchor)
    exact_positions(page, original)
    page.mouse.up()
    expect(graph.button("Undo")).to_be_disabled()
    expect(graph.button("Redo")).to_be_enabled()

    anchor = start_drag(graph)
    page.mouse.up()
    expect(graph.button("Undo")).to_be_disabled()
    expect(graph.button("Redo")).to_be_enabled()
    graph.key("Control+y")
    exact_positions(page, final)
    expect(graph.button("Redo")).to_be_disabled()
    assert len(graph.state()[1]) == len(paths)
    exported = save(page)
    saved = json.loads(exported)
    assert saved["wires"] == WIRES
    graph.close()

    cold = browser.browser_type.launch(executable_path=os.environ.get("CHROMIUM_PATH"), args=ARGS)
    try:
        reopened = cold.new_page(viewport={"width": 1600, "height": 950}, locale="en-US")
        reopened.goto(url)
        open_file(reopened, "node-drag.orbp", exported)
        exact_positions(reopened, final)
        assert json.loads(save(reopened)) == saved
        expect(reopened.locator(".bp-root").get_by_role("button", name="Undo", exact=True)).to_be_disabled()
    finally:
        cold.close()
    return {"original": original, "middle": middle, "redoAndCold": final, "wires": len(paths)}


def replace_while_held(browser, url):
    graph = Graph(browser, url)
    page = graph.page
    original = positions(page)
    anchor = start_drag(graph)
    move(graph, anchor, (29, 19), original)
    nodes = [{**node, "position": [node["position"][0] + 104, node["position"][1] + 70]} for node in NODES]
    second = {"version": "1", "name": "Second graph during drag", "nodes": nodes, "wires": WIRES}
    expected = {node["id"]: node["position"] for node in nodes}

    def confirm_test_fixture(dialog):
        assert dialog.type == "confirm" and dialog.message.startswith("Replace the current project?")
        dialog.accept()

    page.once("dialog", confirm_test_fixture)
    open_file(page, "second-drag.orbp", json.dumps(second).encode())
    exact_positions(page, expected)
    page.mouse.move(anchor[0] + 83, anchor[1] + 67)
    page.mouse.up()
    exact_positions(page, expected)
    expect(graph.button("Undo")).to_be_disabled()
    expect(graph.button("Redo")).to_be_disabled()
    graph.close()
    return expected


if __name__ == "__main__":
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH"), args=ARGS)
        result = {"browser": browser.version}
        for case in [drag_and_cancel, replace_while_held]:
            if len(sys.argv) == 2 or case.__name__ in sys.argv[2:]:
                result[case.__name__] = case(browser, sys.argv[1])
                print(case.__name__, result[case.__name__], flush=True)
        browser.close()
        print(json.dumps(result), flush=True)
