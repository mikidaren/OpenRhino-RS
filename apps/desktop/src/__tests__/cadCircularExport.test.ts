import { expect, it } from "vitest";
import { cadDocumentToScene, exportSceneToDxf, parseDxfText } from "../cad/tomoCad";

function pair(nx: number, ny: number, nz: number) {
  const fields = [8,"RING",10,3000,20,1500,30,450,40,300,210,nx,220,ny,230,nz];
  const data = [0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"ARC",...fields,50,325,51,45,
    0,"CIRCLE",...fields,0,"ENDSEC",0,"EOF",""].join("\n");
  return cadDocumentToScene(parseDxfText(data));
}

it.each([[0,0,1],[0,0,-1],[0,-1,0],[3,4,5]])("round-trips native arcs and circles for %s,%s,%s", (x,y,z) => {
  const scene = pair(x,y,z);
  const doc = parseDxfText(exportSceneToDxf(scene,{unitScale:1000,insunits:4,originOffset:[200,300,400]}));
  expect(doc.entities.map(e=>e.kind)).toEqual(["ARC","CIRCLE"]);
  const saved = cadDocumentToScene(doc);
  saved.curves.forEach((c,i) => {
    expect(c.layer).toBe("RING");
    c.points.forEach((p,j) => {
      const src = scene.curves[i].points[j];
      expect(p.x).toBeCloseTo(src.x+.2,9);
      expect(p.y).toBeCloseTo(src.y+.3,9);
      expect(p.z).toBeCloseTo(src.z+.4,9);
    });
  });
});

it.each(["nonuniform","nonplanar","reorder","short","generic"])("keeps %s samples as polylines", mode => {
  const scene = pair(0,0,1);
  for(const c of scene.curves) {
    if(mode === "nonuniform") c.points.forEach(p=>{ p.x*=1.01; });
    if(mode === "nonplanar") c.points[5].z+=.00001;
    if(mode === "reorder") [c.points[2],c.points[3]]=[c.points[3],c.points[2]];
    if(mode === "short") c.points=c.points.slice(0,3);
    if(mode === "generic") c.kind="Polyline";
  }
  const doc=parseDxfText(exportSceneToDxf(scene));
  expect(doc.entities).toHaveLength(2);
  for(const e of doc.entities) expect(["POLYLINE","LWPOLYLINE"]).toContain(e.kind);
});

it("preserves the major sweep at a large survey origin without rounding the radius", () => {
  const scene = pair(0,0,1);
  const arc = scene.curves[0];
  arc.points = Array.from({length:33}, (_,i) => {
    const a = (45 + 270*i/32) * Math.PI/180;
    return {x:500000+.3*Math.cos(a), y:4500000+.3*Math.sin(a), z:.45};
  });
  scene.curves = [arc];
  const doc = parseDxfText(exportSceneToDxf(scene));
  expect(doc.entities[0].kind).toBe("ARC");
  const saved = cadDocumentToScene(doc).curves[0];
  saved.points.forEach((p,i) => {
    expect(p.x).toBeCloseTo(arc.points[i].x,8);
    expect(p.y).toBeCloseTo(arc.points[i].y,8);
    expect(p.z).toBeCloseTo(.45,9);
  });
});
