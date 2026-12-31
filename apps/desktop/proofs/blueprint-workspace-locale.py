"""Exercise localised Blueprint controls in a real Chromium workbench."""
import os
import sys
from playwright.sync_api import expect, sync_playwright

def run(browser, url, zh):
    page = browser.new_page(locale="zh-CN" if zh else "en-US", viewport={"width": 1540, "height": 1000})
    pick = lambda cn, en: cn if zh else en
    page.on("pageerror",lambda error: print("PAGE ERROR",str(error),flush=True))
    page.goto(url, wait_until="domcontentloaded")
    command = page.locator(".command-bar__input")
    command.fill("Grasshopper", timeout=60000); command.press("Enter")
    root = page.locator(".bp-root")
    ribbon = page.get_by_test_id("gh-component-ribbon")
    expect(ribbon.get_by_role("tabpanel")).to_have_attribute("aria-busy", "false", timeout=90000)
    tool = root.locator(".bp-toolbar")
    auto = tool.get_by_role("switch", name=pick("自动求值", "Auto-Eval"), exact=True)
    expect(auto).to_have_attribute("title", pick("修改参数后自动重新求值", "Re-evaluate automatically when parameters change"))
    original = auto.get_attribute("aria-checked")
    for cn, en in [("导入 .gh/.ghx","Import .gh/.ghx"),("导出 .ghx","Export .ghx"),("缩略图","Minimap"),("全图缩放","Fit View")]:
        expect(tool.get_by_role("button", name=pick(cn,en), exact=True)).to_be_visible()
    ribbon.get_by_role("tab",name=pick("实体","Solid"),exact=True).click()
    box = ribbon.locator('[data-gh-node-kind="solid.box"]')
    expect(box).to_be_visible()
    box.click()
    print("Inserted Box via ribbon",pick("zh-CN","en-US"),flush=True)
    node = root.locator('[data-bp-kind="solid.box"]').last
    expect(node).to_be_visible(timeout=30000)
    node.locator("input[aria-label='"+pick("宽度","Width")+"']").fill("2")
    node.locator("input[aria-label='"+pick("宽度","Width")+"']").press("Enter")
    auto.click(); expect(auto).to_have_attribute("aria-checked", "false" if original == "true" else "true")
    auto.click(); expect(auto).to_have_attribute("aria-checked", original)
    node.locator(".bp-node__title").click()
    tool.get_by_title(pick("排列与分组操作","Arrange actions"),exact=True).click()
    menu = root.get_by_role("menu")
    expect(menu.get_by_role("menuitem",name=pick("左对齐","Align Left"))).to_be_visible()
    menu.get_by_role("menuitem",name=pick("注释框","Comment Box")).click()
    expect(root.locator(".bp-overlay__stats")).to_contain_text(pick("1 个注释框","1 comment box(es)"))
    expect(root.locator(".bp-overlay__dim")).to_contain_text(pick("单击连线：断开","Click wire: cut"))
    tool.get_by_role("button",name=pick("全图缩放","Fit View"),exact=True).click()
    command.fill("Build");command.press("Enter")
    expect(page.locator(".diagnostics-bar")).to_contain_text(pick("诊断与耗时","Diagnostics / Timings"))
    expect(page.locator(".diagnostics-bar")).to_contain_text(pick("✓ 无诊断","✓ Clean"),timeout=90000)
    print("PASS",pick("zh-CN","en-US"),"toolbar/auto-eval/arrange/comment count/width input/fit/diagnostics",flush=True)
    page.close()

if __name__ == "__main__":
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=os.environ.get("CHROMIUM_EXECUTABLE","/tmp/chromium"),headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--enable-unsafe-swiftshader","--use-gl=angle","--use-angle=swiftshader"])
        for zh in [True,False]: run(browser,sys.argv[1],zh)
        browser.close()
