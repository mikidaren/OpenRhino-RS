"""Physical exact-selection/cold-open witness; Chromium + Rust WASM, not Tauri IPC.
Serve a production build locally. Pass its URL and an empty disposable evidence directory.
The authoring session creates a public synthetic box; a separate browser context opens
the actual saved bytes. No app state, geometry, pick IDs or kernel replies are injected.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
OBSERVE = runpy.run_path(str(HERE / "exact-interactions.py"))["OBSERVE"]
ISSUE = runpy.run_path(str(HERE / "rhino-shortcut-routing.py"))["issue"]
SCREEN = (HERE / "wave2-pick-point.js").read_text(encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("out", type=Path)
    parser.add_argument("--baseline", action="store_true", help="baseline only: skip the not-yet-implemented SelectionContext command")
    args = parser.parse_args()
    parsed = urlsplit(args.url)
    if parsed.scheme != "http" or parsed.hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("use an isolated loopback server")
    args.out.mkdir(parents=True, exist_ok=True)
    if any(args.out.iterdir()):
        parser.error("evidence directory must be empty")
    expect.set_options(timeout=10000)
    errors = []
    events = []
    report = {"entry": "Chromium / real WASM", "input": "synthetic public box", "picks": events}
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
                                     args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        report["browser"] = browser.version

        def start():
            ctx = browser.new_context(viewport={"width": 1500, "height": 920}, locale="en-US", accept_downloads=True)
            ctx.route(re.compile(r"^https?://(?!"+re.escape(parsed.netloc)+r"(?:/|$))"), lambda r: r.abort())
            ctx.add_init_script(OBSERVE)
            p = ctx.new_page()
            p.set_default_timeout(35000)
            p.on("pageerror", lambda e: errors.append(str(e)))
            def dialog(d):
                if d.type == "confirm" and re.search(r"blank project|新建空白工程", d.message, re.I):
                    d.accept()
                else:
                    errors.append("unexpected dialog: "+d.message)
                    d.dismiss()
            p.on("dialog", dialog)
            p.goto(args.url, wait_until="domcontentloaded")
            p.locator(".command-bar__input").wait_for()
            return ctx, p

        def wait(js, arg=None):
            return page.wait_for_function(js, arg=arg).json_value()

        def save():
            with page.expect_download() as dl:
                ISSUE(page, "Save File=L1-public-box.tomo3d.json")
            return Path(dl.value.path()).read_bytes()

        ctx, page = start()
        try:
            ISSUE(page, "Box Width=12m Depth=9m Height=6m")
            ack = wait("()=>proof.calls.find(c=>c.request.command?.type==='box'&&c.reply.ok)")
            body = ack["request"]["command"]["id"]
            authored_doc = ack["reply"]["documentId"]
            wait("()=>!!proof.geom()")
            data = save()
            doc = json.loads(data)
            assert doc["schemaVersion"] == "tomo3d.project.kernel-session/2"
            assert doc["kernelRevision"] == ack["reply"]["revision"] == 1
            fixture = args.out / "public-box.tomo3d.json"
            fixture.write_bytes(data)
            original = hashlib.sha256(data).hexdigest()
            report.update(source_sha256=original, body=body, authored_doc=authored_doc)
            ctx.close()
            ctx, page = start()
            page.get_by_label("Open TOMO3D project").set_input_files(str(fixture))
            loaded = wait("id=>proof.calls.findLast(c=>c.request.op==='read'&&c.reply.ok&&c.reply.result?.views?.some(v=>v.entityId===id))", body)
            live = loaded["reply"]["documentId"]
            rev = loaded["reply"]["revision"]
            view = next(x["display"] for x in loaded["reply"]["result"]["views"] if x["entityId"] == body)
            assert rev == 1
            # A saved project ID may be reused. Every comparison below is scoped to
            # this new page's verified session receipt, not the previous tab's state.
            report.update(reopened_doc=live, revision=rev)
            dock = page.locator(".right-rail")
            if dock.is_visible():
                dock.get_by_role("button", name=re.compile("Open Properties|打开属性|开启属性", re.I)).click()
            wait("()=>!!proof.geom()")
            card = page.get_by_test_id("exact-v2-selection-card")
            start_calls = page.evaluate("proof.calls.length")

            def inspect(document, revision, kind=None, target=None):
                if args.baseline:
                    return
                ISSUE(page, "SelectionContext")
                log = page.locator(".command-bar__log-text").last
                expect(log).to_contain_text("native live selection unavailable")
                message = log.inner_text()
                prefix, visible = message.split("; viewport picks ", 1)
                scope = json.loads(prefix.removeprefix("SelectionContext: "))
                assert scope["documentId"] == document and scope["revision"] == revision, scope
                assert scope["runtime"] == "web" and "nativeScope" not in scope
                assert (scope["undoDepth"], scope["redoDepth"]) == (1,0), scope
                epoch = scope["viewportSelectionGeneration"]
                history = report.setdefault("inspected", [])
                if history and history[-1]["documentId"] == document:
                    assert epoch >= history[-1]["viewportSelectionGeneration"], (epoch, history[-1])
                if kind:
                    count, ids = visible.removesuffix("; native live selection unavailable.").split(": ",1)
                    rows = json.loads(ids)
                    assert count == "1" and len(rows) == 1, rows
                    row = rows[0]
                    assert row["kind"] == kind and row["entityId"] == body, row
                    assert row.get("topologyId") == target, row
                else:
                    assert visible.startswith("0: no verified root or subtopology picks;"), visible
                    rows = []
                history.append({**scope, "viewportPicks":rows})
                page.locator(".viewport3d canvas").first.focus()

            def physical(kind, ids):
                for target in dict.fromkeys(ids):
                    point = page.evaluate(SCREEN, [live, body, kind, target])
                    if point is None:
                        continue
                    if kind != "body":
                        page.keyboard.down("Control")
                        page.keyboard.down("Shift")
                    try:
                        page.mouse.click(*point)
                    finally:
                        if kind != "body":
                            page.keyboard.up("Shift")
                            page.keyboard.up("Control")
                    expect(card.locator("code").first).to_have_text(body)
                    if kind != "body":
                        expect(card.locator("code").nth(1)).to_have_text(str(target))
                    inspect(live, rev, kind, target)
                    events.append({"kind":kind, "body":body, "topology":target, "document":live, "revision":rev})
                    page.screenshot(path=str(args.out / f"selected-{kind}-r{rev}.png"))
                    return
                raise AssertionError(f"no visible native {kind} ID")

            physical("body", [None])
            page.keyboard.press("Escape")
            physical("face", view["triangleFaceIds"])
            page.keyboard.press("Escape")
            physical("edge", view["edgeSegmentIds"])
            assert not page.evaluate("n=>proof.calls.slice(n).some(c=>c.request.op==='execute')", start_calls)
            assert json.loads(save())["kernelCheckpoint"] == doc["kernelCheckpoint"]
            # Revisions bind picks even when Redo restores the very same object ID.
            canvas = page.locator(".viewport3d canvas").first
            canvas.focus()
            page.keyboard.press("Control+z")
            undone = wait("d=>proof.calls.findLast(c=>c.request.command?.type==='undo'&&c.reply.documentId===d&&c.reply.ok)",live)
            assert undone["reply"]["revision"] == rev+1
            wait("()=>!proof.geom()")
            expect(card).to_have_count(0)
            canvas.focus()
            page.keyboard.press("Control+y")
            redone = wait("d=>proof.calls.findLast(c=>c.request.command?.type==='redo'&&c.reply.documentId===d&&c.reply.ok)",live)
            assert redone["reply"]["revision"] == rev+2
            rev = redone["reply"]["revision"]
            wait("([v,d,id])=>proof.committedRead(v,d)?.views?.some(row=>row.entityId===id)",[rev,live,body])
            wait("()=>!!proof.geom()")
            expect(card).to_have_count(0)
            canvas.focus()
            page.keyboard.press("Delete")
            assert json.loads(save())["kernelRevision"] == rev
            inspect(live, rev)
            report["history"] = {"undo_revision":rev-1, "redo_revision":rev, "same_body_id":body,
                                 "no_inherited_delete_after_redo":True}
            physical("body", [None])
            ISSUE(page, "New")
            wait("()=>!proof.geom()")
            expect(card).to_have_count(0)
            ISSUE(page, "Box Width=3m Depth=2m Height=1m")
            next_ack = wait("()=>proof.calls.findLast(c=>c.request.command?.type==='box'&&c.reply.ok)")
            new_doc = next_ack["reply"]["documentId"]
            assert new_doc != live and next_ack["request"]["command"]["id"] != body
            assert next_ack["reply"]["revision"] == 1
            expect(card).to_have_count(0)
            wait("()=>!!proof.geom()")
            page.locator(".viewport3d canvas").first.focus()
            page.keyboard.press("Delete")
            assert json.loads(save())["kernelRevision"] == 1
            inspect(new_doc, 1)
            assert not errors, errors
            assert hashlib.sha256(fixture.read_bytes()).hexdigest() == original
            report.update(switched_document=new_doc, checkpoint_unchanged_after_picks=True,
                          no_inherited_delete=True, saved_fixture_unchanged=True)
            print(json.dumps(report))
            (args.out / "receipts.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
        except Exception:
            page.screenshot(path=str(args.out / "failure.png"))
            print("actual log:",page.locator(".command-bar__log-text").all_text_contents()[-8:])
            print("actual card:",page.get_by_test_id("exact-v2-selection-card").all_text_contents())
            raise
        finally:
            ctx.close()
            browser.close()


if __name__ == "__main__":
    main()
