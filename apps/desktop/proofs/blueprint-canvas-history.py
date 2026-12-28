#!/usr/bin/env python3
"""Exercise atomic Blueprint edits and live scrubbing in the production workbench.

CHROMIUM_PATH=/path/to/chromium python blueprint-canvas-history.py http://127.0.0.1:4173/
"""
import json
import os
import sys
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


def node(node_id, kind, x, y, **params):
    return {
        "id": node_id, "kind": kind, "position": [x, y],
        "params": {key: {"kind": "Float", "value": value} for key, value in params.items()},
    }


NODES = [
    node("box", "solid.box", 490, 90, width=2, depth=3, height=4),
    node("wide", "input.float_literal", 100, 20, value=7),
    node("deep", "input.float_literal", 100, 180, value=8),
    node("extra", "input.float_literal", 100, 340, value=9),
    node("slider", "input.float_slider", 100, 500, value=5, min=0, max=100),
]
WIRES = [
    {"id": name, "from_node": src, "from_pin": "value", "to_node": "box", "to_pin": name}
    for src, name in [("wide", "width"), ("deep", "depth")]
]
OBSERVE = """() => {
    const probe = window.blueprintHistoryProof = { meshes: [], gestures: [] };
    for (const type of ['keydown', 'pointerup']) document.addEventListener(type, e => {
        if (e.target instanceof Element && e.target.closest('.bp-root')) {
            probe.gestures.push({ type, key: e.key ?? '', pin: e.target.closest('[data-bp-pin]')?.dataset.pinId ?? '', time: e.timeStamp });
        }
    }, true);
    const send = Worker.prototype.postMessage, workers = new WeakSet();
    Worker.prototype.postMessage = function(message, ...args) {
        if (Array.isArray(message?.nodes) && Array.isArray(message?.wires) && !workers.has(this)) {
            workers.add(this);
            this.addEventListener('message', event => {
                const result = event.data?.result;
                const mesh = result?.meshes?.find(item => item.id.startsWith('gh-preview::box::'));
                if (!mesh || !result.exactBlueprint?.pins?.some(p => p.node === 'box' && p.status === 'ready')) return;
                probe.meshes.push([0, 1, 2].map(i =>
                    Math.max(...mesh.positions.map(v => v[i])) - Math.min(...mesh.positions.map(v => v[i]))));
            });
        }
        return send.call(this, message, ...args);
    };
}"""


