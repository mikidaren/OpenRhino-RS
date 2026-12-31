"""With Vite running in apps/desktop, execute the real WebGL2 occlusion witness.
Requires Python Playwright and an installed Chromium/Chrome. No private CAD inputs.
Only the proof measures synchronized GPU timings/readback; production never does.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path

from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("--url", default="http://127.0.0.1:1420/proofs/native-occlusion-gpu.html")
parser.add_argument("--chrome", type=Path, required=True)
parser.add_argument("--out-dir", type=Path, required=True)
args = parser.parse_args()
args.out_dir.mkdir(parents=True, exist_ok=False)
with sync_playwright() as p:
    browser = p.chromium.launch(
        executable_path=str(args.chrome), headless=True,
        args=["--enable-webgl", "--ignore-gpu-blocklist"],
    )
    page = browser.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto(args.url)
    page.wait_for_function("document.querySelector('#result').textContent!=='running'", timeout=180000)
    result = json.loads(page.locator("#result").text_content())
    for index, image in enumerate(page.evaluate("window.proofImages??[]")):
        raw = base64.b64decode(image.split(",", 1)[1])
        path = args.out_dir / f"opaque-{index}.png"
        path.write_bytes(raw)
        print(path.name, hashlib.sha256(raw).hexdigest())
    result["pageErrors"] = errors
    (args.out_dir / "metrics.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result))
    browser.close()
    assert result.get("ok") and not errors, (result.get("error"), errors)
