"""Prove Rhino OSnap startup avoids layout reads without changing genuine docking.

Serve apps/desktop/dist on loopback before running this script. Optional
CHROMIUM_PATH selects a locally installed headless Chromium executable.
"""
import argparse
import os
from pathlib import Path
import runpy
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

existing = runpy.run_path(str(Path(__file__).with_name("rhino-osnap-docking.py")))
assert_layout = existing["assert_layout"]
target_center = existing["target_center"]
start_drag = existing["start_drag"]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("url")
    args = p.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
        p.error("Use a loopback URL.")

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )
        page = browser.new_page(viewport={"width": 1600, "height": 1000}, locale="en-US")
        page.add_init_script("""(() => {
            window.osnapDockLayoutReads = [];
            const rects = Element.prototype.getClientRects;
            Element.prototype.getClientRects = function (...args) {
                if (this.id !== 'rhino-osnap-left-dock') return rects.apply(this, args);
                const before = performance.now();
                const result = rects.apply(this, args);
                window.osnapDockLayoutReads.push(performance.now() - before);
                return result;
            };
        })()""")
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(args.url)
        base = assert_layout(page, "bottom", 52)
        startup_layout_reads = page.evaluate("window.osnapDockLayoutReads")
        assert not startup_layout_reads, f"Idle OSnap forced synchronous layout: {startup_layout_reads}"
        labels = base.get_by_role("checkbox").evaluate_all("els=>els.map(x=>x.getAttribute('aria-label'))")
        assert labels == ["End", "Near", "Point", "Mid", "Cen", "Int", "Perp", "Tan", "Quad", "Node", "Vertex", "Project", "Disable"], labels
        assert base.bounding_box()["y"] < page.locator(".rhino-status-bar__row--1").bounding_box()["y"]
        expect(page.locator("#rhino-viewport-tabs-dock .rhino-status-bar__viewport-tabs")).to_be_visible()
        expect(page.locator(".rhino-status-bar .rhino-status-bar__viewport-tabs")).to_have_count(0)
        for name in ["Node", "Vertex", "Project", "Disable"]:
            expect(base.get_by_role("checkbox", name=name, exact=True)).to_be_enabled()
        base.get_by_role("checkbox", name="Node", exact=True).check()
        base.get_by_role("checkbox", name="Project", exact=True).check()
        disable = base.get_by_role("checkbox", name="Disable", exact=True)
        disable.check()
        master = page.locator(".rhino-aid-toggle").filter(has_text="Osnap")
        expect(master).to_have_attribute("aria-pressed", "false")
        expect(base.get_by_role("checkbox", name="Node", exact=True)).to_be_checked()
        disable.uncheck()
        expect(master).to_have_attribute("aria-pressed", "true")

        # Keyboard portal adoption must retain a single reachable grip.
        page.locator(".rhino-osnap-bar__grip").focus()
        page.keyboard.press("Enter")
        assert_layout(page, "left", 26)
        expect(page.locator(".rhino-osnap-bar__grip")).to_be_focused()
        page.keyboard.press("Enter")
        assert_layout(page, "floating", 26)
        page.keyboard.press("Enter")
        assert_layout(page, "bottom", 52)

        left = page.locator("#rhino-osnap-left-dock")
        left_target = target_center(left, 4)
        start_drag(page, left_target)
        expect(page.locator("[data-osnap-target=left]")).to_be_visible()
        page.keyboard.press("Escape")
        page.mouse.up()
        expect(page.locator("[data-osnap-target]")).to_have_count(0)
        assert_layout(page, "bottom", 52)
        start_drag(page, left_target)
        expect(page.locator("[data-osnap-target=left]")).to_be_visible()
        page.mouse.up()
        dock = assert_layout(page, "left", 26)
        expect(left.locator("[data-osnap-dock=left]")).to_be_visible()
        expect(dock.get_by_role("checkbox", name="Node", exact=True)).to_be_checked()
        expect(dock.get_by_role("checkbox", name="Project", exact=True)).to_be_checked()

        page.reload()
        assert_layout(page, "left", 26)
        controls = page.get_by_role("combobox", name="Controls", exact=True)
        controls.select_option("sketchup")
        expect(page.locator("#rhino-osnap-left-dock")).to_have_count(0)
        expect(page.locator("[data-osnap-dock=left]")).to_have_count(0)
        controls.select_option("rhino")
        assert_layout(page, "left", 26)
        start_drag(page, (1150, 740))
        expect(page.locator("[data-osnap-target=floating]")).to_be_visible()
        page.mouse.up()
        floating = assert_layout(page, "floating", 26)
        floating.get_by_role("button", name="Collapse Osnap").click()
        expect(floating.get_by_role("checkbox")).to_have_count(0)
        page.reload()
        floating = page.locator("[data-osnap-dock=floating]")
        floating.get_by_role("button", name="Expand Osnap").click()
        assert_layout(page, "floating", 26)
        page.set_viewport_size({"width": 1000, "height": 650})
        page.wait_for_function("""()=>{
            const r=document.querySelector('[data-osnap-dock=floating]').getBoundingClientRect();
            return r.x>=7 && r.y>=7 && r.right<=innerWidth-7 && r.bottom<=innerHeight-7;
        }""")
        start_drag(page, target_center(page.locator(".rhino-status-bar__row--1")))
        expect(page.locator("[data-osnap-target=bottom]")).to_be_visible()
        page.mouse.up()
        assert_layout(page, "bottom", 52)
        page.reload()
        assert_layout(page, "bottom", 52)
        assert not errors, errors
        print("PASS: 13 canonical controls; 52→26→52px; left/float/bottom drag, Escape, fold, reload and viewport clamp")
        browser.close()


if __name__ == "__main__":
    main()
