#!/usr/bin/env python3
"""Verify the actual SVG paths after opening every Rhino left flyout in Chromium.

Run on any loopback production URL or the optional Vite fixture:
  python proofs/rhino-left-glyphs.py http://127.0.0.1:5173/proofs/fixtures/rhino-left-glyphs.html
"""
import argparse
import os
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("url")
parser.add_argument("--chromium", default=os.environ.get("CHROMIUM_PATH"))
args = parser.parse_args()
if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
    parser.error("Use a loopback URL.")

with sync_playwright() as p:
    browser = p.chromium.launch(
        executable_path=args.chromium,
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
    )
    page = browser.new_page(viewport={"width": 1536, "height": 1000}, locale="en-US")
    page.set_default_timeout(8000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto(args.url, wait_until="domcontentloaded")
    slots = page.locator(".rhino-left-palette [data-slot-id]")
    expect(slots).to_have_count(14, timeout=15000)
    count = 0
    for slot in slots.all():
        group = slot.get_attribute("data-slot-id")
        primary = slot.locator(".rhino-sidebar-btn")
        expect(primary.locator("svg[data-rhino-tool-glyph]")).to_be_visible()
        slot.locator(".rhino-left-palette__corner").click()
        panel = page.locator(f'[data-flyout-group="{group}"]')
        expect(panel).to_be_visible()
        icons = panel.locator(".rhino-left-palette__action svg[data-rhino-tool-glyph]")
        rendered = icons.evaluate_all("""els=>els.map(el=>({
          hidden:el.getAttribute('aria-hidden'),
          focusable:el.getAttribute('focusable'),
          plan:el.closest('button').getAttribute('aria-disabled'),
          label:el.closest('button').getAttribute('aria-label'),
          geometry:[...el.querySelectorAll('path')].map(p=>p.getAttribute('d')).join('|'),
          bounds:(()=>{const {x,y,width,height}=el.getBBox();return [x,y,x+width,y+height];})(),
        }))""")
        assert len(rendered) == panel.locator(".rhino-left-palette__action").count(), group
        assert all(i["hidden"] == "true" and i["focusable"] == "false" and i["label"]
                   and i["geometry"] and min(i["bounds"]) >= 0 and max(i["bounds"]) <= 24
                   for i in rendered), (group, rendered)
        assert len({i["geometry"] for i in rendered}) == len(rendered), group
        if group == "circle":
            assert len(rendered) == 10 and all(i["plan"] in (None, "true") for i in rendered), rendered
            assert "M4 12h16" in rendered[1]["geometry"] and "M4 12h16" not in rendered[0]["geometry"]
        count += len(rendered)
        panel.get_by_role("button", name="Close", exact=True).click()
    assert count == 268, count
    assert not errors, errors
    browser.close()
    print("PASS: 268 mounted SVG diagrams across 14 flyouts; 10 distinct Circle variants, preserved accessible/disabled semantics.")
