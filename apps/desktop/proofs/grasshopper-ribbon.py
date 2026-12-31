"""Prove live Grasshopper ribbon classification and insertion on a local TOMO3D build."""
import argparse
import os
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright


def replay(page, url, hosted):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(url)
    if hosted:
        command = page.locator(".command-bar__input")
        command.fill("Grasshopper")
        command.press("Enter")
        expect(page.locator(".pane--viewport canvas").first).to_be_visible(timeout=30000)
    ribbon = page.get_by_test_id("gh-component-ribbon")
    expect(ribbon).to_be_visible(timeout=30000)
    active_panel = ribbon.get_by_role("tabpanel")
    expect(active_panel).to_have_attribute("aria-busy", "false", timeout=30000)
    research = ribbon.get_by_role("tab", name="Research", exact=True)
    research.click()
    groups = active_panel.locator("[data-gh-plugin-id]")
    expected_groups = {
        "mit-una", "ucl-space-syntax", "urban-microclimate", "building-code-egress",
        "structural-karamba", "acoustics-odeon", "urban-15min-city",
        "adaptive-facade-robotics", "crowd-pedsim",
    }
    observed_groups = set(groups.evaluate_all("els=>els.map(el=>el.dataset.ghPluginId)"))
    assert observed_groups == expected_groups, observed_groups

    def kinds():
        return active_panel.locator("[data-gh-node-kind]").evaluate_all(
            "els=>els.map(el=>el.dataset.ghNodeKind)"
        )

    identities = kinds()
    assert len(set(identities)) == len(identities), identities
    assert {"solid.heatmap_grid", "math.axial_analysis", "solid.acoustic_canopy_array",
            "solid.timber_gridshell", "math.una_reach_gravity"}.issubset(identities)
    ordinary = []
    for name in ["Params", "Maths", "Sets", "Vector", "Curve", "Surface", "Solid", "SubD", "Transform", "Physics"]:
        ribbon.get_by_role("tab", name=name, exact=True).click()
        ordinary.extend(kinds())
    assert len(set(ordinary)) == len(ordinary)
    assert not set(ordinary).intersection(identities)
    assert {"solid.box", "curve.line"}.issubset(ordinary)

    physics = ribbon.get_by_role("tab", name="Physics", exact=True)
    physics.focus()
    page.keyboard.press("ArrowRight")
    expect(research).to_be_focused()
    expect(research).to_have_attribute("aria-selected", "true")
    insert = active_panel.locator('[data-gh-node-kind="math.axial_analysis"]')
    node = page.locator('[data-bp-kind="math.axial_analysis"]')
    expect(node).to_have_count(0)
    insert.click()
    expect(node).to_be_visible()
    expect(node).to_have_count(1)
    assert not errors, errors
    print(f"PASS: {len(identities)} research kinds across {len(observed_groups)} groups; "
          f"{len(ordinary)} disjoint ordinary kinds; keyboard navigation and real node insertion", flush=True)


def main():
    args_parser = argparse.ArgumentParser(description=__doc__)
    args_parser.add_argument("url")
    args_parser.add_argument("--component-fixture", action="store_true",
                             help="Use an isolated fixture mounting the actual BlueprintCanvas.")
    args = args_parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
        args_parser.error("Use a loopback URL.")
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(
            executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )
        page = browser.new_page(locale="en-US", viewport={"width": 1600, "height": 1000})
        replay(page, args.url, not args.component_fixture)
        browser.close()


if __name__ == "__main__":
    main()
