#!/usr/bin/env python3
"""Actual browser acceptance of native signed thickness and four split outputs."""
import argparse,json,math,time
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,OBSERVE,expand_canvas,sha,dump,meshes_for,project_bodies
from physical_loft_browser import world
F=lambda x:{"kind":"Float","value":x}
B=lambda x:{"kind":"Bool","value":x}
S=lambda x:{"kind":"String","value":x}
I=lambda x:{"kind":"Int","value":x}
def n(id,kind,pos,params=None,preview=False):return dict(id=id,kind=kind,position=pos,params=params or {},preview=preview)
def w(a,x,b,y):return dict(id=f"{a}:{x}>{b}:{y}",from_node=a,from_pin=x,to_node=b,to_pin=y)
def graph(name,nodes,wires):return dict(version="1.0",name=name,description="Generic native exact surface edit physical graph",nodes=nodes,wires=wires)
SN=math.sin(math.pi/6);CS=math.cos(math.pi/6)
def tilted(id,lo,hi,pos):
    pts=[[.15+x,.23+CS*y,.75+SN*y] for x,y in [(lo[0],lo[1]),(hi[0],lo[1]),(hi[0],hi[1]),(lo[0],hi[1])]]
    return n(id,"curve.polyline",pos,{"points_json":S(json.dumps(pts)),"closed":B(True)})
def sink(id,pos):return n(id,"output.nurbs_brep",pos,{"name":S(id),"r":I(173),"g":I(92),"b":I(72),"opacity":F(1.)},True)
def trim_fixture():
    nodes=[tilted("stock-outer",[-1,-1],[5,4],[20,20]),tilted("outer",[0,0],[4,3],[20,220]),tilted("hole",[1,1],[2,2],[20,430]),n("stock","nurbs.planar_trimmed",[320,20]),n("trim","nurbs.trim_srf",[620,170]),n("thickness","input.float_slider",[620,430],{"value":F(.5),"min":F(-1),"max":F(1)}),n("thick","nurbs.offset_shell",[930,340]),sink("trim-out",[1240,90]),sink("thick-out",[1240,700])]
    return graph("Tilted native trim, hole and signed solid thickness",nodes,[w("stock-outer","curve","stock","outer_curve"),w("stock","brep","trim","surface"),w("outer","curve","trim","outer_curve"),w("hole","curve","trim","holes"),w("trim","brep","thick","brep"),w("thickness","value","thick","thickness"),w("trim","brep","trim-out","brep"),w("thick","brep","thick-out","brep")])
