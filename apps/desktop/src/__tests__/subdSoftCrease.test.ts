import { describe, expect, it } from "vitest";
import { cloneSubDCage, setSubDControlEdgeCrease, subdivideOnce, subdCageToMesh, type SubDCage } from "../core/geometry/subd";
import { setSubDSoftCrease } from "../core/geometry/subdSoftCrease";
import { insertSubDEdgeRing } from "../core/geometry/subdInsertEdge";
import { deleteSubDFaces } from "../core/geometry/subdDeleteFaces";
import { serializeOpenRhinoProject, deserializeOpenRhinoProject, buildOpenRhinoProject } from "../core/projectIO";

const roof: SubDCage = {
  vertices: [[0,0,0],[1,0,0],[2,0,0],[0,1,2],[1,1,2],[2,1,2],[0,2,0],[1,2,0],[2,2,0]],
  faces: [[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]],
  smooth:true,level:2,name:"Roof",layer:"Shell",color:[90,120,150],
};
const edges = [[3,4],[4,5]] as const;
function weighted(weight:number | readonly [number,number]) {
  const r = setSubDSoftCrease(roof,edges,weight);
  if(!r.ok) throw new Error(r.error);
  return r.cage;
}
describe("finite crease weight on authored SubD edges",()=>{
  it("biases the shared control point and edge point, not just a display flag",()=>{
    const ids = new Map<string,number>();
    const half = subdivideOnce(weighted(12.5),ids);
    const edge = ids.get("3_4")!;
    const smooth = subdivideOnce(roof);
    expect(half.vertices[edge]![2]).toBeCloseTo((smooth.vertices[edge]![2]+2)/2);
    expect(half.vertices[4]![2]).toBeCloseTo((smooth.vertices[4]![2]+2)/2);
    expect(half.softCreases).toBeUndefined();
    expect(weighted(0)).toBe(roof);
    expect(roof.softCreases).toBeUndefined();
    expect(subdCageToMesh(weighted(30),"x").positions).not.toEqual(subdCageToMesh(weighted(50),"x").positions);
  });
  it("keeps 100% finite; after four steps the next smooth step rounds the ridge",()=>{
    let c = weighted(100);
    expect(c.creases).toBeUndefined();
    for(let i=1;i<=4;i++){
      c = subdivideOnce(c);
      expect(c.vertices[4]![2]).toBeCloseTo(2);
      if(i<4) expect(c.softCreases![0]![2]).toBe(4-i);
    }
    expect(c.softCreases).toBeUndefined();
    expect(subdivideOnce(c).vertices[4]![2]).toBeLessThan(2);
  });
  it("respects oriented ramp end values, decays before splitting, and remaps authored topology edits",()=>{
    const c=weighted([0,100]);
    expect(c.softCreases).toEqual([[3,4,0,2],[4,5,2,4]]);
    const ids=new Map<string,number>();
    const step=subdivideOnce(c,ids);
    expect(step.softCreases![0]).toEqual([3,ids.get("3_4"),0,0.5]);
    const ring=insertSubDEdgeRing(c,[4,3],0.25);
    if(!ring.ok) throw new Error(ring.error);
    expect(ring.cage.softCreases![0]![3]).toBe(1.5);
    expect(deleteSubDFaces(c,[0]).cage.softCreases).toEqual([[4,5,2,4]]);
  });
  it("rejects invalid selections and interworks with Crease and RemoveCrease",()=>{
    const c=weighted(50);
    for(const p of [NaN,101,-1]) expect(setSubDSoftCrease(c,edges,p).ok).toBe(false);
    for(const e of [[[0,1]],[[0,4]],[[3,4],[0,8]],[]] as const) expect(setSubDSoftCrease(c,e,25).ok).toBe(false);
    expect(setSubDSoftCrease(c,[[3,4],[5,4]],[10,40]).ok).toBe(false);
    const hard=setSubDControlEdgeCrease(c,[[4,3]],true);
    if(!hard.ok) throw new Error(hard.error);
    expect(hard.cage.softCreases).toEqual([[4,5,2,2]]);
    expect(setSubDSoftCrease(hard.cage,edges,10).ok).toBe(false);
    const clear=setSubDControlEdgeCrease(hard.cage,edges,false);
    if(!clear.ok) throw new Error(clear.error);
    expect(clear.changed).toBe(2);
    expect(clear.cage.softCreases).toBeUndefined();
    expect(c.softCreases).toHaveLength(2);
  });
  it("round-trips variable sharpness, clones independently and drops malformed cages only",()=>{
    const cage=weighted([10,90]);
    const mesh=subdCageToMesh(cage,"roof");
    const data={meshes:[mesh],subdCages:[{meshId:mesh.id,cage}]};
    const loaded=deserializeOpenRhinoProject(serializeOpenRhinoProject(data));
    if(!loaded.ok) throw new Error(loaded.error);
    expect(loaded.project.subdCages![0]!.cage.softCreases).toEqual(cage.softCreases);
    expect(cloneSubDCage(cage).softCreases![0]).not.toBe(cage.softCreases![0]);
    for(const softCreases of [[[0,4,1,1]],[[3,4,5,0]],[[3,4,1,1],[4,3,2,2]]] as const){
      const bad=buildOpenRhinoProject({...data,subdCages:[{meshId:mesh.id,cage:{...cage,softCreases:softCreases.map(e=>[...e])}}]});
      expect(bad.subdCages).toEqual([]);
      expect(bad.meshes).toEqual([mesh]);
    }
  });
});
