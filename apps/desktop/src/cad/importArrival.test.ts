import { expect, it } from "vitest";
import { planLastSelection } from "../app/globalSelection";
import { allocateCadIds } from "./allocateCadIds";
import { importArrival } from "./importArrival";
import { cadDocumentToScene, parseDxfText } from "./tomoCad";

function drawing() {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LINE",8,"WALL",10,40000,20,50000,30,2,11,40006,21,50000,31,2,
    0,"3DFACE",8,"SLAB",10,40000,20,50000,11,40006,21,50000,12,40006,22,50004,13,40000,23,50004,
    0,"POINT",8,"TAG",10,40007,20,50005,30,3,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  return cadDocumentToScene(parseDxfText(dxf), {centerToOrigin:false});
}

it("frames post-conversion world coordinates and resolves only the new geometry after an identical append", () => {
  const first = drawing();
  const next = allocateCadIds(first, [...first.meshes,...first.curves,...first.annotations].map(o=>o.id));
  const before = JSON.stringify(next);
  const {bounds, ...pick} = importArrival(next, []);
  expect(bounds).toEqual({min:[40000,50000,0],max:[40007,50005,3]});
  expect(JSON.stringify(next)).toBe(before);
  expect(pick).toEqual({selectedMeshIds:[next.meshes[0].id], selectedCurveIds:[next.curves[0].id]});
  const candidates = {meshes:[...first.meshes,...next.meshes],curves:[...first.curves,...next.curves],
    hiddenMeshes:[],hiddenCurves:[],lockedMeshes:[],lockedCurves:[]};
  const ids = [...pick.selectedMeshIds, ...pick.selectedCurveIds];
  expect(planLastSelection({selectedMeshIds:[],selectedCurveIds:[]},false,candidates,ids,[])?.patch).toEqual(pick);
});

it("does not select hidden or locked layers or treat a point annotation as deletable geometry", () => {
  const batch = drawing();
  const mask = {meshIds:[],curveIds:[]};
  expect(importArrival(batch, [{name:"Wall",color:[0,0,0],layerHidden:mask},
    {name:"SLAB",color:[0,0,0],layerLocked:mask}])).toEqual({
    bounds:{min:[40007,50005,3],max:[40007,50005,3]},selectedMeshIds:[],selectedCurveIds:[],
  });
  expect(importArrival({meshes:[],curves:[],annotations:[]},[]).bounds).toBeNull();
});
