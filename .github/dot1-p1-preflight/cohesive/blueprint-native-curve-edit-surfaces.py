#!/usr/bin/env python3
"""Real candidate Chromium: Join, signed Offset, ordered collectors, Loft and Pipe/Sweep.

Run against the matching production bundle. All geometry/quantities/Bake replies
come from the actual Rust WASM workers; the observer only records replies. The
three synthetic projects are independent and never touch a user's CAD model.
"""
import argparse
import io
import json
import math
import os
import re
import time
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import expect, sync_playwright

OBSERVE = '''window.curveReceipts=[];window.nativeCalls=[];
const BaseWorker=window.Worker;
window.Worker=class extends BaseWorker {
  constructor(url,opts){super(url,opts);
    if(String(url).includes('evaluation.worker'))this.addEventListener('message',e=>{
      if(e.data.result)window.curveReceipts.push(e.data.result);});
    if(String(url).includes('kernelSessionV2.worker')){
      const pending=new Map(),post=this.postMessage.bind(this);
      this.postMessage=(message,...rest)=>{
        if(typeof message?.input==='string')pending.set(message.id,JSON.parse(message.input));
        return post(message,...rest);};
      this.addEventListener('message',e=>{let request=pending.get(e.data.id);
        if(request&&typeof e.data.output==='string'){
          pending.delete(e.data.id);window.nativeCalls.push({request,reply:JSON.parse(e.data.output)});}});
    }
  }
};'''


def p(x,y,z): return {"kind":"Vec3","value":{"x":x,"y":y,"z":z}}
def f(v): return {"kind":"Float","value":v}
def b(v): return {"kind":"Bool","value":v}
def n(id,kind,pos,params=None,preview=False):
    return dict(id=id,kind=kind,position=pos,params=params or {},preview=preview)
def line(id,pos,start,end):
    return n(id,"curve.line",pos,{"start":p(*start),"end":p(*end)})
def graph(name,nodes):
    return dict(version="1.0",name=name,description="Synthetic native curve editor proof",nodes=nodes,wires=[])


def fixture_join():
    return graph("Join reversed decimal construction lines",[
        line("a",[20,20],(.15,.23,0),(2.15,.23,0)),
        line("b",[20,210],(2.15,2.23,0),(2.15,.23,0)),
        line("c",[20,400],(2.15,2.23,0),(.15,2.23,0)),
        line("d",[20,590],(.15,2.23,0),(.15,.23,0)),
        n("collector","list.collect_curves",[320,120],preview=True),
        n("join","curve.join_native",[640,120],{"closed":b(True),"allow_reverse":b(True)}),
        n("extrude","solid.extrude",[970,120],{"direction":p(0,0,3),"cap":b(True)}),
    ])


def fixture_offset():
    return graph("Analytic offset circle and extrusion",[
        n("circle","curve.circle",[20,70],{"center":p(.15,.23,1),"radius":f(4)}),
        n("offset","curve.offset_native",[320,70],{"distance":f(.75)},preview=True),
        n("move","transform.move",[640,70],{"offset":p(0,0,2)}),
        n("extrude","solid.extrude",[960,70],{"direction":p(0,0,3),"cap":b(True)}),
    ])


def fixture_surfaces():
    return graph("Ordered native rails, loft, pipes, and sweeps",[
        line("low",[20,30],(.15,.23,.75),(4.15,.23,.75)),
        n("lift","transform.move",[20,290],{"offset":p(0,2.4,1.25)}),
        n("inner","list.collect_curves_dynamic",[320,30],preview=True),
        n("all","list.collect_curves",[650,30],preview=True),
        n("loft","nurbs.loft",[980,30]),
        n("pipe","solid.pipe",[980,250],{"radius":f(.25)}),
        n("rect","solid.sweep_rect",[980,465],{"width":f(.4),"depth":f(.2)}),
    ])


def near(actual,expected,tol=1e-7):
    assert math.isclose(actual,expected,rel_tol=1e-9,abs_tol=tol),(actual,expected)

