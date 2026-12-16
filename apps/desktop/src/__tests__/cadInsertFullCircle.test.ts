import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { buildCurveSegments, buildSnapCandidates } from "../viewport/osnap";
import { planLastSelection } from "../app/globalSelection";
import { importArrival } from "../cad/importArrival";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";

function circle(sy:number) {
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"D",10,1000,20,1000,30,100,
    0,"CIRCLE",8,"0",10,1000,20,1000,30,100,40,1100,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"LAYOUT",2,"D",10,10000,20,20000,30,3000,41,2,42,sy,43,4,50,90,
    0,"ENDSEC",0,"EOF",""
  ].join("\n"));
  return cadDocumentToScene(doc,{curveSegments:32});
}

const center=(curve: ReturnType<typeof circle>["curves"][number]) => {
  const c=buildSnapCandidates([],[curve],new Set()).find(c=>c.kind==="Cen");
  if (!c) throw Error("Missing center");
  return c.point;
};
const error=(p:number[])=>Math.hypot(p[0]-10,p[1]-20,p[2]-3);

it.each([2,2.001,3])("keeps %s-scaled CIRCLE geometry closed with its true center", sy => {
  const batch=circle(sy), [curve]=batch.curves;
  expect(curve).toMatchObject({closed:true,kind:sy===2?"Circle":"Polyline"});
  expect(curve.points).toHaveLength(64);
  expect(curve.points[0]).toEqual({x:10,y:22.2,z:3});
  expect(curve.points[16].x).toBeCloseTo(10 - 1.1*sy,12);
  expect(curve.points[16].y).toBeCloseTo(20,12);
  expect(curve.points[32]).toEqual({x:10,y:17.8,z:3});
  expect(error(center(curve))).toBeLessThan(1e-12);
  const receipt=importArrival(batch,[]).selectedCurveIds;
  const selected=planLastSelection({selectedMeshIds:[],selectedCurveIds:[]},false,{
    meshes:[],curves:[curve],hiddenMeshes:[],hiddenCurves:[],lockedMeshes:[],lockedCurves:[],
  },receipt,[]);
  expect(selected?.patch.selectedCurveIds).toEqual([curve.id]);
  const segments=buildCurveSegments([curve]);
  expect(segments).toHaveLength(64);
  expect(segments[63].b).toEqual(segments[0].a);
  expect(segments.every(s=>s.closedCurve)).toBe(true);
  const reopened=deserializeTomo3DProject(serializeTomo3DProjectStrict({curves:[curve]}));
  if(!reopened.ok)throw Error(reopened.error);
  expect(reopened.project.curves[0]).toMatchObject(curve);
  expect(error(center(reopened.project.curves[0]))).toBeLessThan(1e-12);
});
