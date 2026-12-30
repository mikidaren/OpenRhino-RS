#!/usr/bin/env python3
"""Real Chromium software viewport diagnostic, 10,000 fixed native bodies.

Reuse the exact production Workbench + full draw observer and strict native
checkpoint verifier. One initial open and one fresh browser-process cold reopen,
not a Windows hardware or performance SLA. No source/app changes.
"""
import argparse
import os
from pathlib import Path
import platform
import runpy
import subprocess
import sys
import traceback
from playwright.sync_api import sync_playwright


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", type=Path, required=True)
    ap.add_argument("--fixtures", type=Path, required=True)
    ap.add_argument("--native-helper", type=Path, required=True)
    ap.add_argument("--chromium", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    args = ap.parse_args()
    repo = args.repo.resolve()
    fixtures = args.fixtures.resolve()
    native = args.native_helper.resolve()
    chrome = str(args.chromium.resolve())
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    f = runpy.run_path(str(repo / "bench/fixed_architecture_viewport.py"))
    base, Workbench, check, sha, emit = (f[k] for k in ("BASE", "Workbench", "check", "sha", "emit"))
    fixed = f["ROOT"] / "bench"
    raw = out / "viewport-diagnostic.json"
    desktop = repo / "apps/desktop"
    dist = desktop / "dist"
    report = {
        "schema": "tomo.pack12.linux-10k-viewport-diagnostic/1",
        "status": "incomplete",
        "scope": "one real production Chromium SwiftShader open + draw + Save + fresh process cold reopen; no Windows GPU/scan-out/performance SLA",
        "count": 10000,
        "environment": {
            "platform": platform.platform(), "buildHead": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip(),
            "changedTrackedFiles": subprocess.check_output(["git", "diff", "--name-only", "HEAD"], cwd=repo, text=True).splitlines(),
            "nativeHelperSha256": sha(native), "chromiumSha256": sha(Path(chrome)),
            "observerSha256": sha(fixed / "fixed_architecture_viewport_observer.js"),
            "viewport": {**base["VIEWPORT"], "dpr": base["DPR"]},
            "budgetCertified": False, "osCaches": "not cleared; unique browser process for initial and cold open"
        },
        "errors": []
    }

    def save_report():
        emit(raw, report)

    def log(message):
        print(message, flush=True)

    def browser_pids(w):
        session = w.browser.new_browser_cdp_session()
        try:
            p = session.send("SystemInfo.getProcessInfo")["processInfo"]
            browser = [int(v["id"]) for v in p if v["type"] == "browser"]
            check(len(browser) == 1, "cannot establish distinct browser PID")
            return {"browserPid": browser[0], "all": p}
        finally:
            session.detach()

    def measure_load(w, source, fixture):
        result = w.load_exact(source, 10000, fixture["revision"])
        check(result["draw"]["drawnCount"] == 10000 and result["revision"] == fixture["revision"],
              "actual 10,000 body draw receipt or revision mismatch")
        return result

    try:
        subprocess.run(["node", "scripts/build-kernel.mjs", "--verify-dist"], cwd=desktop, check=True)
        for name, pattern in (("wasmSha256", "prism_bg-*.wasm"), ("workerSha256", "kernelSessionV2.worker-*.js")):
            files = list((dist / "assets").glob(pattern))
            check(len(files) == 1, "ambiguous/missing production asset: " + pattern)
            report["environment"][name] = sha(files[0])
        import json
        manifest = json.loads((fixtures / "manifest.json").read_text())
        check(manifest["schema"] == "tomo.fixed-architecture-bench/1", "wrong native fixture manifest")
        fixture = next(x for x in manifest["fixtures"] if x["count"] == 10000)
        source = fixtures / fixture["file"]
        check(source.stat().st_size == fixture["checkpointBytes"] and sha(source) == fixture["checkpointSha256"], "source native fixture changed")
        report["fixture"] = {"checkpointSha256": fixture["checkpointSha256"], "checkpointBytes": fixture["checkpointBytes"],
                             "revision": fixture["revision"], "manifestSha256": sha(fixtures / "manifest.json")}
        save_report()
        with base["BRIDGE"]["server"](dist) as url, sync_playwright() as pw:
            log("creating genuine native Save template via real Workbench")
            template = base["make_template"](pw, url, chrome, out)
            envelope = out / "building-10000.tomo3d.json"
            report["projectEnvelope"] = f["source_envelope"](source, template, fixture["revision"], envelope)
            save_report()
            initial = Workbench(pw, url, chrome)
            try:
                check("swiftshader" in initial.renderer["renderer"].lower(), "not declared Chromium SwiftShader")
                report["initial"] = {"renderer": initial.renderer, "startupMs": initial.startupMs, "pids": browser_pids(initial)}
                report["environment"]["chromiumVersion"] = initial.browser.version
                save_report()
                log("opening actual fixed 10,000-body native fixture")
                report["initial"]["load"] = measure_load(initial, envelope, fixture)
                save_report()
                log("initial full body draw witness: " + str(report["initial"]["load"]["draw"]))
                # No full 180-event orbit benchmark: one short physical RMB
                # gesture only, to prove the real camera responds.
                try:
                    box = initial.canvas.bounding_box()
                    x, y = box["x"] + box["width"] * .50, box["y"] + box["height"] * .48
                    before = initial.page.evaluate("b4.pose()")
                    initial.page.mouse.move(x, y)
                    initial.page.mouse.down(button="right")
                    try:
                        initial.page.mouse.move(x + 45, y + 12, steps=3)
                    finally:
                        initial.page.mouse.up(button="right")
                    after = initial.page.evaluate("b4.pose()")
                    check(before != after, "short actual RMB gesture did not move camera")
                    report["shortCameraGesture"] = {"status": "observed", "before": before, "after": after,
                                                    "inputSteps": 3, "notTimingBenchmark": True}
                except Exception as e:
                    report["shortCameraGesture"] = {"status": "unverified", "error": str(e)}
                save_report()
                saved = out / "actual-save.tomo3d.json"
                log("real Save from 10,000 native bodies")
                report["initial"]["save"] = initial.download_exact(saved)
                check(not initial.errors, "browser page error: " + str(initial.errors))
                save_report()
            finally:
                initial.close()
            log("strict native verification of actual browser Save")
            report["initial"]["save"].update(f["verify_saved"](saved, native, fixture))
            save_report()
            cold = Workbench(pw, url, chrome)
            try:
                check("swiftshader" in cold.renderer["renderer"].lower(), "cold renderer differs from declared SwiftShader")
                cid = browser_pids(cold)
                check(cid["browserPid"] != report["initial"]["pids"]["browserPid"], "cold reopen reused browser process")
                report["cold"] = {"renderer": cold.renderer, "startupMs": cold.startupMs, "pids": cid}
                save_report()
                log("reopening the actual Save in a fresh Chromium process")
                report["cold"]["load"] = measure_load(cold, saved, fixture)
                log("cold full body draw witness: " + str(report["cold"]["load"]["draw"]))
                save_report()
                cold_saved = out / "actual-cold-save.tomo3d.json"
                report["cold"]["save"] = cold.download_exact(cold_saved)
                check(not cold.errors, "cold browser page error: " + str(cold.errors))
                save_report()
            finally:
                cold.close()
            log("strict native verification of cold browser Save")
            report["cold"]["save"].update(f["verify_saved"](cold_saved, native, fixture))
            check(report["cold"]["save"]["archiveSha256"] == report["initial"]["save"]["archiveSha256"],
                  "browser cold Save altered native archived bytes")
            check(report["cold"]["save"]["compactSha256"] == fixture["checkpointSha256"], "cold native checkpoint SHA drift")
            report["status"] = "actual-draw-save-cold-reopen-verified"
            save_report()
            log("verified exact native 10,000 body diagnostic: " + str(raw))
    except Exception as e:
        report["errors"].append(str(e))
        traceback.print_exc()
    finally:
        save_report()
    return 0 if report["status"] == "actual-draw-save-cold-reopen-verified" else 1


if __name__ == "__main__":
    sys.exit(main())
