#!/usr/bin/env python3
"""Real worker and workbench proof for the editable native array + vector Nest."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import sync_playwright

base = Path(__file__).with_name("blueprint-parametric-nest.py")
spec = importlib.util.spec_from_file_location("nest_browser", base)
nest = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nest)


def receipt(page, n, rows, bays, depth, rx, visual_count, after=0):
    expected = n * 11 + rows * bays
    data = page.wait_for_function("""
      ({n,rows,bays,depth,rx,count,visualCount,after}) =>
        window.nestBuilds.slice(after).map(r=>{
          if (!r.exactBlueprint?.complete || r.diagnostics.length || r.meshes.length!==count ||
              r.exactBlueprint.pins.length!==8 ||
              (r.blueprintVisuals??[]).filter(v=>v.kind==="vectors").length!==visualCount ||
              r.blueprintVisuals?.some(v=>v.kind==="vectors"&&v.arrows.length!==n)) return null;
          const pinCounts=new Map(r.exactBlueprint.pins.map(p=>[p.node,p.memberCount]));
          if (pinCounts.get("seating-grid")!==rows*bays || pinCounts.get("concourse-columns")!==n ||
              pinCounts.get("outer-rings")!==n*3 || pinCounts.get("facade-ascending")!==n*2 ||
              pinCounts.get("facade-descending")!==n*2 ||
              ["roof-ascending","roof-descending","inner-rim"].some(id=>pinCounts.get(id)!==n)) return null;
          const ids=r.exactBlueprint.visuals.filter(v=>v.node==="seating-grid").map(v=>v.entityId);
          const byId=new Map(r.meshes.map(m=>[m.id,m]));
          let maxError=0;
          for (let i=0;i<ids.length;i++){
            const mesh=byId.get(ids[i]); if(mesh?.indices.length!==36)return null;
            const center=[0,1,2].map(k=>(Math.min(...mesh.positions.map(p=>p[k]))+
                                          Math.max(...mesh.positions.map(p=>p[k])))/2);
            const expected=[rx*-.29+(i%bays)*rx*.092,54*.25+Math.floor(i/bays)*depth,.55+Math.floor(i/bays)*depth*.44];
            maxError=Math.max(maxError,...center.map((v,k)=>Math.abs(v-expected[k])));
          }
          if(maxError>0.00002)return null;
          const geometry=JSON.stringify(r.meshes.map(m=>[m.id,m.positions,m.indices,m.edges]));
          const arrows=(r.blueprintVisuals??[]).filter(v=>v.kind==="vectors").reduce((s,v)=>s+v.arrows.length,0);
          return {count:r.meshes.length,groupCounts:Object.fromEntries(pinCounts),maxDisplayCenterErrorM:maxError,
                  geometry,arrows,workerElapsedMs:r.total_duration_ms};
        }).find(Boolean)
      """, arg=dict(n=n, rows=rows, bays=bays, depth=depth, rx=rx, count=expected,
                     visualCount=visual_count, after=after), timeout=120_000).json_value()
    data["geometrySha256"] = hashlib.sha256(data.pop("geometry").encode()).hexdigest()
    return data


def toggle(page, node, hide):
    ui = page.locator(f'[data-bp-id="{node}"]')
    ui.get_by_role("button", name="Hide viewport preview" if hide else "Show viewport preview").click()


def run(args):
    fixture = base.with_name("fixtures") / ("parametric-nest-concourse-tree.orbp" if args.trees else "parametric-nest-concourse.orbp")
    data = fixture.read_bytes()
    args.evidence.mkdir(parents=True, exist_ok=True)
    saved_path = args.evidence/"concourse-tuned.orbp"
    initial_path = args.evidence/"concourse-live-witness.json"
    with sync_playwright() as pw:
        if not args.cold_only:
            browser = pw.chromium.launch(executable_path=args.chromium, args=nest.CHROMIUM_FLAGS)
            try:
                page, canvas, errors = nest.setup(browser, args.url)
                nest.open_graph(page, fixture.name, data)
                baseline = receipt(page, 16, 3, 6, 2.5, 76, 2)
                page.get_by_role("button", name="Fit View", exact=True).click()
                after = page.evaluate("window.nestBuilds.length")
                for name, value in (("看台排数", 4), ("看台横向分格", 7), ("看台纵向排距 (m)", 3.1),
                                    ("长半轴 (m)", 88), ("周向分格数",18)):
                    nest.edit_slider(page, name, value)
                tuned = receipt(page,18,4,7,3.1,88,2,after)
                assert tuned["geometrySha256"] != baseline["geometrySha256"]
                with_arrows = nest.screenshot_scene(page, canvas, args.evidence/"concourse.png")
                page.screenshot(path=str(args.evidence/"concourse-workbench.png"))
                after=page.evaluate("window.nestBuilds.length")
                toggle(page,"roof-arrow-positive",True)
                toggle(page,"roof-arrow-negative",True)
                hidden=receipt(page,18,4,7,3.1,88,0,after)
                assert hidden["geometrySha256"]==tuned["geometrySha256"]
                nest.screenshot_scene(page, canvas, args.evidence/"concourse-hidden-arrows.png")
                after=page.evaluate("window.nestBuilds.length")
                toggle(page,"roof-arrow-positive",False)
                toggle(page,"roof-arrow-negative",False)
                restored=receipt(page,18,4,7,3.1,88,2,after)
                assert restored["geometrySha256"]==tuned["geometrySha256"]
                nest.verify_no_scene_write(page)
                saved=nest.export_graph(page)
                assert json.loads(saved)["wires"]==json.loads(data)["wires"]
                assert len(json.loads(saved)["nodes"])==len(json.loads(data)["nodes"])
                assert not errors, errors
                saved_path.write_bytes(saved)
                # Persist the verified live stage before closing the process.
                # A lost or interrupted cold stage must not appear successful.
                report=dict(baseline=baseline,tuned=tuned,hidden=hidden,restored=restored,
                            visiblePixels=[with_arrows],exportSha256=hashlib.sha256(saved).hexdigest())
                initial_path.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
                print(json.dumps({"verifiedLiveStage":report}),flush=True)
            finally:
                browser.close()
        else:
            report=json.loads(initial_path.read_bytes())
            saved=saved_path.read_bytes()
            assert hashlib.sha256(saved).hexdigest()==report["exportSha256"]
            assert json.loads(saved)["wires"]==json.loads(data)["wires"]
        fresh = pw.chromium.launch(executable_path=args.chromium,args=nest.CHROMIUM_FLAGS)
        try:
            page, canvas, errors=nest.setup(fresh,args.url)
            nest.open_graph(page,"concourse-tuned.orbp",saved)
            cold=receipt(page,18,4,7,3.1,88,2)
            assert cold["geometrySha256"]==report["tuned"]["geometrySha256"]
            cold_pixels=nest.screenshot_scene(page,canvas,args.evidence/"concourse-cold.png")
            assert not errors,errors
            nest.verify_no_scene_write(page)
        finally:
            fresh.close()
    report["cold"]=cold
    report["visiblePixels"].append(cold_pixels)
    (args.evidence/"concourse-witness.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(json.dumps(report,indent=2))


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium",required=True)
    parser.add_argument("--evidence",type=Path,required=True)
    parser.add_argument("--trees",action="store_true")
    parser.add_argument("--cold-only",action="store_true",help="Resume only an interrupted cold stage with its verified live receipt and exported file.")
    args=parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1","localhost","::1"}:
        parser.error("Use a loopback workbench URL.")
    run(args)
