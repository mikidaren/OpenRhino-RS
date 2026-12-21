"""Verify Rhino dock resize, keyboard behavior and reload in Chromium.

Usage: CHROMIUM_PATH=/usr/bin/chromium python proofs/rhino-dock-widths.py http://127.0.0.1:1420
Fixture: run Vite and add --fixture, URL /proofs/fixtures/rhino-dock-widths.html.
"""
import argparse
import json
import os
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("url")
p.add_argument("--fixture", action="store_true", help="Loopback dock-only React fixture with ?scale= support.")
p.add_argument("--dpr", type=int, choices=(1, 2))
p.add_argument("--scale", type=float, choices=(1, 1.35, 1.5))
args = p.parse_args()
if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
    p.error("Use a loopback URL.")

key = "tomo3d.rhinoDockWidths.v1"


def read(page):
    return page.evaluate("""() => {
      const element = (selector) => document.querySelector(selector);
      const width = (selector) => element(selector).getBoundingClientRect().width;
      const left = element('.rhino-left-sidebar__grid');
      return {
        left: width('.rhino-left-palette'), right: width('.right-dock'), rail:width('.right-rail'),
        leftHit:width('[data-dock-resize="left"]'), rightHit:width('[data-dock-resize="right"]'),
        gridColumns: getComputedStyle(left).gridTemplateColumns.split(' ').length,
        canvasZoom: element('.viewport3d canvas, [data-canvas]').currentCSSZoom,
        dpr: devicePixelRatio,
      };
    }""")


def persisted(page):
    raw = page.evaluate("(key) => localStorage.getItem(key)", key)
    return json.loads(raw) if raw else None


def resize(page, side, dx, cancel=None, during=None):
    handle = page.locator(f'[data-dock-resize="{side}"]')
    box = handle.bounding_box()
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    handle.evaluate("""node => {
      node.addEventListener("pointerdown", e => { node.dataset.proofPointer = e.pointerId; }, {once:true});
    }""")
    page.mouse.move(x, y)
    page.mouse.down()
    pointer_id = handle.get_attribute("data-proof-pointer")
    assert pointer_id and handle.evaluate("(node, id) => node.hasPointerCapture(id)", int(pointer_id)), (
        "The resize edge did not capture the real mouse pointer",
        page.evaluate("([x,y]) => document.elementFromPoint(x,y)?.outerHTML.slice(0,220)", [x,y]),
    )
    page.mouse.move(x + dx, y, steps=3)
    if during:
        during()
    if cancel == "Escape":
        page.keyboard.press("Escape")
    elif cancel == "pointercancel":
        handle.dispatch_event("pointercancel", {"pointerId": int(pointer_id)})
    page.mouse.up()


def check(page, dpr, scale, left, right, cols):
    m = read(page)
    factor = scale / 1.35
    for name, value in {"left":left*factor, "right":right*factor, "rail":48*factor, "leftHit":4, "rightHit":4}.items():
        assert abs(m[name] - value) < 1, (dpr, scale, name, m, value)
    assert m["canvasZoom"] == 1 and m["dpr"] == dpr and m["gridColumns"] == cols, m
    return m


with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
                                args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    for dpr in ((args.dpr,) if args.dpr else (1, 2)):
        for scale, label in ((1, "100%"), (1.35, "135% (default)"), (1.5, "150%")):
            if args.scale and scale != args.scale:
                continue
            page = browser.new_page(viewport={"width":1640, "height":960}, device_scale_factor=dpr, locale="en-US", reduced_motion="reduce")
            page.goto(f"{args.url}?scale={scale}" if args.fixture else args.url)
            expect(page.locator('[data-dock-resize="left"]')).to_be_visible(timeout=30000)
            if not args.fixture:
                page.keyboard.press("Control+,")
                dialog = page.get_by_role("dialog")
                expect(dialog).to_be_visible()
                dialog.get_by_role("button", name="Appearance", exact=True).click()
                dialog.get_by_role("button", name=label, exact=True).click()
                dialog.get_by_role("button", name="OK", exact=True).click()
            expect(page.locator('[data-dock-resize="right"]')).to_be_visible()
            check(page, dpr, scale, 76, 280, 2)
            resize(page, "right", -2)
            assert persisted(page) is None
            factor = scale / 1.35
            resize(page, "left", 36 * factor)
            check(page, dpr, scale, 112, 280, 3)
            resize(page, "left", 36 * factor)
            check(page, dpr, scale, 148, 280, 4)
            before = persisted(page)
            resize(page, "right", -105 * factor, "Escape", lambda: check(page, dpr, scale, 148, 385, 4))
            check(page, dpr, scale, 148, 280, 4)
            resize(page, "right", -95 * factor, "pointercancel")
            assert persisted(page) == before
            check(page, dpr, scale, 148, 280, 4)
            resize(page, "right", 400 * factor)
            check(page, dpr, scale, 148, 220, 4)
            resize(page, "right", -500 * factor)
            check(page, dpr, scale, 148, 520, 4)
            right = page.locator('[data-dock-resize="right"]')
            right.press("ArrowRight")
            check(page, dpr, scale, 148, 510, 4)
            page.reload()
            expect(right).to_be_visible()
            print(f"DPR {dpr}, {scale}: {check(page, dpr, scale, 148, 510, 4)}", flush=True)
            assert persisted(page) == {"left":148, "right":510}
            page.close()
    browser.close()
