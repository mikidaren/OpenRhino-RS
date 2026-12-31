"""Verify Blueprint component help through actual ribbon insert/search and port hover."""
import argparse
import json
import os
import re
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright


def show(page, anchor, title, detail):
    anchor.hover()
    help_card = page.locator(".bp-component-help[role=tooltip]")
    expect(help_card).to_have_count(1)
    expect(help_card).to_contain_text(title)
    expect(help_card).to_have_attribute("data-stage", "detail", timeout=5000)
    expect(help_card).to_contain_text(detail)
    assert anchor.get_attribute("aria-describedby")
    assert help_card.bounding_box()["width"] < 360
    return help_card


def replay(browser, url, chinese, baseline, native_preview):
    page = browser.new_page(locale="zh-CN" if chinese else "en-US", viewport={"width": 1540, "height": 1000})
    errors = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.goto(url, wait_until="domcontentloaded")
    command = page.locator(".command-bar__input")
    command.fill("Grasshopper", timeout=60000)
    command.press("Enter")
    root = page.locator(".bp-root")
    ribbon = page.get_by_test_id("gh-component-ribbon")
    expect(ribbon.get_by_role("tabpanel")).to_have_attribute("aria-busy", "false", timeout=90000)
    ribbon.get_by_role("tab", name="实体" if chinese else "Solid", exact=True).click()
    box = ribbon.locator('[data-gh-node-kind="solid.box"]')
    if baseline:
        box.hover()
        page.wait_for_timeout(1200)
        assert "Width:Float" in box.get_attribute("title")
        assert page.locator(".bp-component-help[role=tooltip]").count() == 0
        print("Baseline: English-only Width:Float title, no detailed component help", flush=True)
        page.close()
        return
    box_help = show(page, box, "长方体 | Box" if chinese else "Box",
                    "按尺寸构造长方体" if chinese else "creating a box solid")
    page.keyboard.press("Escape")
    expect(box_help).to_have_count(0)
    assert not box.get_attribute("aria-describedby")
    box.click()
    node = root.locator('[data-bp-kind="solid.box"]').last
    expect(node).to_be_visible()
    width = node.locator('[data-bp-pin][data-pin-id="width"]')
    pin_card = show(page, width, "宽度 · 输入" if chinese else "Width · Input",
                    "米（m）" if chinese else "metres (m)")
    expect(pin_card).to_contain_text("未连接" if chinese else "Not connected")
    width.click()
    expect(pin_card).to_have_count(0)
    if native_preview:
        def build_and_expect(pattern):
            command.fill("Build")
            command.press("Enter")
            builds = page.locator(".command-bar__log-text").filter(has_text=re.compile(r"^Build "))
            expect(builds.last).to_have_text(re.compile(pattern), timeout=60000)

        build_and_expect(r"Build .*: 1 meshes · 0 curves .* no errors")
        toggle = node.get_by_role("button", name="隐藏视口预览" if chinese else "Hide viewport preview")
        expect(toggle).to_have_attribute("aria-pressed", "true")
        toggle.click()
        hidden = node.get_by_role("button", name="显示视口预览" if chinese else "Show viewport preview")
        expect(hidden).to_have_attribute("aria-pressed", "false")
        build_and_expect(r"Build .*: 0 meshes · 0 curves .* no errors")
        hidden.click()
        expect(toggle).to_have_attribute("aria-pressed", "true")
        build_and_expect(r"Build .*: 1 meshes · 0 curves .* no errors")
        print("PASS native/WASM Box visible → hidden → restored", flush=True)
    title = node.locator(".bp-node__title")
    title_card = show(page, title, "长方体 | Box" if chinese else "Box", "用法" if chinese else "How to use")
    # Leave the card and its trigger; geometry/manipulation remains clickable.
    page.mouse.move(10, 10)
    expect(title_card).to_have_count(0)

    root.get_by_title("添加组件（也可右击画布）" if chinese else "Add a node (or right-click the canvas)", exact=True).click()
    search = root.get_by_role("textbox", name="搜索节点" if chinese else "Search nodes")
    search.fill("两点线" if chinese else "curve.line")
    line = root.locator(".bp-menu__item").filter(has_text="curve.line").first
    usage = show(page, line, "两点线 | Line (2-Point)" if chinese else "Line (2-Point)",
                 "连接起点与终点" if chinese else "Connect a start point")
    line.click()
    expect(usage).to_have_count(0)
    expect(root.locator('[data-bp-kind="curve.line"]').last).to_be_visible()
    assert not errors, errors
    print("PASS", "zh-CN" if chinese else "en-US", "ribbon → node → port → search; timed help; Escape and real insertion", flush=True)
    page.close()



