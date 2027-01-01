#!/usr/bin/env python3
"""Browser proof of authored point/control curves, real open screens and station-positioned copies."""
import argparse
import json
import math
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect,sync_playwright

base=runpy.run_path(str(Path(__file__).with_name("blueprint-native-curve-edit-surfaces.py")))
Workbench=base["Workbench"];near=base["near"];bounds=base["bounds"];world=base["world"];same_points=base["same_points"];receipt_curve=base["receipt_curve"];meshes_for=base["meshes_for"];project_bodies=base["project_bodies"]
def fixture(name):
    return json.loads(Path(__file__).with_name("fixtures").joinpath(name+".orbp").read_text())
def segdist(q,a,b):
    ab=[bv-av for av,bv in zip(a,b)];d=sum(t*t for t in ab)
    t=max(0,min(1,sum((q[i]-a[i])*ab[i] for i in range(3))/d)) if d else 0
    return math.dist(q,[a[i]+t*ab[i] for i in range(3)])
def distance(q,pts):return min(segdist(q,a,b) for a,b in zip(pts,pts[1:]))
def xyz(v):return [v[k] for k in "xyz"]
def direction(v):return [x/math.sqrt(sum(t*t for t in v)) for x in v]
def diff(a,b):return [x-y for x,y in zip(a,b)]
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
class Work(Workbench):
    def __init__(self,*args):
        super().__init__(*args)
        handle=self.page.locator(".split-handle")
        if handle.is_visible():
            bb=handle.bounding_box();x=bb["x"]+bb["width"]/2;y=bb["y"]+bb["height"]/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            self.page.get_by_role("button",name="全图缩放",exact=True).click()
    def wires_from(self,ws):
        for w in ws:self.wire(w["from_node"],w["from_pin"],w["to_node"],w["to_pin"])
    def measure(self,expected_volume,count,open_count=0):
        if open_count!=count:return super().measure(expected_volume,count,open_count)
        mark=self.page.evaluate("nativeCalls.length");self.issue("Area")
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call["reply"]["result"]["report"]
        assert report["rootCount"]==count and not report["skipped"]
        assert report["coverage"]["volumeM3"]["notApplicable"]==count and report["totals"]["volumeM3"]["method"]=="not_applicable"
        (self.out/"quantity-native-reply.json").write_text(json.dumps(call))
        self.page.locator('aside[aria-label="Native quantity report"]').get_by_role("button",name="Close quantity report").click()
        return report
def screens(w,g):
    w.hover_help("control",".bp-node__title","控制","曲线")
    w.wires_from(g["wires"]);r=w.build(3,["poly","control","blend"])
    poly=world(receipt_curve(r,"poly"));verts=[[0,0,0],[4,0,0],[4,3,0],[7,3,0]]
    same_points([poly[0],poly[-1]],[verts[0],verts[-1]])
    assert all(distance(p,poly)<.00101 for p in verts) and all(distance(p,verts)<1e-6 for p in poly)
    control=world(receipt_curve(r,"control"));poles=[[0,9,0],[2,9,0],[4,11,0],[7,12,0]]
    same_points([control[0],control[-1]],[poles[0],poles[-1]])
    midpoint=[sum(p[i]*coef for p,coef in zip(poles,[.125,.375,.375,.125])) for i in range(3)]
    assert distance(midpoint,control)<.00101 and min(distance(p,control) for p in poles[1:3])>.05
    blend=world(receipt_curve(r,"blend"));same_points([blend[0],blend[-1]],[[2,18,0],[5,20,0]])
    assert dot(direction(diff(blend[1],blend[0])),[1,0,0])>.95
    assert dot(direction(diff(blend[-1],blend[-2])),[0,1,0])>.95
    (w.out/"screen-native-receipt.json").write_text(json.dumps(r))
    for name in ["polySheet","controlSheet","blendSheet"]:
        (mesh,)=meshes_for(r,name);bb=bounds(mesh["positions"]);near(bb[1][2]-bb[0][2],2)
    w.eye("control",False);w.build(3,["poly","blend"]);w.eye("control",True)
    assert world(receipt_curve(w.build(3,["poly","control","blend"]),"control"))==control
    w.bake_and_reopen(3,None,[("polySheet",-1),("controlSheet",-1),("blendSheet",-1)],3)
    data=json.loads((w.out/"redo-native-before-cold.tomo3d.json").read_text());archives=[json.loads(a) for a in project_bodies(data)]
    assert len(archives)==3 and all(a["shells"][0]["kind"]=="open" for a in archives)
    print(json.dumps(dict(case="native-screen-profiles",polylineVertices=len(verts),cubicControlMidpoint=midpoint,internalPolesNotInterpolated=True,blendOrderedEndTangents=True,openBodies=3)),flush=True)