PORTS=["patch_low","patch_high","plane_low","plane_high"]
def split_fixture():
    pos=lambda i,j:[4*i,4*j,[2,7,10][i]+(1+i)*[0,3,1][j]]
    def point(i,j):
        q=pos(i,j) if j!=1 else [(a+2*b+c)*.25 for a,b,c in zip(pos(i,0),pos(i,1),pos(i,2))]
        return [q[0]-4,q[2]-8,2-q[1]]
    nodes=[n("section"+str(j),"nurbs.curve_high_degree",[20,20+j*205],{"points_json":S(json.dumps([point(i,j) for i in range(3)])),"weights_json":S("[1,0.5,1]"),"degree":I(2)}) for j in range(3)]
    nodes.extend([n("sections","list.collect_curves",[320,160]),n("roof","nurbs.loft",[600,160]),n("plane","solid.plane",[600,470],{"width":F(8),"depth":F(16)}),n("split","nurbs.split_surfaces",[900,260])])
    nodes.extend(sink("out-"+port,[1210+(i//2)*280,40+(i%2)*650]) for i,port in enumerate(PORTS))
    wires=[w("section"+str(j),"curve","sections","c"+str(j)) for j in range(3)]+[w("sections","curves","roof","curves"),w("roof","brep","split","patch"),w("plane","geometry","split","plane")]+[w("split",port,"out-"+port,"brep") for port in PORTS]
    return graph("Four exact weighted-patch and plane split outputs",nodes,wires)
class SurfaceWorkbench(Workbench):
    def measure(self,expected_volume,count,open_count=0):
        mark=self.page.evaluate("nativeCalls.length");self.issue("Volume")
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call["reply"]["result"]["report"]
        assert report["rootCount"]==count and not report["skipped"],report
        metric=report["totals"]["volumeM3"]
        if expected_volume is None:assert metric["method"]=="not_applicable",metric
        elif "value" in metric:assert abs(metric["value"]-expected_volume)<1e-7,metric
        else:assert metric["lower"]<=expected_volume<=metric["upper"],metric
        assert report["coverage"]["volumeM3"]["notApplicable"]==open_count,report["coverage"]
        dump(self.out/"quantity-native-reply.json",call)
        self.page.locator('aside[aria-label="Native quantity report"]').get_by_role("button",name="Close quantity report").click()
        return report
def check_preview(work,r,pins,name):
    assert r["exactBlueprint"]["complete"] and not r["diagnostics"] and not r["curves"]
    assert set((p["node"],p["port"]) for p in r["exactBlueprint"]["pins"] if p["status"]=="ready")==set(pins),r["exactBlueprint"]["pins"]
    assert len(r["meshes"])==len(pins)
    for m in r["meshes"]:
        assert m["positions"] and len(m["positions"])==len(m["normals"]) and len(m["indices"])%3==0
    work.count(0);work.no_mutation();work.fit();pixels=work.visible_pixels();assert pixels>25
    work.canvas.screenshot(path=str(work.out/(name+"-viewport.png")));dump(work.out/(name+"-worker.json"),r)
    return pixels
def thick_range(r):
    row=meshes_for(r,"thick");assert len(row)==1
    q=[(p[1]-.23)*(-SN)+(p[2]-.75)*CS for p in row[0]["positions"]]
    return [min(q),max(q)]
def topology(body):
    maps={k:{r["id"]:r for r in body[k]} for k in ["shells","faces","loops","coedges","edges","vertices"]}
    assert all(maps[k] and len(maps[k])==len(body[k]) for k in maps)
    assert len(body["shells"])==1 and set(body["shells"][0]["faces"])==set(maps["faces"])
    for f in body["faces"]:assert f["outer_loop"] in maps["loops"] and all(k in maps["loops"] for k in f["inner_loops"])
    for l in body["loops"]:assert all(k in maps["coedges"] for k in l["coedges"])
    for e in body["edges"]:assert e["start"] in maps["vertices"] and e["end"] in maps["vertices"]
    for c in body["coedges"]:
        assert c["edge"] in maps["edges"]
        if body["shells"][0]["kind"]=="open":assert c["twin"] is None
        else:
            t=maps["coedges"][c["twin"]];assert t["twin"]==c["id"] and t["edge"]==c["edge"] and t["orientation"]!=c["orientation"]
    return {k:len(v) for k,v in maps.items()}
def run(browser,a,name):
    g=trim_fixture() if name=="trim-thick" else split_fixture();wires=g["wires"];g["wires"]=[];out=Path(a.evidence)/name;out.mkdir(parents=True,exist_ok=True)
    work=SurfaceWorkbench(browser,a.url,g,a.locale=="zh",out);is_trim=name=="trim-thick";pins=[("trim","brep"),("thick","brep")] if is_trim else [("split",p) for p in PORTS]
    progress={"head":a.head,"tree":a.tree,"scope":"physical mouse wiring; real native worker/Bake/volume/cold; no mesh injection","stages":[]}
    def stage(k,v):progress["stages"].append({"stage":k,"details":v});dump(out/"progress.json",progress);print("P0_SURFACE",name,k,json.dumps(v,ensure_ascii=False),flush=True)
    try:
        expand_canvas(work)
        for wire in wires:work.wire(wire["from_node"],wire["from_pin"],wire["to_node"],wire["to_pin"])
        pointer=work.page.evaluate("trustedLoftPointer");assert sum(x["trusted"] and x["kind"]=="pin" for x in pointer)>=len(wires)
        stage("physical-wires",{"count":len(wires),"trusted":pointer})
        hidden=work.build(0,[]);assert hidden["exactBlueprint"]["pins"]==[]
        stage("intentional-hidden-outputs",{"meshes":0,"pins":0,"no_cad_write":True})
        for source in (["trim","thick"] if is_trim else ["split"]):
            work.eye(source,True)
        r=work.build(len(pins),[]);stage("first-preview",{"pixels":check_preview(work,r,pins,"first")});work.preview_only_save()
        if is_trim:
            before=thick_range(r);assert all(abs(a-b)<2e-5 for a,b in zip(before,[-.5,0.])),before
            auto=work.page.locator(".bp-toolbar").get_by_role("switch",name=work.t("Auto-Eval","自动求值"),exact=True);auto.click();expect(auto).to_have_attribute("aria-checked","true")
            field=work.node("thickness").locator(".bp-num-input--slider");expect(field).to_have_value("0.5");mark=work.page.evaluate("curveReceipts.length")
            field.click();field.press("Control+a");field.type("-0.5");field.press("Enter");expect(field).to_have_value("-0.5")
            work.page.wait_for_function("m=>curveReceipts.slice(m).some(r=>r.exactBlueprint?.complete&&r.meshes.length===2)",arg=mark,timeout=120000)
            # The UI may emit transient evals; wait for the actual changed sign.
            deadline=time.monotonic()+120;after=None
            while time.monotonic()<deadline:
                candidate=work.page.evaluate("m=>curveReceipts.slice(m).filter(r=>r.exactBlueprint?.complete&&r.meshes.length===2).at(-1)",mark)
                if candidate and all(abs(a-b)<2e-5 for a,b in zip(thick_range(candidate),[0.,.5])):after=candidate;break
                time.sleep(.25)
            assert after,"signed Auto-Eval did not publish the opposite thickness"
            stage("signed-native-slider",{"before":before,"after":thick_range(after),"pixels":check_preview(work,after,pins,"negative")});work.preview_only_save()
        work.bake_and_reopen(len(pins),5.5 if is_trim else None,[(node,-1) for node,port in pins],1 if is_trim else 4)
        saved=json.loads((out/"redo-native-before-cold.tomo3d.json").read_text());cold=json.loads((out/"cold.tomo3d.json").read_text())
        assert saved["kernelCheckpoint"]==cold["kernelCheckpoint"]
        bodies=[json.loads(b) for b in project_bodies(saved)];bake=json.loads((out/"bake-native-reply.json").read_text())["request"]["blueprint"]["outputs"]
        assert {(o["node"],o["port"]) for o in bake}==set(pins) and {b["id"] for b in bodies}=={o["body"] for o in bake}
        if is_trim:
            (sheet,)= [b for b in bodies if b["shells"][0]["kind"]=="open"];(solid,)=[b for b in bodies if b["shells"][0]["kind"]=="outer"]
            assert len(sheet["vertices"])==8 and len(sheet["edges"])==8 and len(sheet["faces"])==1 and len(sheet["faces"][0]["inner_loops"])==1
            assert len(solid["vertices"])==16 and len(solid["edges"])==24 and len(solid["faces"])==10 and sum(len(f["inner_loops"])==1 for f in solid["faces"])==2
            stage("native-open-hole-and-closed-solid",{"sheet":topology(sheet),"solid":topology(solid)})
        else:
            assert all(b["shells"][0]["kind"]=="open" and len(b["vertices"])==4 and len(b["edges"])==4 and len(b["faces"])==1 for b in bodies)
            assert sum(b["faces"][0]["surface"]["kind"]=="nurbs_surface" for b in bodies)==2
            seams=[]
            for body in bodies:
                candidates={json.dumps(e["curve"],sort_keys=True) for e in body["edges"] if e["curve"]["kind"]=="nurbs_curve" and len(e["curve"]["curve"]["control_points"])==3 and all(abs(p["pos"]["z"])<1e-9 for p in e["curve"]["curve"]["control_points"])}
                seams.append(candidates)
            common=set.intersection(*seams);assert len(common)==1,seams
            seam=json.loads(common.pop());assert [p["weight"] for p in seam["curve"]["control_points"]]==[1,.5,1]
            stage("native-four-distinct-ports-shared-rational-master",{"topology":[topology(b) for b in bodies],"seam":seam})
        assert not work.errors and not work.page.evaluate("quantityObserverErrors")
        dump(out/"all-native-receipts.json",work.page.evaluate("nativeCalls"));dump(out/"worker-wire-packets.json",work.page.evaluate("quantityWorkerPackets"))
        stage("PASS",{"physical_wires":len(wires),"one_native_bake":True,"cold_checkpoint_sha":sha(saved["kernelCheckpoint"].encode()),"preview_writes":0})
    except BaseException as e:
        stage("FAIL",str(e))
        try:dump(out/"failure-native-receipts.json",work.page.evaluate("nativeCalls"));dump(out/"failure-worker-packets.json",work.page.evaluate("quantityWorkerPackets"));work.page.screenshot(path=str(out/"failure.png"))
        except Exception:pass
        raise
    finally:work.page.close()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("url");p.add_argument("--chromium",required=True);p.add_argument("--evidence",required=True);p.add_argument("--head",required=True);p.add_argument("--tree",required=True);p.add_argument("--locale",choices=["zh","en"],default="zh");p.add_argument("--case",choices=["both","trim-thick","split-four"],default="both");a=p.parse_args()
    assert a.head=="4edfe439104acfc972731705f518399f8d538698" and a.tree=="42fffc57fabc01c1759e6f02e4403493d4019572";assert a.url.startswith("http://127.0.0.1:");expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            for name in ["trim-thick","split-four"] if a.case=="both" else [a.case]:run(browser,a,name)
        finally:browser.close()