def migrated_archive(browser, url):
    page = browser.new_page(locale="en-US", viewport={"width": 1540, "height": 1000}, accept_downloads=True)
    page.goto(url, wait_until="domcontentloaded")
    integer = lambda value: {"kind": "Int", "value": value}
    real = lambda value: {"kind": "Float", "value": value}
    xyz = lambda x, y, z: {"kind": "Vec3", "value": {"x": x, "y": y, "z": z}}
    source = {"version": "1.0", "name": "Legacy Web primitives", "description": "", "nodes": [
        {"id": "slider", "kind": "input.float_literal", "position": [35, 90], "params": {"value": real(.75)}},
        {"id": "roof", "kind": "solid.paraboloid", "position": [325, 100],
         "params": {"center": xyz(4, 2, 3), "radius": real(7), "u_steps": integer(30)}},
        {"id": "frustum", "kind": "solid.truncated_pyramid", "position": [325, 470],
         "params": {"base": xyz(1, 2, 3), "sides": integer(6), "bottom_radius": real(5), "height": real(4),
                    "top_radius": real(1.5), "rotation_deg": real(30), "v_steps": integer(4)}},
    ], "wires": [{"id": "w0", "from_node": "slider", "from_pin": "value", "to_node": "frustum", "to_pin": "top_radius"}]}

    def open_graph(value, name):
        page.get_by_label("Open TOMO3D project").set_input_files({
            "name": name, "mimeType": "application/json", "buffer": json.dumps(value).encode(),
        })
        expect(page.locator(".command-bar__log-text").filter(has_text=name).last).to_be_visible(timeout=60000)
        if not page.locator(".bp-canvas").is_visible():
            command = page.locator(".command-bar__input")
            command.fill("Grasshopper")
            command.press("Enter")
        expect(page.locator('[data-bp-id="roof"] button[data-pin-id="origin"]')).to_be_attached(timeout=60000)
        expect(page.locator('[data-bp-id="frustum"] button[data-pin-id="distance"].is-connected')).to_be_attached()

    open_graph(source, "legacy-web.orbp")
    page.get_by_role("button", name="Arrange ▾", exact=True).click()
    with page.expect_download() as download:
        page.get_by_title("Download graph as .orbp JSON", exact=True).click()
    saved = json.loads(Path(download.value.path()).read_bytes())
    roof, frustum = saved["nodes"][1:]
    assert roof["params"] == {"origin": xyz(4, 2, 3), "radius": real(7), "height": real(3), "u_steps": integer(30)}
    assert frustum["params"] == {"origin": xyz(1, 2, 3), "count": integer(6), "radius": real(5), "height": real(4),
                                 "distance": real(1.5), "rotation_deg": real(30), "v_steps": integer(4)}
    assert saved["wires"] == [{**source["wires"][0], "to_pin": "distance"}]
    page.close()
    page = browser.new_page(locale="en-US", viewport={"width": 1540, "height": 1000})
    page.goto(url, wait_until="domcontentloaded")
    open_graph(saved, "native-ports-cold.orbp")
    print("PASS archived ORBP reopens through workbench; explicit 30° rotation, coordinates, dimensions and authored wire survive download/reopen", flush=True)
    page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("--legacy-ports", action="store_true", help="Also open and resave an archived Web graph.")
    parser.add_argument("--legacy-only", action="store_true", help="Run only the archived Web graph check.")
    parser.add_argument("--native-preview", action="store_true", help="Use a build with the real Rust WASM worker.")
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
        parser.error("Use a loopback URL.")
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
                                             args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        if not args.legacy_only:
            replay(browser, args.url, True, args.baseline, args.native_preview)
            if not args.baseline:
                replay(browser, args.url, False, False, args.native_preview)
        if args.legacy_ports or args.legacy_only:
            migrated_archive(browser, args.url)
        browser.close()


if __name__ == "__main__":
    main()
