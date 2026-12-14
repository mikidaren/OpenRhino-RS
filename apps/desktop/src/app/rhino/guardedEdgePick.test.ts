import {expect,it,vi} from "vitest";
import {createSubDPlaneCage,subdCageToMesh} from "../../core/geometry/subd";
import type {SubObjectSelection} from "../../types/blueprint";
import {GuardedEdgePick} from "./guardedEdgePick";
import {moveSubDGuarded} from "./moveSubDGuarded";

const cage=createSubDPlaneCage(12,8,4,2);
const mesh=subdCageToMesh(cage,"roof");
const pick=(a:number,b:number,id=mesh.id):SubObjectSelection=>({
  meshId:id,kind:"edge",controlComponent:{kind:"edge",vertices:[a,b]},
  vertexIndices:[],triangleIndices:[],normal:[0,0,1],centroid:[0,0,0],area:0,
});
const delta="Delta=0,0,450mm";
function begin(raw=delta){
  const submit=vi.fn((args:string)=>moveSubDGuarded(args,cage,mesh,"m",false));
  const session=new GuardedEdgePick(mesh.id,cage,raw,"m",false,submit);
  return {session,submit};
}
it("uses the exact scripted displacement test after ordered pointer picks and correction",()=>{
  const {session:s,submit}=begin();
  s.pick(pick(2,3));s.pick(pick(9,4));s.pick(pick(9,14));
  expect(s.items.map(p=>p.chainSeed)).toEqual([true,false,false]);
  s.back();expect(s.items).toHaveLength(2);
  s.pick(pick(14,9));expect(submit).not.toHaveBeenCalled();
  s.accept();
  const result=submit.mock.results[0].value;
  expect(result.max).toBeCloseTo(0.0703125,12);
  expect(result.samples).toBe(9);expect(result.next).toBeUndefined();
  const far=begin();
  for(const e of [pick(1,2),pick(14,9),pick(4,9)]) far.session.pick(e);
  far.session.accept();expect(far.submit.mock.results[0].value.next.cage.vertices[1][2]).toBe(0.45);
});
it("never accepts a partial order, wrong owner, repeated segment, branch, interior or unknown edge",()=>{
  for(const bad of [pick(4,9,"other"),pick(4,9),pick(9,8),pick(1,2),pick(20,21),pick(0,5),null]){
    const {session:s,submit}=begin();
    s.pick(pick(1,2));s.pick(pick(4,9));
    expect(()=>s.pick(bad)).toThrow();
    expect(submit).not.toHaveBeenCalled();
  }
  const {session,submit}=begin();session.pick(pick(2,3));
  expect(()=>session.accept()).toThrow();expect(submit).not.toHaveBeenCalled();
  for(const raw of ["","Delta=0,0,0",delta+" CheckOnly=maybe",delta+" Edge=1:2"]) expect(()=>begin(raw)).toThrow();
});
