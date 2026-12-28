#!/usr/bin/env python3
"""Verify the product's multi-node Duplicate, remapped native previews, and Undo."""
import json
import os
from pathlib import Path
import runpy
import sys

from playwright.sync_api import expect, sync_playwright

Graph = runpy.run_path(str(Path(__file__).with_name("blueprint-canvas-history.py")))["Graph"]

OBSERVE_DUPLICATE = """() => {
    const audit = window.duplicateProof = { replies: [] };
    const send = Worker.prototype.postMessage, workers = new WeakMap();
    Worker.prototype.postMessage = function(message, ...args) {
        if (Array.isArray(message?.nodes) && Array.isArray(message?.wires)) {
            if (!workers.has(this)) {
                const queue = [];
                workers.set(this, queue);
                this.addEventListener('message', ({data}) => {
                    if (!data?.result || !queue.length) return;
                    const graph = queue.shift();
                    audit.replies.push({
                        graph, exact: data.result.exactBlueprint,
                        sizes: Object.fromEntries(data.result.meshes.filter(m => m.id.startsWith('gh-preview::'))
                            .map(m => [m.id.split('::')[1], [0, 1, 2].map(i =>
                                Math.max(...m.positions.map(p => p[i])) - Math.min(...m.positions.map(p => p[i])))])),
                    });
                });
            }
            workers.get(this).push(message);
        }
        return send.call(this, message, ...args);
    };
}"""


def nodes(g):
    return g.page.evaluate("""() => [...document.querySelectorAll('.bp-node[data-bp-id]')].map(n =>
       ({ id: n.dataset.bpId, kind: n.dataset.bpKind, selected: n.classList.contains('is-selected'),
          position: [parseFloat(n.style.left), parseFloat(n.style.top)] }))""")


def select_group(g):
    g.select("wide")
    g.select("box", shift=True)
    original = nodes(g)
    assert {n["id"] for n in original if n["selected"]} == {"wide", "box"}
    return original


def native_graph(g, count, sizes=None):
    return g.page.wait_for_function("""([count, sizes]) => {
        const result = duplicateProof.replies.at(-1);
        return result?.graph.nodes.length === count &&
            (!sizes || Object.entries(sizes).every(([id, size]) =>
                JSON.stringify(result.sizes[id]) === JSON.stringify(size))) && result;
    }""", arg=[count, sizes], timeout=45000).json_value()


def duplicate(browser, url, menu=False):
    g = Graph(browser, url)
    g.page.evaluate(OBSERVE_DUPLICATE)
    before = select_group(g)
    if menu:
        g.page.get_by_role("button", name="Arrange ▾", exact=True).click()
        g.page.get_by_role("menuitem", name="Duplicate selection", exact=True).click()
    else:
        g.key("Control+d")

    original_ids = {n["id"] for n in before}
    result = native_graph(g, len(before) + 2)
    clones = {n["kind"]: n for n in nodes(g) if n["id"] not in original_ids}
    assert set(clones) == {"solid.box", "input.float_literal"} and all(n["selected"] for n in clones.values())
    assert not any(n["selected"] for n in nodes(g) if n["id"] in original_ids)
    source, box = clones["input.float_literal"], clones["solid.box"]
    assert source["position"] == [128, 48] and box["position"] == [518, 118]
    assert result["sizes"] == {"box": [7, 8, 4], box["id"]: [7, 3, 4]}, result
    assert result["exact"]["complete"] and len(result["exact"]["visuals"]) == 2
    expected = [("wide", "box", "width"), ("deep", "box", "depth"), (source["id"], box["id"], "width")]
    assert [(w["from_node"], w["to_node"], w["to_pin"]) for w in result["graph"]["wires"]] == expected
    assert len({wire["id"] for wire in result["graph"]["wires"]}) == 3

    if not menu:
        number = g.page.locator(f'[data-bp-id="{source["id"]}"] input[aria-label]')
        number.fill("10")
        number.press("Enter")
        native_graph(g, len(before) + 2, {"box": [7, 8, 4], box["id"]: [10, 3, 4]})
        g.button("Undo").click()
        native_graph(g, len(before) + 2, {"box": [7, 8, 4], box["id"]: [7, 3, 4]})

    g.button("Undo").click()
    original = native_graph(g, len(before), {"box": [7, 8, 4]})
    assert len(original["graph"]["wires"]) == 2
    expect(g.button("Undo")).to_be_disabled()
    g.button("Redo").click()
    restored = native_graph(g, len(before) + 2, {"box": [7, 8, 4], box["id"]: [7, 3, 4]})
    assert restored["graph"]["wires"] == result["graph"]["wires"]
    g.close()
    return result


def context_single(browser, url):
    g = Graph(browser, url)
    g.page.evaluate(OBSERVE_DUPLICATE)
    before = select_group(g)
    g.page.locator('[data-bp-id="box"] .bp-node__title').click(button="right")
    g.page.get_by_role("button", name="Duplicate this node", exact=True).click()
    result = native_graph(g, len(before) + 1)
    known = {n["id"] for n in before}
    copies = [n for n in nodes(g) if n["id"] not in known]
    assert len(copies) == 1 and copies[0]["kind"] == "solid.box" and copies[0]["selected"]
    assert len(result["graph"]["wires"]) == 2
    assert result["sizes"][copies[0]["id"]] == [2, 3, 4]
    g.close()
    return result


if __name__ == "__main__":
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH"),
                                              args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        result = {"browser": browser.version}
        for label, case in (
            ("keyboard", lambda: duplicate(browser, sys.argv[1])),
            ("arrange", lambda: duplicate(browser, sys.argv[1], menu=True)),
            ("context_single", lambda: context_single(browser, sys.argv[1])),
        ):
            result[label] = case()
            print(label, result[label]["sizes"], flush=True)
        browser.close()
        print(json.dumps(result), flush=True)
