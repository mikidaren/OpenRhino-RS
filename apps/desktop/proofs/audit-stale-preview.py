"""Chromium N5 witness on a production TOMO3D build served over loopback.

CHROMIUM_PATH=/usr/bin/chromium python proofs/audit-stale-preview.py http://127.0.0.1:4173/
"""
import argparse
import json
import os
from pathlib import Path
import re
import runpy
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    args = parser.parse_args()
    url = urlsplit(args.url)
    if url.hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("Use a loopback URL.")
    observe = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
    expect.set_options(timeout=45000)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        ctx = browser.new_context(viewport={"width":1400,"height":900},locale="en-US",accept_downloads=True)
        ctx.route(re.compile(r"^https?://(?!"+re.escape(url.netloc)+r"(?:/|$))"),lambda route:route.abort())
        ctx.add_init_script(observe + """
        const tracedSend=Worker.prototype.postMessage;
        proof.writes=[];
        Worker.prototype.postMessage=function(msg,...args){
          try{
            const req=JSON.parse(msg?.input);
            if(req.protocolVersion===2&&req.op==='execute')proof.writes.push(req);
          }catch{}
          return tracedSend.call(this,msg,...args);
        };
        """)
        page = ctx.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(args.url, wait_until="domcontentloaded")
        cmd = page.locator(".command-bar__input")
        cmd.wait_for()

        def enter(text):
            cmd.focus()
            if cmd.evaluate("el=>el.readOnly"):
                cmd.evaluate("""(el,text)=>{
                  el.select();const payload=new DataTransfer();payload.setData('text/plain',text);
                  el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:payload,bubbles:true,cancelable:true}));
                }""",text)
                expect(cmd).to_have_value(text)
            else:
                cmd.fill(text)
            cmd.press("Enter")

        enter("Box Width=12m Depth=9m Height=6m")
        page.wait_for_function("()=>proof.calls.some(c=>c.request.command?.type==='box'&&c.reply.ok&&c.reply.revision===1)")
        page.wait_for_function("()=>!!proof.geom()")
        rail = page.locator(".right-rail")
        if rail.is_visible():
            rail.get_by_role("button",name=re.compile(r"Open Properties|打开属性|开启属性",re.I)).click()
        expect(page.locator(".right-dock")).to_be_visible()
        page.evaluate("new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
        page.mouse.click(*page.evaluate("proof.geom().hit"))
        card = page.get_by_test_id("exact-v2-selection-card")
        expect(card).to_be_visible()
        enter("OffsetSolid Distance=1m")
        panel = page.get_by_role("group",name="Exact solid preview")
        apply = panel.get_by_role("button",name="Apply",exact=True)
        expect(panel.get_by_role("status")).to_have_text("OffsetSolid: preview ready")
        expect(apply).to_be_enabled()

        x0,y0,x1,y1 = page.evaluate("proof.geom().rect")
        page.mouse.move(x0-9,y0-9)
        page.keyboard.down("Control")
        page.mouse.down()
        try:
            page.mouse.move(x1+9,y1+9,steps=10)
        finally:
            page.mouse.up()
            page.keyboard.up("Control")
        expect(card).to_have_count(0)
        if apply.is_visible():
            apply.click()
        expect(panel).to_have_count(0)
        page.wait_for_function("()=>proof.calls.some(c=>c.request.command?.type==='cancel_preview'&&c.reply.ok)")
        assert not page.evaluate("proof.writes.some(c=>c.command?.type==='commit_preview')")
        with page.expect_download() as download:
            enter("Save File=stale-preview.tomo3d.json")
        with open(download.value.path(),encoding="utf-8") as archive:
            assert json.load(archive)["kernelRevision"]==1
        assert not errors, errors
        print(f"PASS Chromium {browser.version}: N5 Ctrl-window subtract revoked the painted exact preview; "
            "native cancellation, no commit request, and saved revision 1 verified")
        ctx.close()
        browser.close()


if __name__ == "__main__":
    main()
