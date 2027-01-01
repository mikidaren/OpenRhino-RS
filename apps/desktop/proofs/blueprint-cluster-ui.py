#!/usr/bin/env python3
"""Exercise the real Blueprint Cluster editor, persistence and member edits.

CHROMIUM_PATH=/path/to/chromium python blueprint-cluster-ui.py http://127.0.0.1:4173/ /path/to/output
No private graph or native geometry substitute: the fixture is an ordinary exact box/move graph.
"""
import hashlib
import json
import os
import re
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

def issue(cmd,text):
    if cmd.evaluate('e=>e.readOnly'):
        cmd.focus();cmd.evaluate("""(e,t)=>{e.select();let d=new DataTransfer();d.setData('text/plain',t);e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",text)
        expect(cmd).to_have_value(text)
    else: cmd.fill(text)
    cmd.press('Enter')


def f(v):
    return {"kind": "Float", "value": v}

def n(i, k, p, params):
    return {"id": i, "kind": k, "position": p, "params": params}

def w(i, a, ap, b, bp):
    return {"id": i, "from_node": a, "from_pin": ap, "to_node": b, "to_pin": bp}

graph = {
    "name": "Native Cluster fixture", "description": "", "version": "1.0",
    "nodes": [
        n("width", "input.float_literal", [0, 0], {"value": f(7)}),
        n("box", "solid.box", [320, 0], {"width": f(2), "depth": f(3), "height": f(4)}),
        n("move", "transform.move", [640, 0], {"offset": {"kind": "Vec3", "value": {"x": 6, "y": 0, "z": 0}}}),
        n("output", "output.viewport", [960, 0], {"name": {"kind": "String", "value": "Cluster box"}}),
    ],
    "wires": [w("input", "width", "value", "box", "width"),
              w("internal", "box", "geometry", "move", "geometry"),
              w("output-wire", "move", "geometry", "output", "geometry")],
}

def main():
    url, out = sys.argv[1], Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    source = out / "original.orbp"
    source.write_text(json.dumps(graph))
    sha = hashlib.sha256(source.read_bytes()).hexdigest()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            executable_path=os.environ.get("CHROMIUM_PATH"),
            headless=True, args=["--no-sandbox", "--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        p = browser.new_page(viewport={"width": 1920, "height": 1080}, locale="en-US", accept_downloads=True)
        errors = []
        p.on("pageerror", lambda e: errors.append(str(e)))
        p.goto(url, wait_until="domcontentloaded", timeout=60000)
        cmd = p.locator(".command-bar__input")
        issue(cmd,"Grasshopper")
        p.locator(".bp-canvas").wait_for(timeout=30000)
        p.get_by_label("Open TOMO3D project").set_input_files(source)
        p.get_by_text("4 nodes · 3 wires", exact=False).wait_for(timeout=30000)
        p.get_by_role("button", name="Live 3D preview").click()
        p.get_by_role("button", name="Fit View", exact=True).click()
        p.locator('[data-bp-id="box"] .bp-node__subtitle').click()
        p.locator('[data-bp-id="move"] .bp-node__subtitle').click(modifiers=["Shift"])
        assert p.locator(".bp-node.is-selected").count() == 2
        p.keyboard.press("Control+g")
        expect(p.locator("[data-bp-comment-group]")).to_have_count(1)
        try: p.get_by_test_id("bp-cluster-pack").click(timeout=8000)
        except Exception:
            p.screenshot(path=out/"failed-pack.png");(out/"failed-pack-dom.txt").write_text(p.locator("body").aria_snapshot(),encoding="utf-8")
            print("pack debug",p.locator(".bp-root").count(),p.locator(".bp-btn").all_text_contents(),errors,flush=True);raise
        proxy = p.locator('[data-bp-cluster="1"]')
        proxy.wait_for(timeout=15000)
        assert p.locator(".bp-node").count() == 3
        assert proxy.locator('[data-pin-dir="Input"]').count() == 1
        assert proxy.locator('[data-pin-dir="Output"]').count() == 1
        assert p.locator("svg.bp-wires path.bp-wire").count() == 2
        p.screenshot(path=out / "cluster-packed-ui.png")
        print("outer cluster: 3 displayed nodes, 2 typed crossing edges")

        def save(name):
            p.get_by_role("button", name=re.compile(r"^Arrange")).click()
            with p.expect_download() as d:
                p.get_by_role("menuitem", name=re.compile(r"Save .orbp")).click()
            d.value.save_as(out / name)
            return json.loads((out / name).read_text())

        packed = save("packed.orbp")
        assert packed["nodes"] == graph["nodes"] and packed["wires"] == graph["wires"]
        assert len(packed["clusters"]) == 1
        assert len(packed["commentGroups"]) == 1
        assert set(packed["commentGroups"][0]["nodeIds"]) == {"box","move"}
        undo=p.locator(".bp-root").get_by_role("button",name="Undo",exact=True)
        redo=p.locator(".bp-root").get_by_role("button",name="Redo",exact=True)
        undo.click();expect(proxy).to_have_count(0);expect(p.locator("[data-bp-comment-group]")).to_have_count(1)
        undo.click();expect(p.locator("[data-bp-comment-group]")).to_have_count(0)
        redo.click();expect(p.locator("[data-bp-comment-group]")).to_have_count(1)
        redo.click();expect(proxy).to_have_count(1)
        restored=save("packed-after-history.orbp")
        assert restored==packed,(restored,packed)
        # Find a hidden real node by name and enter its owning cluster.
        p.get_by_role("button",name="Find Node",exact=True).click()
        search=p.locator(".bp-menu input").first
        search.fill("box");search.press("Enter")
        p.get_by_test_id("bp-cluster-back").wait_for(timeout=15000)
        expect(p.locator('[data-bp-id="box"]')).to_have_class(re.compile(r"is-selected"))
        p.get_by_test_id("bp-cluster-back").click();proxy.wait_for(timeout=15000)
        proxy.locator(".bp-node__subtitle").dblclick()
        p.get_by_test_id("bp-cluster-back").wait_for(timeout=15000)
        assert p.locator('[data-bp-id="box"]').count() == 1
        assert p.locator('[data-bp-id="move"]').count() == 1
        assert p.locator('[data-bp-boundary="1"]').count() == 2
        assert p.locator("svg.bp-wires path.bp-wire").count() == 3
        p.screenshot(path=out / "cluster-inner-ui.png")
        print("inner cluster: 2 original nodes, 2 typed boundary nodes, all 3 original wires")
        depth = p.locator('[data-bp-id="box"] input[aria-label="Depth"]')
        print("depth inputs", p.locator('[data-bp-id="box"] input').evaluate_all("(a)=>a.map(x=>({label:x.getAttribute('aria-label'),type:x.type,value:x.value}))"))
        assert depth.count() == 1
        depth.fill("5")
        depth.press("Enter")
        edited = save("packed-edited.orbp")
        assert edited["nodes"][1]["params"]["depth"]["value"] == 5
        assert edited["wires"] == graph["wires"]
        p.get_by_test_id("bp-cluster-back").click()
        proxy.wait_for(timeout=15000)
        proxy.locator(".bp-node__subtitle").click()
        p.get_by_test_id("bp-cluster-unpack").click()
        assert proxy.count() == 0 and p.locator(".bp-node").count() == 4
        unpacked = save("unpacked-edited.orbp")
        assert "clusters" not in unpacked
        assert unpacked["nodes"] == edited["nodes"] and unpacked["wires"] == graph["wires"]
        assert unpacked["commentGroups"]==packed["commentGroups"]
        p.locator(".bp-root").get_by_role("button", name="Undo", exact=True).click()
        proxy.wait_for(timeout=15000)
        p.locator(".bp-root").get_by_role("button", name="Redo", exact=True).click()
        assert proxy.count() == 0
        # A fresh page is the cold-open proof; do not discard the active dirty
        # document via an unrelated confirmation dialog.
        p.close()
        p = browser.new_page(viewport={"width": 1920, "height": 1080}, locale="en-US", accept_downloads=True)
        p.on("pageerror", lambda e: errors.append(str(e)))
        p.goto(url, wait_until="domcontentloaded", timeout=60000)
        cmd=p.locator(".command-bar__input");issue(cmd,"Grasshopper")
        p.locator(".bp-canvas").wait_for(timeout=30000)
        p.get_by_label("Open TOMO3D project").set_input_files(out / "packed-edited.orbp")
        proxy = p.locator('[data-bp-cluster="1"]')
        proxy.wait_for(timeout=30000)
        p.get_by_role("button", name="Live 3D preview").click()
        p.get_by_role("button", name="Fit View", exact=True).click()
        assert p.locator(".bp-node").count() == 3
        proxy.locator(".bp-node__subtitle").click()
        p.keyboard.press("Control+d")
        p.wait_for_timeout(400)
        assert proxy.count() == 2
        duplicated = save("duplicated.orbp")
        assert len(duplicated["nodes"]) == 6 and len(duplicated["clusters"]) == 2
        assert len(duplicated["wires"]) == 4
        assert len({node["id"] for node in duplicated["nodes"]}) == 6
        assert len({wire["id"] for wire in duplicated["wires"]}) == 4
        # Reconnect a clone through its exposed typed interface. A display
        # proxy must never appear in the actual native graph/wire endpoint.
        clone = duplicated["clusters"][1]
        p.get_by_role("button", name="Fit View", exact=True).click()
        source_pin = p.locator('[data-bp-id="width"] [data-pin-dir="Output"]').first
        clone_pin = p.locator(f'[data-bp-id="{clone["id"]}"] [data-pin-dir="Input"]').first
        a, b = source_pin.bounding_box(), clone_pin.bounding_box()
        assert a and b
        p.mouse.move(a["x"]+a["width"]/2,a["y"]+a["height"]/2)
        p.mouse.down()
        p.mouse.move(b["x"]+b["width"]/2,b["y"]+b["height"]/2,steps=15)
        p.mouse.up()
        connected=save("clone-connected.orbp")
        assert len(connected["wires"]) == 5, connected["wires"]
        new=connected["wires"][-1]
        assert new["from_node"] == "width" and new["to_node"] == clone["ports"][0]["nodeId"]
        assert new["to_pin"] == clone["ports"][0]["pinId"]
        assert connected["wires"][:4] == duplicated["wires"]
        assert connected["commentGroups"]==packed["commentGroups"]
        assert not errors, errors
        browser.close()
    assert hashlib.sha256(source.read_bytes()).hexdigest() == sha
    print("pack/edit/back/unpack/atomic group+cluster undo/redo/hidden-node locate/cold open/duplicate/canonical reconnect passed; source unchanged")

if __name__ == "__main__":
    main()
