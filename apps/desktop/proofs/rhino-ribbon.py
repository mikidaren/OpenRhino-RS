"""Validate the live Rhino ribbon in Chromium. Usage: python ... URL [CHROMIUM]."""
import re
import sys
from playwright.sync_api import sync_playwright, expect

tabs = ["标准", "工作平面", "设置视图", "显示", "选择", "工作视窗配置", "可见性",
        "变动", "曲线工具", "曲面工具", "实体工具", "细分工具", "网格工具", "渲染工具", "出图"]
relocations = {
    "工作平面": ["AutoAlignCPlane"],
    "显示": ["Concept", "Monochrome"],
    "曲线工具": ["Elmo", "InflateCrv", "StretchCrv"],
    "曲面工具": ["SoftTransformSrf", "GlobalEdgeContinuity"],
    "实体工具": ["PushPull", "Inset", "MergeAllCoplanarFaces"],
    "细分工具": ["FillSubD", "SubDCrease"],
    "网格工具": ["ShrinkWrap", "QuadRemesh"],
    "渲染工具": ["BatchRenderNamedViews"],
    "出图": ["ClippingSections", "ClippingDrawings", "ExtractClippingSections", "ExtractClippingSlices"],
}

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=sys.argv[2] if len(sys.argv) > 2 else None,
                                 args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1680, "height": 960}, locale="zh-CN")
    page.goto(sys.argv[1], wait_until="domcontentloaded")
    ribbon = page.locator(".rhino-top-toolbar")
    tablist = ribbon.get_by_role("tablist")
    expect(tablist.get_by_role("tab")).to_have_text(tabs)
    plus = ribbon.get_by_role("button", name="选择工具栏")
    expect(plus).to_have_text("+")
    expect(tablist.get_by_role("button")).to_have_count(0)
    plus.focus()
    page.keyboard.press("Enter")
    picker = ribbon.get_by_role("group", name="工具栏列表")
    expect(picker.get_by_role("button")).to_have_text(tabs)
    picker.get_by_role("button", name="曲线工具").click()
    expect(tablist.get_by_role("tab", name="曲线工具")).to_have_attribute("aria-selected", "true")
    expect(picker).to_be_hidden()
    expect(plus).to_be_focused()
    plus.click()
    picker.get_by_role("button", name="设置视图").focus()
    page.keyboard.press("Escape")
    expect(picker).to_be_hidden()
    expect(plus).to_be_focused()

    planned = {"GlobalEdgeContinuity", "BatchRenderNamedViews"}
    all_relocated = {name for group in relocations.values() for name in group}
    strip = ribbon.locator(".rhino-ribbon__body")
    visible_icon_slots = 0
    for tab in tabs:
        tablist.get_by_role("tab", name=tab, exact=True).click()
        if tab == "标准":
            standard = strip.locator('.standard-tools button[data-command="Open"]').first
            assert standard.bounding_box()["width"] > 32, "The labeled Standard action must stay wide"
        slots = strip.locator(".rhino-ribbon-command").evaluate_all("""es => es.filter(e => e.getClientRects().length).map(e => {
            const box = e.getBoundingClientRect(); return [e.getAttribute('aria-label'), box.width, box.height];
        })""")
        for command, width, height in slots:
            assert abs(width - 32) < .5 and abs(height - 32) < .5, (tab, command, width, height)
        visible_icon_slots += len(slots)
        expect(tablist.get_by_role("tab", name=tab, exact=True)).to_have_attribute("aria-selected", "true")
        for name in sorted(all_relocated):
            icon = strip.get_by_role("button", name=name, exact=True)
            expect(icon).to_have_count(int(name in relocations.get(tab, [])))
            if name in relocations.get(tab, []) and name in planned:
                expect(icon).to_have_attribute("aria-disabled", "true")
                expect(icon).to_have_css("opacity", "0.35")
                assert icon.get_attribute("title") is None
                icon.hover()
                expect(page.get_by_role("tooltip")).to_contain_text("规划中")
                icon.scroll_into_view_if_needed()
                bounds = icon.bounding_box()
                page.mouse.click(bounds["x"] + bounds["width"] / 2, bounds["y"] + bounds["height"] / 2)
                notices = page.get_by_text(f"{name}：此命令为 P2 规划项，当前版本暂未启用。", exact=True)
                expect(notices).to_have_count(1)
                icon.focus()
                page.keyboard.press("Enter")
                expect(notices).to_have_count(2)
    tablist.get_by_role("tab", name="变动").click()
    strip.get_by_role("button", name="Move", exact=True).click()
    # Both the small component harness and the live app expose the invoked command.
    expect(page.get_by_text(re.compile(r"(?:^Move$|(?:Move).*选取|选取.*(?:Move)|Point to move from|Select objects for Move)")).last).to_be_visible()
    assert visible_icon_slots > 100, visible_icon_slots
    print(f"PASS: 15 native tabs, + picker, {visible_icon_slots} regular 32×32 icon slots, V9 regrouping, planned click/Enter, live Move dispatch")
