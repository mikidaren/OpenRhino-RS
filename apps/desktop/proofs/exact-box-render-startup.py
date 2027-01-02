"""Run on the packaged workspace (including both real WASM modules).
TOMO_BOX_URL=http://127.0.0.1:4173/ CHROMIUM_PATH=... python proofs/exact-box-render-startup.py
"""
import os
import re

from playwright.sync_api import expect, sync_playwright


with sync_playwright() as playwright:
    browser = playwright.chromium.launch(
        executable_path=os.environ["CHROMIUM_PATH"],
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
    )
    page = browser.new_page(viewport={"width": 1366, "height": 900}, locale="zh-CN")
    renderer = re.compile(r"/(?:tomo-render/|assets/RenderPane-)")
    render_requests = []
    page.on("request", lambda request: render_requests.append(request.url) if renderer.search(request.url) else None)
    url = os.environ["TOMO_BOX_URL"]
    page.goto(url, wait_until="commit")
    box = page.get_by_role("button", name="盒体", exact=True).first
    prompt = page.locator(".command-bar__prompt-text")
    box.click()
    expect(prompt).to_contain_text("指定底面第一个角点")
    canvas = page.locator(".viewport3d canvas").first
    canvas.wait_for()
    bounds = canvas.bounding_box()
    assert bounds is not None

    def pick(x, y):
        page.mouse.click(bounds["x"] + bounds["width"] * x, bounds["y"] + bounds["height"] * y)

    pick(.44, .53)
    expect(prompt).to_contain_text("指定底面对角点")
    pick(.61, .63)
    expect(prompt).to_contain_text("指定高度")
    pick(.64, .37)
    expect(page.locator(".command-bar__log-text").last).to_contain_text(
        re.compile(r"Created exact Box|已创建精确"))
    expect(page.locator(".rhino-status-bar__selection-total")).to_contain_text(re.compile(r"/\s*1\b"))

    # Cover the old 1.5 s idle timer, then allow its idle callback to run.
    page.wait_for_timeout(1800)
    page.evaluate("() => new Promise(resolve => requestIdleCallback(resolve, { timeout: 4000 }))")
    assert not render_requests, f"Renderer started without intent: {render_requests}"

    with page.expect_response(lambda response: "/tomo-render/tomo_render_bg.wasm" in response.url) as wasm:
        page.get_by_role("button", name="TOMO 渲染", exact=True).first.click()
    assert wasm.value.ok
    render = page.locator(".tr-host")
    expect(render).to_be_visible()
    expect(render).to_have_attribute("aria-busy", "false", timeout=45000)
    expect(render.get_by_role("alert")).to_have_count(0)
    print("Physical Box created its native body without starting Render; explicit Render produced a frame.")
