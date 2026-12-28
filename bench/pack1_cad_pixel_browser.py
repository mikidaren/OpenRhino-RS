#!/usr/bin/env python3
"""Run the real WebGL pixel parity probe on a loopback Vite dev workbench.

Example (from repo root with the candidate Vite dev server running):
  CHROMIUM_PATH=/path/to/chromium python bench/pack1_cad_pixel_browser.py http://127.0.0.1:1420
The temporary HTML is not part of the production Vite output.
"""
import json
import os
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

base = Path(__file__).resolve().parent
url = sys.argv[1].rstrip('/')
assert urlsplit(url).hostname in {'localhost','127.0.0.1','::1'}, 'Use loopback Vite dev workbench'
probe = base.parent / 'apps/desktop/__pack1_pixel_probe.html'
# Exclusive creation protects any existing file.
with probe.open('x') as out:
    out.write((base/'pack1_cad_pixel_probe.html').read_text())
try:
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv('CHROMIUM_PATH'), args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        try:
            page = browser.new_page()
            page.goto(url+'/'+probe.name, wait_until='domcontentloaded')
            page.wait_for_function("document.querySelector('#result')?.textContent !== 'waiting'", timeout=120000)
            rows = json.loads(page.locator('#result').text_content())
            print(json.dumps(rows, indent=2))
            assert len(rows) == 9 and all(row['used'] and row['pixels']==0 and row['max']==0 and row['calls']<row['baseline'] for row in rows)
        finally:
            browser.close()
finally:
    probe.unlink()
