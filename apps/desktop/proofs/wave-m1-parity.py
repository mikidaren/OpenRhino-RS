"""Compare fresh native M1 registry replies with the production Chromium WASM Worker.
Build apps/desktop first from this same tree; TOMO_CHROMIUM can select Chromium.
"""
import base64
import importlib.util
import json
import os
from pathlib import Path
import subprocess
from playwright.sync_api import sync_playwright

here = Path(__file__).resolve().parent
root = here.parents[2]
spec = importlib.util.spec_from_file_location("worker", here / "wave2-parity.py")
worker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(worker)
dist = here.parent / "dist"
bundles = list((dist / "assets").glob("kernelSessionV2.worker-*.js"))
assert len(bundles) == 1, bundles
result = subprocess.run(["cargo", "test", "--manifest-path", str(root / "crates/tomo-kernel-wasm/Cargo.toml"),
                         "--test", "m1_parity", "--", "--nocapture"], cwd=root, check=True, capture_output=True,
                        text=True, encoding="utf-8")
rows = [json.loads(l.split("M1_WIRE ", 1)[1]) for l in result.stdout.splitlines() if "M1_WIRE " in l]
assert len(rows) >= 35, len(rows)
size = 0
with worker.server(dist) as url, sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv("TOMO_CHROMIUM") or None)
    try:
        rpc = worker.worker_rpc(browser.new_page(), url, bundles[0])
        for i, (input_wire, native) in enumerate(rows):
            worker.strict_bytes(native, rpc(input_wire), f"M1 reply {i}: {json.loads(input_wire)['op']}")
            size += len(native.encode("utf-8"))
        if os.environ.get("TOMO_VERIFY_CAD_READERS") == "1":
            import io
            import ezdxf
            import rhino3dm
            count = 0
            for request, receipt in rows:
                req, reply = json.loads(request), json.loads(receipt)
                if req["op"] != "export_exact" or not reply["ok"]:
                    continue
                data = base64.b64decode(reply["result"]["bytesBase64"], validate=True)
                if req["export"]["format"] == "3dm":
                    file = rhino3dm.File3dm.FromByteArray(data)
                    assert file and len(list(file.Objects)) == 1
                    obj = next(iter(file.Objects))
                    assert isinstance(obj.Geometry, rhino3dm.Point) and obj.Attributes.Name == "pt"
                    p = obj.Geometry.Location
                    assert (p.X, p.Y, p.Z) == (2, 0, 0)
                else:
                    file = ezdxf.read(io.StringIO(data.decode("utf-8")))
                    entities = list(file.modelspace())
                    assert len(entities) == 1 and entities[0].dxftype() == "POINT"
                    assert tuple(entities[0].dxf.location) == (2, 0, 0)
                    audit = file.audit()
                    assert not audit.errors and not audit.fixes, (audit.errors, audit.fixes)
                count += 1
            assert count == 2
            print("Independent point file readback: native .3dm + model-space DXF.")
        print(f"M1: {len(rows)} receipts, {size} UTF-8 bytes identical, Chromium {browser.version}.")
    finally:
        browser.close()
