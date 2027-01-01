"""Real app browser proof; use VITE_TOMO_FEEDBACK_URL=https://feedback.example.
All feedback requests are intercepted locally. No live public issue or external feedback.
Usage: python product-feedback.py URL [CHROMIUM]
"""
import sys
import json
from playwright.sync_api import sync_playwright, expect

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=sys.argv[2] if len(sys.argv) > 2 else None,
                                 args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    for profile in ("rhino", "sketchup"):
        page = browser.new_page(viewport={"width": 1600, "height": 940}, locale="zh-CN")
        page.add_init_script(f"localStorage.setItem('tomo3d.viewportInteraction.v1', '{profile}')")
        requests = []
        def intercept(route):
            req = route.request
            headers = {"access-control-allow-origin": "*", "access-control-allow-methods": "POST, OPTIONS",
                       "access-control-allow-headers": "Content-Type"}
            if req.method == "OPTIONS":
                route.fulfill(status=204, headers=headers)
                return
            requests.append(req.post_data_json)
            route.fulfill(status=503 if len(requests) == 1 else 202, headers=headers,
                          content_type="application/json", body=json.dumps({"accepted": len(requests) > 1}))
        page.route("https://feedback.example/feedback", intercept)
        page.goto(sys.argv[1], wait_until="domcontentloaded")
        rail = page.locator(".rhino9-panel-rail__tools" if profile == "rhino" else ".tomo-su-tray")
        button = rail.locator(".tomo-feedback-trigger")
        expect(button).to_be_visible(timeout=90000)
        assert button.evaluate("b => b === b.parentElement.lastElementChild")
        button.click()
        dialog = page.locator("dialog.tomo-feedback-dialog")
        expect(dialog).to_be_visible()
        assert dialog.evaluate("d => d.matches(':modal')")
        dialog.locator("input:not([type=checkbox])").fill("Synthetic UI test")
        dialog.locator("textarea").fill("Synthetic feedback only")
        submit = dialog.locator("button[type=submit]")
        expect(submit).to_be_disabled()
        dialog.locator("input[type=checkbox]").check()
        expect(submit).to_be_enabled()
        submit.click()
        expect(dialog.locator("input:not([type=checkbox])")).to_have_value("Synthetic UI test")
        expect(dialog.locator("textarea")).to_have_value("Synthetic feedback only")
        expect(submit).to_be_enabled(timeout=20000)
        submit.click()
        expect(dialog.locator("input:not([type=checkbox])")).to_have_value("", timeout=20000)
        expect(dialog.locator("textarea")).to_have_value("")
        assert len(requests) == 2 and requests[0] == requests[1]
        assert set(requests[0]) == {"id", "category", "subject", "message", "version", "consent"}
        assert requests[0]["consent"] is True
        page.keyboard.press("Escape")
        expect(dialog).to_have_count(0)
        expect(button).to_be_focused()
        page.close()
        print(f"PASS {profile}: bottom entry, modal, consent gate, retry ID, success, Escape/focus")
    browser.close()
