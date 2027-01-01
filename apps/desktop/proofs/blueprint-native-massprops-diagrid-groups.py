#!/usr/bin/env python3
"""Real browser: wire typed Diagrid member lists to read-only quantity nodes."""
import argparse
import json
import math
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).parent
Workbench = runpy.run_path(str(HERE / "blueprint-native-massprops-driven-box.py"))["Work"]


def check_quantity(quantity):
    method = quantity["method"]
    if method == "certified_interval":
        low, high = quantity["lower"], quantity["upper"]
    else:
        assert method in ("analytic_numeric", "numeric_integral"), quantity
        low = high = quantity["value"]
    assert 0 < low <= high and math.isfinite(high), quantity
    return low, high


def read(work):
    result = work.build(0, [])
    rows = {report["node"]: report["rows"] for report in result["exactBlueprint"]["massPropertiesReports"]}
    assert set(rows) == {"steel", "glazing"}
    assert len(rows["steel"]) == 36 and len(rows["glazing"]) == 14
    for kind, density in [("steel", 2400), ("glazing", 2500)]:
        capsule = work.node(kind).locator('[data-bp-mass-report="ready"]')
        expect(capsule).to_be_visible()
        assert f"#{len(rows[kind])}" in capsule.get_attribute("title")
        for row in rows[kind]:
            assert row["densityKgM3"] == density, row
            if kind == "steel":
                check_quantity(row["areaM2"])
                v0, v1 = check_quantity(row["volumeM3"])
                m0, m1 = check_quantity(row["massKg"])
                assert math.isclose(m0, density * v0, rel_tol=1e-12), row
                assert math.isclose(m1, density * v1, rel_tol=1e-12), row
            else:
                # Native polygon-trimmed curved panes have no area certificate.
                assert row["areaM2"]["method"] == "unavailable", row
                assert row["centroidM"] is None, row
                assert row["volumeM3"]["method"] == "not_applicable", row
                assert row["massKg"]["method"] == "not_applicable", row
    work.no_mutation()
    return rows


def main(browser, url, out):
    authored = json.loads((HERE / "fixtures/native-massprops-diagrid-groups.orbp").read_text())
    work = Workbench(browser, url, {**authored, "wires": []}, True, out)
    for wire in authored["wires"]:
        work.wire(wire["from_node"], wire["from_pin"], wire["to_node"], wire["to_pin"])
    rows = read(work)
    saved = work.graph_archive()
    work.preview_only_save()
    work.page.screenshot(path=str(out / "native-diagrid-quantity-preview.png"))
    work.page.close()
    cold = Workbench(browser, url, saved, True, out)
    assert read(cold) == rows
    (out / "native-diagrid-member-quantities.json").write_text(json.dumps(rows))
    print(json.dumps({"actual_pointer_wires": len(work.wires), "steel_members": 36, "glass_members": 14,
                      "implicit_cad_writes": 0, "cold_graph_quantities_equal": True}), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--evidence", required=True)
    parser.add_argument("--chromium", default=os.getenv("CHROMIUM_PATH", "/tmp/chromium"))
    args = parser.parse_args()
    assert urlsplit(args.url).hostname in ["127.0.0.1", "localhost", "::1"]
    out = Path(args.evidence)
    out.mkdir(parents=True, exist_ok=True)
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        b = pw.chromium.launch(executable_path=args.chromium, headless=True,
            args=["--no-sandbox", "--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        try:
            main(b, args.url, out)
        finally:
            b.close()