class Graph:
    def __init__(self, browser, url, height_slider=False):
        self.page = p = browser.new_page(viewport={"width": 1600, "height": 950}, locale="en-US")
        self.errors = []
        p.on("pageerror", lambda error: self.errors.append(str(error)))
        p.goto(url)
        p.evaluate(OBSERVE)
        command = p.locator(".command-bar__input")
        command.fill("Grasshopper")
        command.press("Enter")
        p.locator(".bp-canvas").wait_for(timeout=60000)
        graph = {"version": "1", "name": "Blueprint history proof", "nodes": NODES, "wires": WIRES}
        if height_slider:
            graph["wires"] = [*WIRES, {"id": "height", "from_node": "slider", "from_pin": "value",
                                       "to_node": "box", "to_pin": "height"}]
        self.open_graph(graph, [7, 8, 5 if height_slider else 4])

    def open_graph(self, graph, size):
        self.page.get_by_label("Open TOMO3D project").set_input_files({
            "name": graph["name"] + ".orbp", "mimeType": "application/json", "buffer": json.dumps(graph).encode(),
        })
        self.preview(size)
        assert self.state()[0] == [n["id"] for n in graph["nodes"]], self.state()
        expect(self.button("Undo")).to_be_disabled()
        expect(self.button("Redo")).to_be_disabled()

    def button(self, name):
        return self.page.locator(".bp-root").get_by_role("button", name=name, exact=True)

    def state(self):
        return self.page.evaluate("""() => [
            [...document.querySelectorAll('.bp-node[data-bp-id]')].map(n => n.dataset.bpId),
            [...document.querySelectorAll('.bp-wire-hit')].map(w => w.getAttribute('d')),
        ]""")

    def preview(self, size):
        self.page.wait_for_function("""size => JSON.stringify(blueprintHistoryProof.meshes.at(-1))
            === JSON.stringify(size)""", arg=size, timeout=45000)

    def point(self, locator):
        rect = self.page.locator(locator).bounding_box()
        assert rect, locator
        return rect["x"] + rect["width"] / 2, rect["y"] + rect["height"] / 2

    def select(self, name, shift=False):
        if shift:
            self.page.keyboard.down("Shift")
        self.page.mouse.click(*self.point(f'[data-bp-id="{name}"] .bp-node__subtitle'))
        if shift:
            self.page.keyboard.up("Shift")

    def key(self, key):
        self.page.keyboard.press(key)

    def wire_points(self, source, target):
        return (
            self.point(f'[data-bp-pin][data-node-id="{source}"][data-pin-id="value"]'),
            self.point(f'[data-bp-pin][data-node-id="box"][data-pin-id="{target}"]'),
        )

    def wire(self, start, end):
        self.page.mouse.move(*start)
        self.page.mouse.down()
        self.page.mouse.move(*end)
        self.page.mouse.up()

    def gesture_gap(self, selector):
        events = self.page.evaluate("blueprintHistoryProof.gestures")
        times = [event["time"] for event in events if selector(event)]
        assert len(times) == 2 and times[0] < times[1], events
        return round(times[1] - times[0], 1)

    def close(self):
        self.page.close()
        assert not self.errors, self.errors


def rapid_delete(browser, url):
    g = Graph(browser, url)
    start = g.state()
    points = [g.point(f'[data-bp-id="{name}"] .bp-node__subtitle') for name in ["wide", "deep"]]
    for point in points:
        g.page.mouse.click(*point)
        g.key("Delete")
    gap = g.gesture_gap(lambda event: event["key"] == "Delete")
    both = g.state()
    assert "wide" not in both[0] and "deep" not in both[0] and not both[1]
    g.button("Undo").click()
    single = g.state()
    assert single[0] == [name for name in start[0] if name != "wide"] and len(single[1]) == 1, single
    for action, expected in [("Undo", start), ("Redo", single), ("Redo", both)]:
        g.button(action).click()
        assert g.state() == expected, (action, expected, g.state())
    g.close()
    return gap


def redo_branch(browser, url):
    g = Graph(browser, url)
    start = g.state()
    wide = g.point('[data-bp-id="wide"] .bp-node__subtitle')
    deep = g.point('[data-bp-id="deep"] .bp-node__subtitle')
    undo = g.point('.bp-root button[aria-label="Undo"]')
    g.page.mouse.click(*wide)
    g.key("Delete")
    g.page.mouse.click(*undo)
    g.page.mouse.click(*deep)
    g.key("Delete")
    gap = g.gesture_gap(lambda event: event["key"] == "Delete")
    expect(g.button("Redo")).to_be_disabled()
    edited = g.state()
    g.key("Control+y")
    assert g.state() == edited
    assert "wide" in edited[0] and "deep" not in edited[0] and len(edited[1]) == 1
    g.button("Undo").click()
    assert g.state() == start
    g.close()
    return gap


def wire_replace(browser, url):
    g = Graph(browser, url)
    start = g.state()
    # Dropping on the exact existing source-to-input link is not a history step.
    g.wire(*g.wire_points("wide", "width"))
    expect(g.button("Undo")).to_be_disabled()
    points = [g.wire_points("extra", "width"), g.wire_points("wide", "depth")]
    g.page.evaluate("blueprintHistoryProof.gestures.length = 0")
    for pair in points:
        g.wire(*pair)
    gap = g.gesture_gap(lambda event: event["pin"] in ["width", "depth"])
    both = g.state()
    assert len(both[1]) == 2 and both[1] != start[1]
    g.preview([9, 7, 4])
    g.button("Undo").click()
    new_width = g.state()
    assert len(new_width[1]) == 2 and new_width[1] != start[1] and new_width[1] != both[1]
    g.preview([9, 8, 4])
    for action, state, size in [
        ("Undo", start, [7, 8, 4]),
        ("Redo", new_width, [9, 8, 4]), ("Redo", both, [9, 7, 4]),
    ]:
        g.button(action).click()
        assert g.state() == state, (action, state, g.state())
        g.preview(size)
    g.close()
    return gap


