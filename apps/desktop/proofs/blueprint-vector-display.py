"""Exercise the real read-only Vector Display overlay without baking CAD objects."""
import argparse
import io
import json
from pathlib import Path
import os
import re
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import expect, sync_playwright


def chromatic_pixels(raw):
    image = Image.open(io.BytesIO(raw)).convert("RGB")
    return sum(1 for r, g, b in image.getdata()
               if (r > 145 and r > 1.45 * g and r > 1.35 * b)
               or (g > 135 and g > 1.45 * r and g > 1.3 * b))


def photograph(canvas):
    return chromatic_pixels(canvas.screenshot(animations="disabled"))


def wait_for_change(page, canvas, reference, sign):
    samples = []
    for _ in range(15):
        value = photograph(canvas)
        samples.append(value)
        if sign * (value - reference) >= 12:
            return value
        page.wait_for_timeout(240)
    raise AssertionError(f"Arrow pixels did not change by {sign:+d} × 12 from {reference}: {samples}")


def replay(page, url, ui_only=False):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(url, wait_until="domcontentloaded")
    graph = {
        "version": "1.0", "name": "Read-only arrow proof", "description": "",
        "nodes": [{
            "id": "arrows", "kind": "vector.display", "position": [50, 34],
            "params": {
                "base": {"kind": "Vec3List", "value": [
                    {"x": -4, "y": -3, "z": 1}, {"x": -4, "y": 2, "z": 2},
                ]},
                "vector": {"kind": "Vec3List", "value": [{"x": 9, "y": 1, "z": 4}]},
            },
        }, {
            "id": "direction", "kind": "input.vec3", "position": [-300, 34],
            "params": {"x": {"kind": "Float", "value": 9}, "y": {"kind": "Float", "value": 1},
                       "z": {"kind": "Float", "value": 4}},
        }],
        "wires": [],
    }
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name": "read-only-arrow.orbp", "mimeType": "application/json", "buffer": json.dumps(graph).encode(),
    })
    expect(page.locator(".command-bar__log-text").filter(has_text="read-only-arrow.orbp").last).to_be_visible(timeout=60000)
    command = page.locator(".command-bar__input")
    command.fill("Grasshopper")
    command.press("Enter")
    ribbon = page.get_by_test_id("gh-component-ribbon")
    expect(ribbon.get_by_role("tabpanel")).to_have_attribute("aria-busy", "false", timeout=90000)
    ribbon.get_by_role("tab", name="Vector", exact=True).click()
    menu = ribbon.locator('[data-gh-node-kind="vector.display"]')
    menu.hover()
    expect(page.locator(".bp-component-help")).to_contain_text("No geometry or data output", timeout=5000)
    page.keyboard.press("Escape")
    node = page.locator('[data-bp-id="arrows"]')
    expect(node.locator('[data-pin-dir="Output"]')).to_have_count(0)
    page.get_by_role("button", name="Fit View", exact=True).click()
    source = page.locator('[data-bp-id="direction"] [data-bp-pin][data-pin-dir="Output"]')
    target = node.locator('[data-bp-pin][data-pin-id="vector"]')
    source.drag_to(target)
    expect(target).to_have_attribute("data-bp-help-connected", "true")
    visible = node.get_by_role("button", name="Hide viewport preview")
    invisible = node.get_by_role("button", name="Show viewport preview")
    expect(visible).to_have_attribute("aria-pressed", "true")
    if ui_only:
        visible.click()
        expect(invisible).to_have_attribute("aria-pressed", "false")
        invisible.click()
        expect(visible).to_have_attribute("aria-pressed", "true")
        assert not errors, errors
        print("PASS UI only: displayed help, no CAD/data output pin, and real per-node toggle", flush=True)
        return

    canvas = page.locator(".pane--viewport canvas").first
    expect(canvas).to_be_visible(timeout=120000)
    command.fill("Build")
    command.press("Enter")
    build = page.locator(".command-bar__log-text").filter(has_text=re.compile(r"^Build ")).last
    expect(build).to_have_text(re.compile(r"^Build .*0 meshes · 0 curves .*no errors"), timeout=60000)
    # Fit once while visible, then keep the camera fixed for hide and restore.
    command.fill("ZE")
    command.press("Enter")
    page.wait_for_timeout(400)
    on = photograph(canvas)
    visible.click()
    expect(invisible).to_have_attribute("aria-pressed", "false")
    off = wait_for_change(page, canvas, on, -1)
    invisible.click()
    expect(visible).to_have_attribute("aria-pressed", "true")
    restored = wait_for_change(page, canvas, off, 1)

    page.get_by_test_id("bp-bake-all-btn").click()
    expect(page.locator(".command-bar__log-text").filter(has_text="Bake: compile a current supported exact Blueprint output first.").last).to_be_visible()
    page.get_by_role("button", name="Arrange ▾", exact=True).click()
    with page.expect_download() as download:
        page.get_by_title("Download graph as .orbp JSON", exact=True).click()
    saved = json.loads(Path(download.value.path()).read_bytes())
    assert saved["nodes"][0]["kind"] == "vector.display"
    assert saved["nodes"][0]["params"] == graph["nodes"][0]["params"]
    assert len(saved["wires"]) == 1
    assert saved["wires"][0]["from_node"] == "direction" and saved["wires"][0]["to_pin"] == "vector"
    assert not errors, errors
    print(f"PASS real vector overlay pixels {on}->{off}->{restored}, actual Bake declined, .orbp preserved", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--ui-only", action="store_true", help="Check controls without claiming a native render.")
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
        parser.error("Use a loopback URL.")
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
                                             args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        page = browser.new_page(locale="en-US", viewport={"width": 1540, "height": 1000}, accept_downloads=True)
        replay(page, args.url, args.ui_only)
        browser.close()


if __name__ == "__main__":
    main()
