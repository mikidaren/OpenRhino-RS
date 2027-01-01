"""Actual WebGL proof for the viewport's five light emitters. Run against Vite."""
import json, os, sys
from playwright.sync_api import sync_playwright
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page()
    errors=[]
    page.on("pageerror",lambda error:errors.append(str(error)))
    page.goto(sys.argv[1].rstrip("/")+"/proofs/scene-light-pixels.html")
    result=page.wait_for_function("window.sceneLightPixelResults",timeout=30000).json_value()
    assert len(result)==5 and all(x["changed"]>100 and x["brighter"]>100 for x in result),result
    assert not errors,errors
    print(json.dumps(result))
    browser.close()