def multi_delete_and_duplicate(browser, url):
    g = Graph(browser, url)
    start = g.state()
    g.select("wide")
    g.select("deep", shift=True)
    g.key("Delete")
    gone = g.state()
    assert "wide" not in gone[0] and "deep" not in gone[0] and not gone[1]
    g.button("Undo").click()
    assert g.state() == start
    g.select("wide")
    g.key("Control+d")
    one = g.state()
    g.key("Control+d")
    two = g.state()
    gap = g.gesture_gap(lambda event: event["key"] == "d")
    assert len(one[0]) == len(start[0]) + 1 and len(two[0]) == len(start[0]) + 2
    assert two[1] == one[1] == start[1]
    expect(g.button("Redo")).to_be_disabled()
    for action, expected in [("Undo", one), ("Undo", start), ("Redo", one), ("Redo", two)]:
        g.button(action).click()
        assert g.state() == expected
    g.close()
    return gap


def document_scope(browser, url):
    g = Graph(browser, url)
    g.select("extra")
    g.key("Control+d")
    g.select("wide")
    g.key("Delete")
    g.button("Undo").click()
    expect(g.button("Undo")).to_be_enabled()
    expect(g.button("Redo")).to_be_enabled()

    # Open a different graph through the actual project picker with both stacks occupied.
    nodes = [NODES[0], node("b-wide", "input.float_literal", 100, 20, value=10),
             node("b-deep", "input.float_literal", 100, 180, value=11)]
    wires = [{**wire, "from_node": "b-" + wire["from_node"]} for wire in WIRES]

    def replace_fixture(dialog):
        assert dialog.type == "confirm" and dialog.message.startswith("Replace the current project?")
        dialog.accept()

    g.page.once("dialog", replace_fixture)
    g.open_graph({"version": "1", "name": "Second Blueprint", "nodes": nodes, "wires": wires}, [10, 11, 4])
    original = g.state()
    g.select("b-wide")
    g.key("Delete")
    g.preview([2, 11, 4])
    g.button("Undo").click()
    assert g.state() == original
    g.preview([10, 11, 4])
    expect(g.button("Undo")).to_be_disabled()
    g.close()
    return True


def numeric_gestures(browser, url):
    g = Graph(browser, url, height_slider=True)
    slider = g.page.locator('[data-bp-id="slider"]')
    field = slider.get_by_role("textbox", name="Float Slider value", exact=True)
    bar = slider.get_by_role("slider", name="Float Slider drag bar", exact=True)
    expect(field).to_have_value("5")
    field.click()
    field.press("Control+a")
    field.press_sequentially("12", delay=60)
    field.press("Enter")
    expect(field).to_have_value("12")
    g.preview([7, 8, 12])
    g.button("Undo").click()
    expect(field).to_have_value("5")
    g.preview([7, 8, 5])
    expect(g.button("Undo")).to_be_disabled()
    g.button("Redo").click()
    g.preview([7, 8, 12])

    x, y = g.point('[data-bp-id="slider"] [role="slider"]')
    g.page.mouse.move(x, y)
    g.page.mouse.down()
    for delta in [8, 16, 24, 32, 40]:
        g.page.mouse.move(x + delta, y)
        g.page.wait_for_timeout(135)
    stroked = float(bar.get_attribute("aria-valuenow"))
    assert stroked > 12
    g.preview([7, 8, stroked])
    g.page.mouse.up()
    expect(field).to_have_value(str(int(stroked)))
    g.button("Undo").click()
    g.preview([7, 8, 12])
    g.button("Undo").click()
    g.preview([7, 8, 5])
    expect(g.button("Undo")).to_be_disabled()
    g.close()
    return stroked