def same_points(actual,expected,tol=1e-7):
    assert len(actual)==len(expected),(actual,expected)
    for a,e in zip(actual,expected):
        for x,y in zip(a,e):near(x,y,tol)

def bounds(points):
    assert points and all(all(math.isfinite(v) for v in q) for q in points)
    return [[min(q[i] for q in points) for i in range(3)],[max(q[i] for q in points) for i in range(3)]]

def world(curve):
    origin=curve["origin"]
    return [[q[i]+origin[k] for i,k in enumerate("xyz")] for q in curve["positions"]]

def receipt_curve(r,id,kind="curve"):
    visual=[v for v in r.get("blueprintVisuals",[]) if v["node"]==id]
    assert len(visual)==1 and visual[0]["kind"]==kind,visual
    return visual[0]

def meshes_for(r,node):
    ids={v["entityId"] for v in r["exactBlueprint"].get("visuals",[]) if v["node"]==node}
    return [m for m in r["meshes"] if m["id"] in ids]

def project_bodies(project):
    assert project["schemaVersion"]=="tomo3d.project.kernel-session/2",project.keys()
    history=json.loads(project["kernelCheckpoint"])
    assert history["revision"]==project["kernelRevision"]
    rows=[history["snapshots"][idx] for idx in history["current"]]
    assert all(row["kind"]=="body" for row in rows)
    metadata=project["projectMetadata"]
    assert not metadata["meshes"] and not metadata["curves"]
    return sorted(row["archive"] for row in rows)