def frames(w,g):
    w.hover_help("frames",".bp-node__title","标架","曲线")
    w.wires_from(g["wires"][:2]);r=w.build(0,["frames"])
    points=receipt_curve(r,"frames","points")["points"]
    same_points([xyz(v) for v in points],[[0,0,0],[0,0,2],[0,0,4]])
    w.wires_from(g["wires"][2:])
    for node in ["tangent","normal","binormal","copies"]:w.eye(node,True)
    def verify(count):
        r=w.build(count,["tangent","normal","binormal"])
        axes=[receipt_curve(r,id,"vectors")["arrows"] for id in ["tangent","normal","binormal"]]
        stations=[[0,0,4*j/(count-1)] for j in range(count)]
        for axis in axes:same_points([xyz(a["base"]) for a in axis],stations)
        for j in range(count):
            t,n,b=[xyz(axis[j]["vector"]) for axis in axes]
            same_points([t],[[0,0,1]]);near(dot(n,n),1);near(dot(b,b),1);near(dot(t,n),0);near(dot(t,b),0);near(dot(n,b),0);same_points([cross(t,n)],[b])
        centers=[]
        for m in meshes_for(r,"copies"):
            lo,hi=bounds(m["positions"]);same_points([[hi[i]-lo[i] for i in range(3)]],[[1,1,1]])
            centers.append([(lo[i]+hi[i])/2 for i in range(3)])
        same_points(sorted(centers),sorted(stations))
        (w.out/f"frames-{count}-native-receipt.json").write_text(json.dumps(r))
        w.fit();w.page.screenshot(path=str(w.out/f"frames-{count}-preview.png"))
        return r
    verify(3);ctrl=w.node("count").locator(".bp-num-input--slider");ctrl.fill("5");ctrl.press("Enter");verify(5)
    w.eye("normal",False);w.build(5,["tangent","binormal"]);w.eye("normal",True);verify(5)
    w.bake_and_reopen(5,5,[("copies",j) for j in range(5)])
    print(json.dumps(dict(case="native-frame-stations",stationCounts=[3,5],unitOrthogonalRightHandFrames=True,copyCentroidsMatchStations=True)),flush=True)
def main(b,a,case,fn):
    g=fixture(case);graph=json.loads(json.dumps(g));graph["wires"]=[]
    if fn==frames:
        for n in graph["nodes"]:
            if n["id"] in ["tangent","normal","binormal","copies"]:n["preview"]=False
    out=Path(a.evidence)/case;out.mkdir(parents=True,exist_ok=True);w=None
    try:w=Work(b,a.url,graph,True,out);fn(w,g);(out/"all-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
    except Exception:
        if w:w.page.screenshot(path=str(out/"actual-failure.png"));(out/"actual-failure-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
        raise
    finally:
        if w:w.page.close()
if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("url");parser.add_argument("--evidence",required=True);parser.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH","/tmp/chromium"));parser.add_argument("--case",choices=["screens","frames","all"],default="all");a=parser.parse_args()
    assert urlsplit(a.url).hostname in ["127.0.0.1","localhost","::1"]
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            if a.case in ["screens","all"]:main(b,a,"native-point-curve-screens",screens)
            if a.case in ["frames","all"]:main(b,a,"native-perp-frame-copies",frames)
        finally:b.close()
