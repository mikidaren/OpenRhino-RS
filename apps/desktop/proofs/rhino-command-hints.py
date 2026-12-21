"""Run in Chromium against a Rhino workbench URL served from the tested build."""
import sys
from playwright.sync_api import sync_playwright, expect

def hover(page, anchor, title, *, details=False):
    tooltip = page.get_by_role("tooltip")
    anchor.hover()
    expect(tooltip).to_be_visible()
    expect(tooltip).to_have_attribute("data-stage", "label")
    expect(tooltip.locator("strong")).to_have_text(title)
    assert anchor.get_attribute("title") is None
    assert anchor.get_attribute("aria-describedby") == tooltip.get_attribute("id")
    if details:
        expect(tooltip).to_have_attribute("data-stage", "detail")
        expect(tooltip.get_by_text("步骤", exact=True)).to_be_visible()
    return tooltip

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=sys.argv[2] if len(sys.argv) > 2 else None,
                                 args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    context = browser.new_context(viewport={"width": 1760, "height": 980}, locale="zh-CN")
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto(sys.argv[1], wait_until="domcontentloaded")
    ribbon = page.locator(".rhino-top-toolbar")
    fixed = ribbon.locator(".rhino-top-toolbar__quick-controls")
    hover(page, fixed.get_by_role("button", name="4View", exact=True), "四视窗 | 4View")
    hover(page, fixed.locator(".rhino-gumball-toggle"), "操作轴 | Gumball")
    hover(page, ribbon.locator(".rhino-ribbon-btn--options"), "选项 | Options")
    header = ribbon.get_by_role("tablist")
    header.get_by_role("tab", name="变动").click()
    transformed = ribbon.get_by_role("button", name="Move", exact=True)
    hover(page, transformed, "移动 | Move", details=True)
    hover(page, ribbon.locator(".rhino-ribbon-btn--save"), "保存 | Save")
    header.get_by_role("tab", name="标准", exact=True).click()
    hover(page, ribbon.locator('.standard-tools button[data-command=Box]').first, "立方体 | Box", details=True)

    ribbon.get_by_role("button", name="更多工具", exact=True).click()
    more = page.get_by_role("dialog", name="更多工具")
    tip = hover(page, more.locator('button[data-command=Line]').first, "直线 | Line", details=True)
    assert tip.evaluate("node => !!node.closest('dialog[open]') && node.matches(':popover-open')")
    page.keyboard.press("Escape")
    expect(more).to_be_hidden()
    expect(page.get_by_role("tooltip")).to_have_count(0)

    palette = page.locator(".rhino-left-palette")
    lines = palette.locator('[data-slot-id=lines]')
    lines.locator(".rhino-left-palette__corner").click()
    line_panel = page.locator('[data-flyout-group=lines]')
    hover(page, line_panel.locator('[data-row="1"][data-column="3"] .rhino-left-palette__action'),
          "两侧直线 | Line _BothSides（规划中）")
    line_panel.get_by_role("button", name="撕离工具栏").click()
    expect(line_panel).to_have_attribute("data-detached", "true")
    hover(page, line_panel.locator('[data-row="1"][data-column="1"] .rhino-left-palette__action'),
          "单一线段 | Line", details=True)
    line_panel.get_by_role("button", name="关闭", exact=True).click()

    palette.locator('[data-slot-id=curve-tools] .rhino-left-palette__corner').click()
    curve_tools = page.locator('[data-flyout-group=curve-tools]')
    curve_tools.locator('[data-row="2"][data-column="1"] .rhino-left-palette__corner').click()
    nested = page.locator('[data-flyout-group=points-edit]')
    hover(page, nested.locator('[data-row="1"][data-column="1"] .rhino-left-palette__action'),
          "开启控制点 | PointsOn")
    nested.get_by_role("button", name="关闭", exact=True).click()
    expect(curve_tools).to_have_count(0)

    main = page.get_by_role("menubar")
    main.get_by_role("menuitem", name="变动(T)").click()
    menu = page.get_by_role("menu", name="变动(T)")
    hover(page, menu.get_by_role("menuitem", name="移动(M)", exact=True), "移动 | Move", details=True)
    page.keyboard.press("Escape")
    expect(menu).to_have_count(0)
    main.get_by_role("menuitem", name="曲线(C)").click()
    page.get_by_role("menuitem", name="自由造型(F)").click()
    controls = page.get_by_role("menuitem", name="控制点曲线（规划中）")
    expect(controls).to_have_attribute("aria-disabled", "true")
    hover(page, controls, "控制点曲线 | Curve（规划中）", details=True)
    assert not errors, errors
    print("PASS Rhino ribbon / native modal / detached planned macro / menu command hints")