class Workbench:
    def __init__(self,browser,url,fixture,zh,out):
        self.browser,self.url,self.zh,self.out=browser,url,zh,out
        self.page=browser.new_page(locale="zh-CN" if zh else "en-US",viewport={"width":1920,"height":1200},accept_downloads=True)
        self.page.set_default_timeout(120000);self.errors=[];self.wires=[]
        self.page.on("pageerror",lambda error:self.errors.append(str(error)))
        self.page.add_init_script(OBSERVE)
        self.page.goto(url,wait_until="domcontentloaded")
        self.page.get_by_label("Open TOMO3D project").set_input_files({"name":out.name+".orbp","mimeType":"application/json","buffer":json.dumps(fixture).encode()})
        expect(self.page.locator(".command-bar__log-text").filter(has_text=out.name+".orbp").last).to_be_visible(timeout=120000)
        if not self.page.locator(".bp-root").is_visible():self.issue("Grasshopper")
        expect(self.page.get_by_test_id("gh-component-ribbon").get_by_role("tabpanel")).to_have_attribute("aria-busy","false",timeout=120000)
        self.page.get_by_role("button",name=self.t("Fit View","全图缩放"),exact=True).click()
        auto=self.page.locator(".bp-toolbar").get_by_role("switch",name=self.t("Auto-Eval","自动求值"),exact=True)
        if auto.get_attribute("aria-checked")=="true":auto.click()
        toggle=self.page.get_by_role("button",name=self.t("Live 3D preview","实时 3D 预览"),exact=True)
        if toggle.get_attribute("aria-pressed")=="false":toggle.click()
        self.canvas=self.page.locator(".pane--viewport .viewport3d canvas").first
        expect(self.canvas).to_be_visible(timeout=120000)
        self.count(0)

    def t(self,en,zh): return zh if self.zh else en

    def issue(self,cmd):
        command=self.page.locator(".command-bar__input");command.fill(cmd);command.press("Enter")

    def node(self,id): return self.page.locator(f'[data-bp-id="{id}"]')

    def pin(self,id,direction,name):
        return self.node(id).locator(f'[data-bp-pin][data-pin-dir="{direction}"][data-pin-id="{name}"]')

    def wire(self,a,out,dest,inp):
        source,target=self.pin(a,"Output",out),self.pin(dest,"Input",inp)
        expect(source).to_be_visible();expect(target).to_be_visible()
        source.drag_to(target)
        expect(target).to_have_attribute("data-bp-help-connected","true")
        self.wires.append((a,out,dest,inp))

    def hover_help(self,id,part,phrase,second=None):
        anchor=self.node(id).locator(part);anchor.hover()
        tooltip=self.page.locator(".bp-component-help[role=tooltip]")
        expect(tooltip).to_have_attribute("data-stage","detail",timeout=120000)
        expect(tooltip).to_contain_text(phrase)
        if second:expect(tooltip).to_contain_text(second)
        assert anchor.get_attribute("aria-describedby")
        tooltip.screenshot(path=str(self.out/f"help-{id}.png"))
        self.page.mouse.move(5,5);expect(tooltip).to_have_count(0)

    def eye(self,id,show):
        button=self.node(id).get_by_role("button",name=self.t("Show viewport preview","显示视口预览") if show else self.t("Hide viewport preview","隐藏视口预览"),exact=True)
        expect(button).to_be_visible();button.click()
        opposite=self.node(id).get_by_role("button",name=self.t("Hide viewport preview","隐藏视口预览") if show else self.t("Show viewport preview","显示视口预览"),exact=True)
        expect(opposite).to_be_visible()

    def build(self,body_count,visual_ids):
        mark=self.page.evaluate("curveReceipts.length");self.issue("Build")
        # A fresh worker receipt, not an old preview. Fail with its real diagnostics.
        self.page.wait_for_function("m=>curveReceipts.length>m",arg=mark,timeout=120000)
        r=self.page.evaluate("curveReceipts.at(-1)")
        assert r["exactBlueprint"]["complete"] and not r["diagnostics"],r.get("diagnostics")
        assert len(r["meshes"])==body_count and not r["curves"]
        assert {v["node"] for v in r.get("blueprintVisuals",[])}==set(visual_ids),r.get("blueprintVisuals",[])
        assert len({m["id"] for m in r["meshes"]})==body_count
        self.count(0);self.no_mutation()
        return r

    def count(self,count,page=None):
        page=page or self.page
        expect(page.locator(".rhino-status-bar__selection-total")).to_have_text(re.compile(r"/\s*"+str(count)+r"\s*"+self.t("objects","个对象")),timeout=120000)

    def no_mutation(self):
        assert not self.page.evaluate("nativeCalls.some(c=>['bake_blueprint_exact','execute'].includes(c.request.op))"),"Preview unexpectedly wrote a CAD edit"

    def save(self,page=None,record_path=None):
        page=page or self.page
        with page.expect_download() as dl:
            command=page.locator(".command-bar__input");command.fill("Save");command.press("Enter")
        data=Path(dl.value.path()).read_bytes()
        if record_path is not None:record_path.write_bytes(data)
        return json.loads(data)

    def preview_only_save(self):
        before=self.save();meta=before.get("projectMetadata",before)
        assert not meta["meshes"] and not meta["curves"] and not meta.get("canonicalBodies")
        if "kernelCheckpoint" in before:assert project_bodies(before)==[]
        self.no_mutation();return before

    def curve_only_bake_refusal(self):
        self.page.get_by_test_id("bp-bake-all-btn").click()
        expect(self.page.locator(".command-bar__log-text").filter(has_text="Bake: compile a current supported exact Blueprint output first.").last).to_be_visible()
        self.count(0);self.no_mutation()

    def pixels(self):
        self.canvas.scroll_into_view_if_needed()
        image=Image.open(io.BytesIO(self.canvas.screenshot())).convert("RGB")
        return sum(r>100 and r-max(g,b)>25 for r,g,b in image.getdata())

    def visible_pixels(self,reference=0,direction=1):
        samples=[]
        for _ in range(25):
            v=self.pixels();samples.append(v)
            if direction*(v-reference)>25:return v
            self.page.wait_for_timeout(200)
        raise AssertionError(("Real viewport pixels did not change",reference,direction,samples))

    def fit(self): self.issue("ZoomExtents")

    def graph_archive(self):
        self.page.get_by_title(self.t("Arrange actions","排列与分组操作"),exact=True).click()
        with self.page.expect_download() as dl:
            self.page.get_by_title(self.t("Download graph as .orbp JSON","将可编辑蓝图保存为 .orbp JSON 文件"),exact=True).click()
        archive=json.loads(Path(dl.value.path()).read_bytes())
        assert [(w["from_node"],w["from_pin"],w["to_node"],w["to_pin"]) for w in archive["wires"]]==self.wires
        (self.out/"graph.orbp").write_text(json.dumps(archive,ensure_ascii=False),encoding="utf-8")
        return archive

    def measure(self,expected_volume,count,open_count=0):
        mark=self.page.evaluate("nativeCalls.length");self.issue("Volume")
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call["reply"]["result"]["report"]
        assert report["rootCount"]==count and not report["skipped"],report
        metric=report["totals"]["volumeM3"]
        if "value" in metric:near(metric["value"],expected_volume)
        else:assert metric["lower"]<=expected_volume<=metric["upper"],metric
        assert report["coverage"]["volumeM3"]["notApplicable"]==open_count,report["coverage"]
        (self.out/"quantity-native-reply.json").write_text(json.dumps(call,ensure_ascii=False),encoding="utf-8")
        self.page.locator('aside[aria-label="Native quantity report"]').get_by_role("button",name="Close quantity report").click()
        return report

    def bake_and_reopen(self,count,expected_volume,owners,open_count=0):
        archive=self.graph_archive();self.preview_only_save()
        self.fit();visible=self.visible_pixels();self.page.screenshot(path=str(self.out/"preview.png"))
        self.page.get_by_test_id("bp-bake-all-btn").click()
        expect(self.page.locator(".command-bar__log-text").filter(has_text=f"Bake: {count} exact B-Rep bodies in one Rust edit.").last).to_be_visible(timeout=120000)
        self.count(count)
        calls=self.page.evaluate("nativeCalls.filter(c=>c.request.op==='bake_blueprint_exact')")
        assert len(calls)==1 and calls[0]["reply"]["ok"],calls
        call=calls[0];outputs=call["request"]["blueprint"]["outputs"]
        assert len(outputs)==count and len({o["body"] for o in outputs})==count
        assert sorted((o["node"],o.get("item",-1)) for o in outputs)==sorted(owners),outputs
        assert call["reply"]["revision"]==call["request"]["expectedRevision"]+1
        report=self.measure(expected_volume,count,open_count)
        before=self.save();bodies=project_bodies(before);assert len(bodies)==count and len(set(bodies))==count
        self.issue("Undo");self.count(0);undone=self.save()
        assert undone["kernelRevision"]==before["kernelRevision"]+1 and not project_bodies(undone)
        # Retain the actual user download before creating a second browser page;
        # a cold-open transport failure must not lose the original checkpoint.
        redone_path=self.out/"redo-native-before-cold.tomo3d.json"
        self.issue("Redo");self.count(count);redone=self.save(record_path=redone_path)
        assert redone["kernelRevision"]==undone["kernelRevision"]+1 and project_bodies(redone)==bodies
        cold=self.browser.new_page(locale="zh-CN" if self.zh else "en-US",viewport={"width":1920,"height":1200},accept_downloads=True)
        cold_errors=[];cold.on("pageerror",lambda e:cold_errors.append(str(e)))
        cold.set_default_timeout(120000);cold.add_init_script(OBSERVE)
        try:
            cold.goto(self.url,wait_until="domcontentloaded",timeout=120000)
            # File-path upload preserves the exact browser download (including
            # canonical metadata timestamps). No re-encoding or replacement.
            cold.get_by_label("Open TOMO3D project").set_input_files(str(redone_path.resolve()),timeout=120000)
            deadline=time.monotonic()+120
            opened=None
            while time.monotonic()<deadline:
                opened=cold.evaluate("()=>nativeCalls.find(c=>c.request.op==='stage_open'&&c.reply.ok)")
                if opened:break
                time.sleep(.25)
            assert opened and opened["request"]["archive"]==redone["kernelCheckpoint"] and opened["reply"]["revision"]==redone["kernelRevision"], "Native cold stage did not accept the actual saved archive"
            self.count(count,cold);saved=self.save(cold)
            assert saved["kernelRevision"]==redone["kernelRevision"] and project_bodies(saved)==bodies
            old_history=json.loads(redone["kernelCheckpoint"]);new_history=json.loads(saved["kernelCheckpoint"])
            for key in ("cursor","snapshots","edits","current"):
                assert old_history[key]==new_history[key],key
            cold_calls=cold.evaluate("nativeCalls")
            assert not any(c["request"]["op"] in ("execute","bake_blueprint_exact") for c in cold_calls),"Cold read unexpectedly wrote a CAD edit"
            assert not cold_errors and not self.errors,(cold_errors,self.errors)
            (self.out/"cold-native-receipts.json").write_text(json.dumps(cold_calls),encoding="utf-8")
            (self.out/"cold.tomo3d.json").write_text(json.dumps(saved,ensure_ascii=False),encoding="utf-8")
            try:
                cold.screenshot(path=str(self.out/"cold.png"),timeout=15000)
            except Exception as screenshot_error:
                # Cold checkpoint and all core assertions above are mandatory.
                # A display capture timeout must not discard their evidence.
                (self.out/"cold-screenshot-timeout.txt").write_text(str(screenshot_error),encoding="utf-8")
        finally:cold.close()
        (self.out/"bake-native-reply.json").write_text(json.dumps(call,ensure_ascii=False),encoding="utf-8")
        record={"case":self.out.name,"real_pointer_wires":len(archive["wires"]),"preview_wrote_cad":False,"render_pixels":visible,"bake_requests":len(calls),"baked_native_bodies":count,"volume_m3":report["totals"]["volumeM3"],"open_bodies":open_count,"undo_redo_cold_reopen":True,"native_revision":redone["kernelRevision"]}
        print(json.dumps(record,ensure_ascii=False),flush=True)


