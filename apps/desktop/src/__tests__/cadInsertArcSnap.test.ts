import { expect, it } from "vitest";
import { cadDocumentToScene, exportSceneToDxf, parseDxfText } from "../cad/tomoCad";
import { buildSnapCandidates } from "../viewport/osnap";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { whatCurveLabel } from "../rhino/circularSamples";

const example = (scale: number[], extrusion: number[] = []) => {
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"DOOR",10,1000,20,1000,30,100,
    0,"ARC",8,"0",10,1000,20,1000,30,100,40,1100,50,0,51,90,...extrusion,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"PLAN",2,"DOOR",10,10000,20,20000,30,3000,41,scale[0],42,scale[1],43,scale[2],50,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  return cadDocumentToScene(doc, { curveSegments:32 }).curves[0];
};
const snaps = (curve: ReturnType<typeof example>) => buildSnapCandidates([], [curve], new Set());

it("keeps the nonuniform arc path but does not offer a fake Circle center", () => {
  const curve = example([2,3,2]);
  expect(curve.kind).toBe("Arc");
  expect(curve.cadNonCircularArc).toBe(true);
  expect(curve.closed).toBe(false);
  expect(curve.points).toHaveLength(33);
  expect(curve.points[0]).toEqual({x:10,y:22.2,z:3});
  expect(curve.points[32]).toEqual({x:6.7,y:20,z:3});
  expect(curve.points[16].x).toBeCloseTo(10 - 3.3 * Math.SQRT1_2, 12);
  expect(curve.points[16].y).toBeCloseTo(20 + 2.2 * Math.SQRT1_2, 12);
  const candidates = snaps(curve);
  expect(candidates.filter(c => c.kind === "End")).toHaveLength(2);
  expect(candidates.filter(c => c.kind === "Mid")).toHaveLength(32);
  expect(candidates.some(c => c.kind === "Cen")).toBe(false);
  const p = deserializeTomo3DProject(serializeTomo3DProjectStrict({curves:[curve]}));
  if (!p.ok) throw Error(p.error);
  expect(p.project.curves[0]).toMatchObject(curve);
  expect(snaps(p.project.curves[0]).some(c => c.kind === "Cen")).toBe(false);
});

it.each([[2,2,3],[-2,2,3]])("retains center snap when the arc's own plane stays circular (%j)", (...scale) => {
  const curve = example(scale);
  expect(curve.kind).toBe("Arc");
  expect(curve.cadNonCircularArc).toBeUndefined();
  const center = snaps(curve).find(c => c.kind === "Cen")?.point;
  expect(center).toBeDefined();
  for (const [i, v] of [10,20,3].entries()) expect(center![i]).toBeCloseTo(v, 12);
});

it("does not mistake equal-length but nonorthogonal transformed axes for a circle", () => {
  const curve = example([1,7,5], [210,1,220,1,230,1]);
  expect(curve.kind).toBe("Arc");
  expect(curve.cadNonCircularArc).toBe(true);
  expect(snaps(curve).some(c => c.kind === "Cen")).toBe(false);
});

it("keeps What identity but does not fit a near-circular stretched arc as native ARC", () => {
  const curve = example([2,2.000000002,3]);
  expect(curve.kind).toBe("Arc");
  expect(curve.cadNonCircularArc).toBe(true);
  expect(whatCurveLabel(curve,false).type).toBe("non-circular open sampled curve");
  expect(whatCurveLabel(curve,true).type).toBe("开放采样曲线（非圆弧）");
  expect(whatCurveLabel({...curve,kind:"Polyline",cadNonCircularArc:undefined},false).type).toBe("Polyline curve");
  expect(snaps(curve).some(c => c.kind === "Cen")).toBe(false);
  const output = exportSceneToDxf({curves:[curve],meshes:[]});
  expect(parseDxfText(output).entities.map(e => e.kind)).toEqual(["LWPOLYLINE"]);
});