def guardrail_history(browser, url):
    def canvas(host):
        page = host.new_page(viewport={"width": 1600, "height": 950}, locale="en-US")
        page.add_init_script("""window.guardrailProbe = { compiled: 0, bakes: 0 };
            const send = Worker.prototype.postMessage;
            Worker.prototype.postMessage = function(message, ...args) {
                if (message?.name === 'Parametric Guardrail' && message.wires?.length === 21)
                    guardrailProbe.compiled++;
                if (typeof message?.input === 'string') try {
                    if (JSON.parse(message.input).op === 'bake_blueprint_exact') guardrailProbe.bakes++;
                } catch {}
                return send.call(this, message, ...args);
            };""")
        page.goto(url)
        command = page.locator(".command-bar__input")
        command.fill("Grasshopper")
        command.press("Enter")
        return page

    def save(page):
        page.get_by_role("button", name="Arrange ▾", exact=True).click()
        with page.expect_download() as download:
            page.get_by_title("Download graph as .orbp JSON", exact=True).click()
        return Path(download.value.path()).read_bytes()

    page = canvas(browser)
    example = page.get_by_role("button", name="Guardrail Example", exact=True)
    example.click()
    page.wait_for_function("() => guardrailProbe.compiled > 0", timeout=60000)
    original = json.loads(save(page))
    assert original["name"] == "Parametric Guardrail"
    assert len(original["nodes"]) == 19 and len(original["wires"]) == 21
    page.locator(".bp-root").get_by_role("button", name="Undo", exact=True).click()
    expect(example).to_be_visible()
    expect(page.locator('[data-bp-id="height"]')).to_have_count(0)
    page.locator(".bp-root").get_by_role("button", name="Redo", exact=True).click()
    expect(example).to_have_count(0)
    assert json.loads(save(page)) == original

    height = page.locator('[data-bp-id="height"] .bp-num-input--slider')
    height.fill("1.25")
    height.press("Enter")
    edited = save(page)
    graph = json.loads(edited)
    assert graph["wires"] == original["wires"]
    assert next(n for n in graph["nodes"] if n["id"] == "height")["params"]["value"]["value"] == 1.25
    assert page.evaluate("guardrailProbe.bakes") == 0
    page.close()

    cold = browser.browser_type.launch(executable_path=os.environ.get("CHROMIUM_PATH"),
                                       args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    try:
        reopened = canvas(cold)
        reopened.get_by_label("Open TOMO3D project").set_input_files({
            "name": "guardrail.orbp", "mimeType": "application/json", "buffer": edited,
        })
        opened = reopened.locator(".command-bar__log-text").filter(has_text="guardrail.orbp")
        expect(opened).to_contain_text("0 meshes, 0 curves, 19 blueprint nodes", timeout=60000)
        reopened.get_by_role("button", name="Blueprint", exact=True).click()
        expect(reopened.locator('[data-bp-id="height"] .bp-num-input--slider')).to_have_value("1.25", timeout=30000)
        assert json.loads(save(reopened)) == graph
        assert reopened.evaluate("guardrailProbe.bakes") == 0
    finally:
        cold.close()
    return {"nodes": len(graph["nodes"]), "wires": len(graph["wires"]), "height": 1.25, "bakes": 0}


if __name__ == "__main__":
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=os.environ.get("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )
        result = {}
        for case in [rapid_delete, redo_branch, wire_replace, multi_delete_and_duplicate, document_scope, numeric_gestures, guardrail_history]:
            if len(sys.argv) == 2 or case.__name__ in sys.argv[2:]:
                result[case.__name__] = case(browser, sys.argv[1])
                print(case.__name__, result[case.__name__], flush=True)
        result["browser"] = browser.version
        print(json.dumps(result), flush=True)
        browser.close()