def join_case(w):
    w.hover_help("join",".bp-node__title","原生曲线连接","不自动吸合")
    for i,id in enumerate("abcd"):w.wire(id,"curve","collector",f"c{i}")
    r=w.build(0,["collector"]);v=receipt_curve(r,"collector","curves")
    original=[[(.15,.23,0),(2.15,.23,0)],[(2.15,2.23,0),(2.15,.23,0)],[(2.15,2.23,0),(.15,2.23,0)],[(.15,2.23,0),(.15,.23,0)]]
    assert len(v["curves"])==4 and not r["exactBlueprint"]["pins"]
    for curve,expected in zip(v["curves"],original):same_points(world(curve),expected)
    w.fit();on=w.visible_pixels();w.eye("collector",False);w.build(0,[]);off=w.visible_pixels(on,-1)
    w.eye("collector",True);w.build(0,["collector"]);restored=w.visible_pixels(off,1)
    w.curve_only_bake_refusal();w.preview_only_save()
    w.wire("collector","curves","join","curves");w.eye("join",True)
    r=w.build(0,["join"]);joined=world(receipt_curve(r,"join"));assert not r["exactBlueprint"]["pins"]
    same_points([joined[0],joined[-1]],[[.15,.23,0],[.15,.23,0]])
    same_points(bounds(joined),[[.15,.23,0],[2.15,2.23,0]])
    w.wire("join","curve","extrude","curve");w.eye("extrude",True)
    r=w.build(1,[]);same_points(bounds(meshes_for(r,"extrude")[0]["positions"]),[[.15,.23,0],[2.15,2.23,3]])
    (w.out/"collector-pixels.json").write_text(json.dumps([on,off,restored]))
    w.bake_and_reopen(1,12.,[("extrude",-1)])


