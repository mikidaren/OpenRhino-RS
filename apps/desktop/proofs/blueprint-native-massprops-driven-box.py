#!/usr/bin/env python3
"""Real browser witness: native quantities feed a parametric solid and show truthful units."""
import argparse
import json
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect,sync_playwright

base=runpy.run_path(str(Path(__file__).with_name("blueprint-native-curve-edit-surfaces.py")))
Workbench=base["Workbench"];near=base["near"];bounds=base["bounds"];meshes_for=base["meshes_for"];project_bodies=base["project_bodies"]
def fixture():
    return json.loads(Path(__file__).with_name("fixtures").joinpath("native-massprops-driven-box.orbp").read_text())

class Work(Workbench):
    def __init__(self,*args):
        super().__init__(*args)
        handle=self.page.locator(".split-handle")
        if handle.is_visible():
            bb=handle.bounding_box();x=bb["x"]+bb["width"]/2;y=bb["y"]+bb["height"]/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            self.page.get_by_role("button",name="全图缩放",exact=True).click()
    def set_slider(self,node,value):
        control=self.node(node).locator(".bp-num-input--slider");control.fill(str(value));control.press("Enter")
    def report(self,h,density):
        r=self.build(2,[])
        reports=r["exactBlueprint"]["massPropertiesReports"];assert len(reports)==1
        row=reports[0]["rows"][0];assert reports[0]["node"]=="mass" and len(reports[0]["rows"])==1
        near(row["volumeM3"]["value"],6*h);near(row["areaM2"]["value"],12+10*h)
        near(row["massKg"]["value"],6*h*density);near(row["densityKgM3"],density)
        assert row["centroidM"]==[10,20,30],row
        (target,)=meshes_for(r,"target");box=bounds(target["positions"]);near(box[1][0]-box[0][0],h)
        (source,)=meshes_for(r,"source");b=bounds(source["positions"]);near(b[1][2]-b[0][2],h)
        comp=self.node("mass");expect(comp.locator("[data-bp-mass-report]")).to_have_attribute("data-bp-mass-report","ready")
        for pin,value,unit in [("volume",6*h,"m³"),("area",12+10*h,"m²"),("surface_area",12+10*h,"m²"),("mass",6*h*density,"kg")]:
            expect(comp.locator(f'[data-bp-quantity="{pin}"]')).to_have_text(f"{value} {unit}")
        for pin in ["centroid","center","center_of_mass"]:
            expect(comp.locator(f'[data-bp-quantity="{pin}"]')).to_have_text("(10, 20, 30) m")
        (self.out/f"native-h{h}-d{density}.json").write_text(json.dumps(r))
        self.fit();self.page.screenshot(path=str(self.out/f"preview-h{h}-d{density}.png"));return r
def main(w):
    w.hover_help("mass",".bp-node__title","原生 B-Rep","kg/m³")
    for wire in fixture()["wires"]:w.wire(wire["from_node"],wire["from_pin"],wire["to_node"],wire["to_pin"])
    r0=w.report(4,1000);w.set_slider("height",5);r1=w.report(5,1000)
    w.set_slider("density",2400);r2=w.report(5,2400)
    assert meshes_for(r1,"source")==meshes_for(r2,"source") and meshes_for(r1,"target")==meshes_for(r2,"target")
    w.eye("mass",False);hidden=w.build(2,[]);assert not hidden["exactBlueprint"].get("massPropertiesReports")
    expect(w.node("mass").locator("[data-bp-mass-report]")).to_have_count(0)
    w.eye("mass",True);w.report(5,2400)
    w.bake_and_reopen(2,50,[("source",-1),("target",-1)])
    p=json.loads((w.out/"redo-native-before-cold.tomo3d.json").read_text());assert len(project_bodies(p))==2
    cold=json.loads((w.out/"cold.tomo3d.json").read_text())
    assert cold["kernelCheckpoint"]==p["kernelCheckpoint"] and cold["projectMetadata"]["blueprint"]==p["projectMetadata"]["blueprint"]
    (w.out/"all-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
    print(json.dumps(dict(case="mass-properties-native",volumeM3=[24,30],areaM2=[52,62],densityKgM3=[1000,2400],massKg=[24000,30000,72000],targetWidthM=[4,5],worldCentroidM=[10,20,30],densityGeometryUnchanged=True,readOnlyReport=True,atomicBakeAndColdReopen=True)),flush=True)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("url");p.add_argument("--evidence",required=True);p.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH","/tmp/chromium"));a=p.parse_args()
    assert urlsplit(a.url).hostname in ["127.0.0.1","localhost","::1"]
    expect.set_options(timeout=120000);out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]);w=None
        try:
            graph=fixture();graph["wires"]=[];w=Work(b,a.url,graph,True,out);main(w)
        except Exception:
            if w:w.page.screenshot(path=str(out/"actual-failure.png"));(out/"actual-failure-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
            raise
        finally:b.close()
