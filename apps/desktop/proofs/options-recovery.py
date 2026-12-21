#!/usr/bin/env python3
"""Exercise the real Options dialog on a locally served production bundle."""
import argparse
import json

from playwright.sync_api import expect, sync_playwright


KEY = "tomo3d.rhinoOptions.v1"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("url", help="URL of the locally served production dist")
    parser.add_argument("--chromium", help="Optional installed Chromium executable")
    args = parser.parse_args()
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=args.chromium,
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )

        # Simulate an older stored Options file with an incomplete display section.
        context = browser.new_context(viewport={"width": 1400, "height": 900}, locale="en-US")
        page = context.new_page()
        failures = []
        page.on("pageerror", lambda error: failures.append(str(error)))
        page.add_init_script(
            f"""if (!sessionStorage.getItem('proof-seeded')) {{
              sessionStorage.setItem('proof-seeded', '1');
              localStorage.setItem({json.dumps(KEY)}, JSON.stringify({{
                displayOverrides: null, displayPrecision: 2, grid: {{ count: 75 }}
              }}));
            }}"""
        )
        page.goto(args.url, wait_until="domcontentloaded")
        canvas = page.locator(".viewport3d canvas").first
        expect(canvas).to_be_visible(timeout=20_000)
        page.get_by_role("menuitem", name="Tools", exact=True).click()
        page.get_by_role("menuitem", name="Options…", exact=False).last.click()
        dialog = page.get_by_role("dialog", name="Rhino Options")
        expect(dialog).to_be_visible()
        expect(dialog.get_by_role("combobox", name="Display precision")).to_have_value("2")
        saved = page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", KEY)
        assert saved["grid"]["count"] == 75 and isinstance(saved["displayOverrides"], dict)

        # Import while the real Options component is mounted. Previously this
        # combination threw during render and removed the whole workbench.
        dialog.locator('input[type=file]').first.set_input_files({
            "name": "old-tomo3d-options.json",
            "mimeType": "application/json",
            "buffer": b'{"displayPrecision":3,"customAliases":null,"displayOverrides":null}',
        })
        expect(dialog.get_by_role("combobox", name="Display precision")).to_have_value("3")
        expect(dialog.get_by_role("status")).to_contain_text("old-tomo3d-options.json")
        dialog.get_by_role("button", name="Close options").click()
        expect(dialog).not_to_be_visible()
        expect(canvas).to_be_visible()
        page.reload(wait_until="domcontentloaded")
        expect(canvas).to_be_visible(timeout=20_000)
        command = page.locator(".command-bar__input")
        command.fill("Options")
        command.press("Enter")
        expect(dialog.get_by_role("combobox", name="Display precision")).to_have_value("3")
        assert not failures, failures
        context.close()
        browser.close()
        print("PASS: legacy saved Options and malformed Options import preserve the viewport and valid settings")


if __name__ == "__main__":
    main()