def offset_case(w):
    w.hover_help("offset",".bp-node__title","原生曲线偏移","左侧")
    w.hover_help("offset",'[data-bp-pin][data-pin-id="distance"]',"米（m）")
    w.wire("circle","curve","offset","curve")
    r=w.build(0,["offset"]);points=world(receipt_curve(r,"offset"));assert not r["exactBlueprint"]["pins"]
    assert len(points)>16
    for x,y,z in points:near(math.hypot(x-.15,y-.23),3.25);near(z,1)
    w.wire("offset","curve","move","geometry");w.eye("move",True)
    r=w.build(0,["move"]);points=world(receipt_curve(r,"move"));assert not r["exactBlueprint"]["pins"]
    for x,y,z in points:near(math.hypot(x-.15,y-.23),3.25);near(z,3)
    w.wire("move","geometry","extrude","curve");w.eye("extrude",True)
    r=w.build(1,[]);mesh=meshes_for(r,"extrude")[0]
    mins,maxs=bounds(mesh["positions"]);near(mins[2],3);near(maxs[2],6)
    # Tessellation is only the viewport carrier; actual analytic native volume
    # is checked by the user's Volume command rather than triangle integration.
    w.bake_and_reopen(1,3*math.pi*3.25**2,[("extrude",-1)])


