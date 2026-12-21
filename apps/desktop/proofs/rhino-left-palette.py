#!/usr/bin/env python3
"""Exercise the real integrated U3 toolbar at a locally served production URL."""
import argparse
import json
from pathlib import Path
import re
import runpy
from playwright.sync_api import sync_playwright, expect

GROUPS=(
    "lines","curves","circle","ellipse","arc","rectangle","polygon",
    "curve-tools","points-edit","surface-creation","surface-tools",
    "solid-creation","solid-tools","subd-creation",
)
COUNTS=(17,17,10,7,7,5,7,43,14,26,44,17,33,21)
COLS=(5,5,5,4,4,3,4,8,5,6,8,5,7,6)

def oracle(path):
    doc=Path(path).read_text()
    rows={}
    active=None
    for line in doc.splitlines():
        section=re.match(r"^### B\.(\d+) ", line)
        if section:
            active=GROUPS[int(section[1])-1]
        elif line.startswith("## "):
            active=None
        if not active: continue
        spot=re.match(r"^\| `\((\d+),(\d+)\)` \| ([^|]+) \| ",line)
        if spot:
            rows.setdefault(active,[]).append((int(spot[1]),int(spot[2]),spot[3].strip()))
    assert [len(rows[g]) for g in GROUPS]==list(COUNTS), rows
    return rows

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium",required=True)
    parser.add_argument("--repo",required=True)
    parser.add_argument("--viewport",default="1600x1000")
    parser.add_argument("--out",default="/tmp/tomo-u3-left-browser-evidence")
    args=parser.parse_args()
    repo=Path(args.repo)
    out=Path(args.out); out.mkdir(parents=True,exist_ok=True)
    proof=runpy.run_path(str(repo/"apps/desktop/proofs/exact-interactions.py"))["OBSERVE"]
    rows=oracle(repo/"docs/prd/RHINO9-MENUS-AND-TOOLBARS-CATALOG.md")
    width,height=map(int,args.viewport.split("x"))
    evidence={}
    with sync_playwright() as p:
        browser=p.chromium.launch(executable_path=args.chromium,headless=True,
            args=["--use-angle=swiftshader","--enable-unsafe-swiftshader","--disable-dev-shm-usage"])
        ctx=browser.new_context(viewport={"width":width,"height":height},locale="en-US")
        ctx.add_init_script(proof)
        # Use a fixed language and scale in this scratch browser only.
        ctx.add_init_script("""localStorage.setItem('tomo3d.rhinoOptions.v1',
          JSON.stringify({appearance:{language:"en",uiScale:1.35}}));""")
        page=ctx.new_page(); page.set_default_timeout(12_000)
        errors=[]; page.on("pageerror",lambda e:errors.append(str(e)))
        page.goto(args.url,wait_until="domcontentloaded")
        nav=page.locator(".rhino-left-palette")
        expect(nav).to_be_visible(timeout=45_000)
        expect(nav.locator("[data-slot-id]")).to_have_count(14)
        assert nav.locator("[data-slot-id]").evaluate_all("els=>els.map(e=>e.dataset.slotId)")==list(GROUPS)
        log=page.locator(".command-bar__log-text")
        cmdlog=page.locator(".command-bar__log-line.is-command")
        info=page.locator(".command-bar__log-line.is-info")
        canvas=page.locator(".viewport3d canvas").first
        expect(canvas).to_be_visible(timeout=45_000)
        def slot(name):
            return nav.locator(f'[data-slot-id="{name}"]')
        def corner(name):
            return slot(name).locator("button.rhino-left-palette__corner")
        def panel(name):
            return page.locator(f'[data-flyout-group="{name}"]')
        def close(name):
            panel(name).locator("header button").last.click()
            expect(panel(name)).to_have_count(0)
        visited=[]
        try:
            for name, count, cols in zip(GROUPS, COUNTS, COLS):
                corner(name).click()
                flyout=panel(name)
                expect(flyout).to_be_visible()
                expect(flyout).to_have_attribute("data-columns",str(cols))
                tiles=flyout.locator("[data-item-id]")
                expect(tiles).to_have_count(count)
                rendered=tiles.evaluate_all("""es => es.map(e=>{
                  const s=getComputedStyle(e), r=e.getBoundingClientRect();
                  return {id:e.dataset.itemId,row:+e.dataset.row,col:+e.dataset.column,
                    gridRow:+s.gridRowStart,gridCol:+s.gridColumnStart,width:r.width,height:r.height};
                })""")
                coords=[(x["row"],x["col"]) for x in rendered]
                assert coords==[(r,c) for r,c,_ in rows[name]], (name,coords)
                assert len({x["id"] for x in rendered})==count
                assert all((x["row"],x["col"])==(x["gridRow"],x["gridCol"]) for x in rendered)
                measured=flyout.locator('[role=toolbar]').evaluate(r"""el=>
                  getComputedStyle(el).gridTemplateColumns.trim().split(/\s+/).length""")
                assert cols==measured, (name,cols,measured)
                assert all(abs(x["width"]-34)<1.75 and abs(x["height"]-34)<1.75 for x in rendered), (name,rendered[:2])
                visited.append({"group":name,"slots":count,"cols":cols,"slotPx":[rendered[0]["width"],rendered[0]["height"]]})
                close(name)
            evidence["catalog"]=visited
            print("PASS: all 14 flyouts; 268 unique positions and rendered grid widths",flush=True)

            # Real keyboard-triggered popup moving focus and Escape restoring it.
            invoker=corner("lines")
            invoker.focus(); page.keyboard.press("Enter")
            expect(panel("lines")).to_be_visible()
            assert panel("lines").evaluate("el=>el.contains(document.activeElement)"), page.evaluate("document.activeElement?.outerHTML")
            page.keyboard.press("Escape")
            expect(panel("lines")).to_have_count(0)
            expect(invoker).to_be_focused()
            evidence["keyboard"]="Enter opened/focused panel; Escape restored invoker"
            print("PASS: keyboard open/focus/Escape",flush=True)

            # Disabled-primary physical press has its own flyout behavior.
            primary=slot("ellipse").locator("button.rhino-sidebar-btn")
            expect(primary).to_have_attribute("aria-disabled","true")
            r=primary.bounding_box(); assert r
            prev=cmdlog.all_text_contents()
            page.mouse.move(r["x"]+8,r["y"]+8); page.mouse.down()
            page.wait_for_timeout(425); page.mouse.up()
            expect(panel("ellipse")).to_be_visible()
            assert cmdlog.all_text_contents()==prev, "long press dispatched a command"
            title=panel("ellipse").locator("header")
            r=title.bounding_box(); assert r
            before=panel("ellipse").bounding_box()
            x,y=r["x"]+18,r["y"]+r["height"]/2
            page.mouse.move(x,y); page.mouse.down(); page.mouse.move(x+97,y+56,steps=8); page.mouse.up()
            expect(panel("ellipse")).to_have_attribute("data-detached","true")
            after=panel("ellipse").bounding_box(); assert before and after
            assert after["x"]>before["x"]+70 and after["y"]>before["y"]+35, (before,after)
            corner("curves").click(); expect(panel("curves")).to_be_visible(); expect(panel("ellipse")).to_be_visible()
            close("curves")
            # Use the canvas, not a browser corner which may contain a status aid.
            empty_canvas=page.locator(".viewport3d canvas").first
            bounds=empty_canvas.bounding_box()
            assert bounds
            empty_canvas.click(position={"x":bounds["width"]*0.7,"y":bounds["height"]*0.68})
            expect(panel("ellipse")).to_be_visible()
            evidence["drag"]={"before":before,"after":after}
            print("PASS: disabled primary long press, drag-detach, independent second flyout",flush=True)
            close("ellipse")

            corner("curve-tools").click()
            nested=panel("curve-tools").locator('[data-row="2"][data-column="1"] button.rhino-left-palette__corner')
            nested.click()
            expect(panel("points-edit")).to_be_visible()
            expect(panel("points-edit").locator("[data-item-id]")).to_have_count(14)
            assert cmdlog.all_text_contents()==prev, "nested controls dispatched an item"
            evidence["nested"]="B.8(2,1) opened B.9 without dispatch"
            print("PASS: B.8 nested control entered B.9",flush=True)
            close("points-edit")
            if panel("curve-tools").count(): close("curve-tools")

            corner("lines").click()
            planned=panel("lines").locator('[data-row="1"][data-column="3"] button.rhino-left-palette__action')
            expect(planned).to_have_attribute("aria-disabled","true")
            assert .34<float(planned.evaluate("el=>getComputedStyle(el).opacity"))<.36
            unused_before=page.evaluate("proof.calls.filter(x=>x.request.op==='execute').length")
            r=planned.bounding_box(); assert r
            page.mouse.click(r["x"]+r["width"]/2,r["y"]+r["height"]/2)
            expect(info.last).to_contain_text("Not available in this version")
            assert cmdlog.all_text_contents()==prev, "planned command was dispatched"
            assert page.evaluate("proof.calls.filter(x=>x.request.op==='execute').length")==unused_before
            expect(panel("lines")).to_be_visible()
            evidence["disabledNotice"]=info.last.inner_text()
            print("PASS: planned item gray, notification shown, no dispatch",flush=True)

            panel("lines").get_by_role("button", name="Detach toolbar").click()
            expect(panel("lines")).to_have_attribute("data-detached", "true")
            active=panel("lines").locator('[data-row="1"][data-column="1"] button.rhino-left-palette__action')
            assert active.get_attribute("aria-disabled") is None
            active.click()
            expect(panel("lines")).to_be_visible()
            expect(log.last).to_contain_text("Start of line:",timeout=25_000)
            bounds=canvas.bounding_box(); assert bounds
            point=lambda fx,fy:(bounds["x"]+fx*bounds["width"],bounds["y"]+fy*bounds["height"])
            page.mouse.click(*point(.46,.57))
            expect(log.last).to_contain_text("End of line:",timeout=15_000)
            page.mouse.click(*point(.58,.65))
            receipt=page.wait_for_function("""()=>proof.calls.find(c=>c.request.op==='execute' &&
              c.request.command?.type==='line' && c.reply.ok)""",timeout=25_000).json_value()
            a,b=(receipt["request"]["command"][k] for k in ("start","end"))
            assert a!=b and receipt["reply"]["revision"]>=1, receipt
            expect(panel("lines")).to_be_visible()
            evidence["liveLine"]={"start":a,"end":b,"revision":receipt["reply"]["revision"],"detachedContinues":True}
            print("PASS: a detached toolbar stayed live through two physical picks and a native exact Line receipt",flush=True)
            close("lines")
            assert not errors, errors
        finally:
            evidence["pageErrors"]=errors
            evidence["lastLog"]=log.all_text_contents()[-14:]
            (out/"report.json").write_text(json.dumps(evidence,ensure_ascii=False,indent=2))
            page.screenshot(path=str(out/"last.png"))
            browser.close()

if __name__=="__main__":
    main()
