"""Run with Vite and CHROMIUM_PATH: python proofs/rhino-command-tooltip.py
http://127.0.0.1:1420/proofs/fixtures/rhino-command-tooltip.html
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

def move_to(page, el):
    box = el.bounding_box()
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    page.mouse.move(x, y)
    return x,y

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"))
    for zh, scale, dpr in ((False,1,1), (True,1.35,1), (True,1.5,2)):
        page = browser.new_page(viewport={"width":930, "height":620}, device_scale_factor=dpr)
        page.clock.install()
        page.goto(f"{args.url}?scale={scale}" + ("&zh" if zh else ""))
        anchor = page.locator("#anchor")
        tip = page.get_by_role("tooltip")
        expect(anchor).to_be_visible()
        page.clock.pause_at(page.evaluate("Date.now()") + 75)
        x,y = move_to(page, anchor)
        expect(tip).to_have_text("内插点曲线 | InterpCrv" if zh else "InterpCrv")
        expect(tip).to_have_attribute("data-stage", "label")
        assert anchor.get_attribute("title") is None
        assert anchor.get_attribute("aria-describedby").split()[0] == "existing-description"
        page.clock.run_for(650)
        page.mouse.move(x + 1, y)
        page.clock.run_for(999)
        expect(tip).to_have_attribute("data-stage", "label")
        page.clock.run_for(1)
        expect(tip).to_have_attribute("data-stage", "detail")
        expect(tip.locator("dt").first).to_have_text("定义" if zh else "Definition")
        expect(tip.locator("ol li")).to_have_count(2)
        expect(tip.get_by_text("IC", exact=True)).to_have_count(1)
        move_to(page, tip)
        page.clock.run_for(150)
        expect(tip).to_have_attribute("data-stage", "detail")
        page.mouse.move(800, 500)
        page.clock.run_for(149)
        expect(tip).to_be_visible()
        page.clock.run_for(1)
        expect(tip).to_have_count(0)
        assert anchor.get_attribute("aria-describedby") == "existing-description"
        expect(page.locator("#count")).to_have_text("0")
        move_to(page, anchor)
        move_to(page, page.locator("#planned"))
        expect(tip).to_have_count(1)
        expect(tip).to_have_text("斑马纹 | Zebra（规划中）" if zh else "Zebra (Planned)")
        page.clock.run_for(1000)
        expect(tip).to_contain_text("● 规划中" if zh else "● Planned")
        expect(tip.locator("ol")).to_have_count(0)
        page.mouse.move(800,500)
        page.clock.run_for(150)
        page.keyboard.press("Tab")
        expect(anchor).to_be_focused()
        expect(tip).to_be_visible()
        page.keyboard.press("Escape")
        expect(tip).to_have_count(0)
        expect(anchor).to_be_focused()
        page.keyboard.press("Enter")
        expect(page.locator("#count")).to_have_text("1")
        page.locator("#open").click()
        modal = page.get_by_role("dialog")
        modal_anchor = page.locator("#modal-anchor")
        move_to(page, modal_anchor)
        expect(modal.locator('[role="tooltip"]')).to_have_count(1)
        expect(tip).to_be_visible()
        result = tip.evaluate("""el => {
          const r = el.getBoundingClientRect();
          const a = document.getElementById("modal-anchor").getBoundingClientRect();
          return {rect:[r.left,r.top], expected:[a.left,a.bottom+6],
            hit:document.elementFromPoint(r.left + 8, r.top + 5)?.closest('[role="tooltip"]') === el};
        }""")
        assert all(abs(a-b)<1 for a,b in zip(result["rect"], result["expected"])) and result["hit"], result
        page.keyboard.press("Escape")
        expect(tip).to_have_count(0)
        expect(modal).to_have_count(0)
        print(f"Tooltip pointer/keyboard/dialog proof passed: {'zh' if zh else 'en'} {scale} DPR {dpr}", flush=True)
        page.close()
    browser.close()