def surface_case(w):
    w.wire("low","curve","lift","geometry");w.wire("low","curve","inner","c0")
    w.wire("inner","curves","all","list_a");w.wire("lift","geometry","all","c0")
    r=w.build(0,["all"]);v=receipt_curve(r,"all","curves");assert len(v["curves"])==2 and not r["exactBlueprint"]["pins"]
    for item,endpoints in zip(v["curves"],[[[.15,.23,.75],[4.15,.23,.75]],[[.15,2.63,2.],[4.15,2.63,2.]]]):same_points(world(item),endpoints)
    w.fit();on=w.visible_pixels();w.eye("all",False);w.build(0,[]);off=w.visible_pixels(on,-1)
    w.eye("all",True);w.build(0,["all"]);restored=w.visible_pixels(off,1)
    w.curve_only_bake_refusal();w.preview_only_save()
    for owner,pin in [("loft","curves"),("pipe","curve"),("rect","curve")]:w.wire("all","curves",owner,pin);w.eye(owner,True)
    r=w.build(5,[])
    assert len(meshes_for(r,"loft"))==1 and len(meshes_for(r,"pipe"))==2 and len(meshes_for(r,"rect"))==2
    same_points(bounds(meshes_for(r,"loft")[0]["positions"]),[[.15,.23,.75],[4.15,2.63,2.]],tol=1e-6)  # native display float32; precise parameter/volume tests remain native
    for owner in ["pipe","rect"]:
        a,b=[bounds(m["positions"]) for m in meshes_for(r,owner)]
        same_points([[q[i]-p[i] for i in range(3)] for p,q in zip(a,b)],[[0,2.4,1.25],[0,2.4,1.25]])
    (w.out/"collector-pixels.json").write_text(json.dumps([on,off,restored]))
    w.bake_and_reopen(5,2*.32+2*.25*math.pi,[("loft",-1),("pipe",0),("pipe",1),("rect",0),("rect",1)],open_count=1)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url");parser.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH","/tmp/chromium"));parser.add_argument("--evidence",required=True)
    parser.add_argument("--case",choices=["join","offset","surfaces"],help="Run one actual case without repeating others.")
    args=parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1","localhost","::1"}:parser.error("Use the matching loopback production bundle.")
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        cases=[("join",fixture_join,join_case,True),("offset",fixture_offset,offset_case,True),("surfaces",fixture_surfaces,surface_case,False)]
        try:
            for name,fixture,run,zh in cases:
                if args.case and args.case!=name:continue
                out=Path(args.evidence)/name;out.mkdir(parents=True,exist_ok=True)
                w=Workbench(browser,args.url,fixture(),zh,out)
                try:run(w)
                finally:w.page.close()
        finally:browser.close()
