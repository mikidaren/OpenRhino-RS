#!/usr/bin/env python3
"""Physical native world plane section through a real circular inner trim."""
import argparse,json,math
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_surface_browser import (SurfaceWorkbench,check_preview,topology,n,w,graph,sink,F,B,S,tilted,SN,CS)
from physical_loft_browser import expand_canvas,sha,dump,project_bodies,world
HEAD='af771e4b0ec8469a0ac92c6638f47a358c4f1a81'
TREE='c286e86b3d0e1f8abdf4dd0e1482dc21a2046f92'
V=lambda p:{"kind":"Vec3","value":dict(zip('xyz',p))}
def point(u,v):return [.15+u,.23+CS*v,.75+SN*v]
def fixture(case):
    normal=[1,-SN*.3,CS*.3] if case=='center' else [0,CS-SN*.3,SN+CS*.3]
    origin=point(1,0) if case=='center' else point(0,1.2)
    nodes=[
      tilted("outer",[0,0],[4,3],[20,20]),
      n("frame","input.plane",[20,230],{"origin":V(point(1,1)),"normal":V([0,-SN,CS])}),
      n("hole","curve.circle_plane",[310,230],{"radius":F(.4)}),
      n("sheet","nurbs.planar_trimmed",[610,100]),
      n("slice","solid.brep_split_plane",[920,100],{"cap":B(False),"origin":V(origin),"normal":V(normal)}),
      sink("out-front",[1230,20]),sink("out-back",[1230,550])]
    return graph("Native inclined circular cut "+case,nodes,[
      w("frame","plane","hole","plane"),w("outer","curve","sheet","outer_curve"),
      w("hole","curve","sheet","holes"),w("sheet","geometry","slice","geometry"),
      w("slice","front","out-front","brep"),w("slice","back","out-back","brep")])
def close(a,b,t=1e-8):assert abs(a-b)<t,(a,b)
def actual_arcs(bodies,case):
    masters={};seams=[]
    for body in bodies:
      assert body["shells"][0]["kind"]=="open" and len(body["faces"])==1
      assert not body["faces"][0]["inner_loops"] and len(body["loops"])==1
      topology(body)
      arcs=[e for e in body["edges"] if e["curve"]["kind"]=="arc"]
      assert arcs and len(arcs)==sum(c["pcurve"]["kind"]=="arc" for c in body["coedges"])
      for e in arcs:
        close(e["curve"]["radius"],.4)
        k=json.dumps(e["curve"],sort_keys=True);masters.setdefault(k,[]).append((body["id"],e["id"],e["domain"]))
      seg={e["id"]:e["curve"] for e in body["edges"] if "/seam/" in e["id"]}
      assert len(seg)==2
      seams.append(seg)
    assert seams[0]==seams[1]
    assert len(masters)==2
    counts=sorted(map(len,masters.values()))
    assert counts==([2,2] if case=='center' else [1,3]),counts
    for entries in masters.values():
      assert len({(a,b) for a,b,d in entries})==len(entries)
      domains=sorted((d["min"],d["max"]) for a,b,d in entries)
      assert all(a<b for a,b in domains)
      for left,right in zip(domains,domains[1:]):close(left[1],right[0])
    return {"topology":[topology(b) for b in bodies],"master_interval_counts":counts,"native_master_intervals":masters,"shared_seams":seams[0]}
def run(browser,a,case):
    out=Path(a.evidence)/case;out.mkdir(parents=True,exist_ok=True);g=fixture(case);wires=g["wires"];g["wires"]=[]
    work=SurfaceWorkbench(browser,a.url,g,True,out)
    progress={"head":a.head,"tree":a.tree,"real_graph":"inclined native sheet and circular hole cut","stages":[]}
    def stage(k,v):progress["stages"].append({"stage":k,"details":v});dump(out/"progress.json",progress);print("CROSSHOLE",case,k,json.dumps(v,ensure_ascii=False),flush=True)
    try:
      expand_canvas(work)
      for wire in wires:work.wire(wire["from_node"],wire["from_pin"],wire["to_node"],wire["to_pin"])
      trusted=work.page.evaluate("trustedLoftPointer");assert sum(x["trusted"] for x in trusted)>=len(wires)
      stage("physical-wires",{"count":len(wires),"trusted":trusted})
      hidden=work.build(0,[]);assert hidden["exactBlueprint"]["pins"]==[]
      work.eye("slice",True);pins=[("slice","front"),("slice","back")]
      r=work.build(2,[]);stage("two-native-viewport-notches",{"pixels":check_preview(work,r,pins,"native")})
      work.preview_only_save()
      work.bake_and_reopen(2,None,[("slice",-1),("slice",-1)],2)
      before=json.loads((out/"redo-native-before-cold.tomo3d.json").read_text())
      cold=json.loads((out/"cold.tomo3d.json").read_text());assert before["kernelCheckpoint"]==cold["kernelCheckpoint"]
      bodies=[json.loads(x) for x in project_bodies(cold)]
      assert len(bodies)==2 and bodies[0]["placement"]==bodies[1]["placement"] and bodies[0]["faces"][0]["surface"]==bodies[1]["faces"][0]["surface"]
      bake=json.loads((out/"bake-native-reply.json").read_text())
      assert {(o["node"],o["port"]) for o in bake["request"]["blueprint"]["outputs"]}==set(pins)
      result=actual_arcs(bodies,case)
      metric=json.loads((out/"quantity-native-reply.json").read_text())["reply"]["result"]["report"]["totals"]["areaM2"]
      target=12-math.pi*.16
      if "value" in metric:close(metric["value"],target)
      else:assert metric["lower"]<=target<=metric["upper"],metric
      stage("arc-master-and-exact-area",{"result":result,"native_area":metric,"analytic_total_area_m2":target})
      assert not work.errors and not work.page.evaluate("quantityObserverErrors")
      dump(out/"all-native-receipts.json",work.page.evaluate("nativeCalls"));dump(out/"worker-wire-packets.json",work.page.evaluate("quantityWorkerPackets"))
      stage("PASS",{"native_open_bodies":2,"bake_one":True,"cold_checkpoint_sha":sha(cold["kernelCheckpoint"].encode()),"preview_writes":0})
    except BaseException as e:
      stage("FAIL",str(e))
      try:dump(out/"failure-native-receipts.json",work.page.evaluate("nativeCalls"));dump(out/"failure-worker-packets.json",work.page.evaluate("quantityWorkerPackets"));work.page.screenshot(path=str(out/"failure.png"))
      except Exception:pass
      raise
    finally:work.page.close()
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("url");p.add_argument("--chromium",required=True);p.add_argument("--evidence",required=True);p.add_argument("--head",required=True);p.add_argument("--tree",required=True);p.add_argument("--case",choices=["center","offset","both"],default="both");a=p.parse_args()
    assert a.head==HEAD and a.tree==TREE and a.url.startswith("http://127.0.0.1:")
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
      browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
      try:
        for case in ["center","offset"] if a.case=="both" else [a.case]:run(browser,a,case)
      finally:browser.close()
