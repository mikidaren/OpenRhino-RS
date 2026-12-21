"""Exercise Rhino interface scale and persistence on a loopback production build.

Example: CHROMIUM_PATH=/path/to/chromium python proofs/rhino-ui-scale.py http://127.0.0.1:1420
"""
import argparse
import os
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("url")
args = p.parse_args()
if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
    p.error("Use a loopback URL.")

read = """() => {
    const box = s => document.querySelector(s).getBoundingClientRect();
    const font = s => {
      const el = document.querySelector(s);
      return parseFloat(getComputedStyle(el).fontSize) * el.currentCSSZoom;
    };
    return {
      menu: box('.rhino-menu-bar').height, menuFont: font('.rhino-menu__top'),
      command: box('.command-bar').height, commandFont: font('.command-bar__input'),
      commandWidth: box('.command-bar').width, appWidth: box('.app').width,
      ribbonTabs: box('.rhino-ribbon__tab-strip').height,
      ribbon: box('.rhino-ribbon__body').height,
      left: box('.rhino-left-palette').width,
      status: box('.rhino-status-bar__row--1').height + box('.rhino-status-bar__row--2').height,
      tabs: box('.rhino-status-bar__viewport-tabs').height,
      canvasZoom: document.querySelector('.viewport3d canvas').currentCSSZoom,
      dpr: window.devicePixelRatio,
    };
}"""
reference = {"menu": 30, "menuFont": 13, "command": 54, "commandFont": 13, "ribbonTabs": 30, "ribbon": 40, "left": 76, "status": 52, "tabs": 26}

with sync_playwright() as p:
    browser = p.chromium.launch(
        executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
    )
    for dpr in (1, 2):
        page = browser.new_page(viewport={"width": 1640, "height": 960}, device_scale_factor=dpr, locale="en-US")
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(args.url)
        expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=30000)

        def appearance():
            page.keyboard.press("Control+,")
            dialog = page.get_by_role("dialog")
            expect(dialog).to_be_visible()
            dialog.get_by_role("button", name="Appearance", exact=True).click()
            return dialog

        def measure(scale):
            page.wait_for_function(
                """n=>Number(getComputedStyle(document.querySelector('.app')).getPropertyValue('--tomo-ui-scale'))===n""",
                arg=scale,
            )
            m = page.evaluate(read)
            for key, nominal in reference.items():
                assert abs(m[key] - nominal * scale / 1.35) < 1, (key, scale, m[key])
            assert abs(m["commandWidth"] - m["appWidth"]) < 1, m
            assert m["canvasZoom"] == 1 and m["dpr"] == dpr, m
            return m

        measure(1.35)
        dialog = appearance()
        expect(dialog.get_by_role("button", name="135% (default)", exact=True)).to_have_attribute("aria-pressed", "true")
        for label, scale in (("100%", 1), ("120%", 1.2), ("150%", 1.5)):
            dialog.get_by_role("button", name=label, exact=True).click()
            expect(dialog.get_by_role("button", name=label, exact=True)).to_have_attribute("aria-pressed", "true")
            print(f"DPR {dpr}, {label}: {measure(scale)}", flush=True)
        dialog.get_by_role("button", name="OK", exact=True).click()
        page.reload()
        expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=30000)
        measure(1.5)
        dialog = appearance()
        expect(dialog.get_by_role("button", name="150%", exact=True)).to_have_attribute("aria-pressed", "true")
        assert not errors, errors
        page.close()
    browser.close()
