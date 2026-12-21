"""Compare byte-exact native and production browser Worker receipts for U2.

Run after `npm run build`: python apps/desktop/proofs/u2-session-parity.py.
Requires Python Playwright and Chromium; TOMO_CHROMIUM may name an executable.
"""
import importlib.util
import json
import os
from pathlib import Path
import subprocess

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
DIST = HERE.parent / "dist"
CRATE = ROOT / "crates/tomo-kernel-wasm/Cargo.toml"
spec = importlib.util.spec_from_file_location("existing_worker_harness", HERE / "wave2-parity.py")
worker_harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(worker_harness)


def fixture(marker, test, *target):
    argv = ["cargo", "test", "--locked", "--manifest-path", str(CRATE), *target, test, "--", "--nocapture"]
    logged = subprocess.run(argv, check=True, cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8").stdout
    rows = [json.loads(line.split(marker, 1)[1]) for line in logged.splitlines() if marker in line]
    assert rows, f"No native receipts for {test}"
    return rows


def run():
    corpus = [
        fixture("SURFACE_WIRE ", "interactive_curve_creation_wire_is_read_only_then_atomic", "--test", "surface_feature_wire"),
        fixture("COPY_WIRE ", "translated_copy_batch_has_one_authoritative_edit_and_one_undo", "--lib"),
    ]
    workers = list((DIST / "assets").glob("kernelSessionV2.worker-*.js"))
    assert len(workers) == 1, workers
    with worker_harness.server(DIST) as url, sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("TOMO_CHROMIUM") or None)
        page = browser.new_page()
        rpc = worker_harness.worker_rpc(page, url, workers[0])
        for rows in corpus:
            for i, (request, native) in enumerate(rows):
                wasm = rpc(request)
                worker_harness.strict_bytes(native, wasm, f"{json.loads(request)['op']} receipt {i}")
        print(f"Native/WASM identical: {len(corpus[0])} curve and {len(corpus[1])} translated-copy replies, Chromium {browser.version}.")


if __name__ == "__main__":
    run()
