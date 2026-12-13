import { beginBlockBatch } from "./blockBatch";
import { describe,expect,it } from "vitest";
import { DoubleSide,Mesh,MeshBasicMaterial,BufferGeometry,Float32BufferAttribute,Raycaster,Vector3 } from "three";
import { serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject } from "../core/projectIO";
import { meshesToObj } from "../core/geometry/cadIo";
import type { TriMeshData,GumballTransformDelta } from "../types/blueprint";
import { stageBlockPlacement } from "./blockPlacement";

const delta:GumballTransformDelta={mode:"rotate",pivot:[3,2,0],rotateDeg:[0,0,90],scale:[1,1,1],translate:[0,0,0]};
function fixture(){
  const frame=(id:string,x:number,y:number):TriMeshData=>({
    id,name:"Window",layer:"Default",color:[50,60,70],
    positions:[[x,y,0],[x+2,y,0],[x+2,y+1,0],[x,y+1,0]],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],
    indices:[0,1,2,0,2,3],edges:[[x,y,0],[x+2,y,0]],roughness:.25,
  });
  const basePoint:[number,number,number]=[1,2,0];
  return {
    blocks:[{name:"W",basePoint,meshes:[frame("definition",1,2)],curves:[]}],
    meshes:[frame("a",0,0),frame("b",7,2),frame("c",14,0)],
    blockInstances:["a","b","c"].map((id,i)=>({
      id:"i"+id,objectIds:[id],insertion:[i*7,i===1?2:0,0] as [number,number,number],angleDeg:0,scale:1,blockName:"W",
    })),
  };
}
describe("D2: whole mesh block on v2 placement",()=>{
  it("rotates the middle window around an outside pivot, reopens, picks and exports it exactly once",()=>{
    const before=fixture(), saved=JSON.stringify(before);
    const r=stageBlockPlacement(before,"ib",delta);
    if(!r.ok) throw Error(r.error);
    expect(JSON.stringify(before)).toBe(saved);
    for(const i of [0,2]){
      expect(r.next.meshes[i]).toBe(before.meshes[i]);
      expect(r.next.blockInstances[i]).toBe(before.blockInstances[i]);
    }
    r.next.blockInstances[1]!.insertion.forEach((v,i)=>expect(v).toBeCloseTo([3,6,0][i]!,12));
    const loaded=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict(r.next));
    if(!loaded.ok) throw Error(loaded.error);
    const p=loaded.project;
    const mesh=p.meshes.find(m=>m.id==="b")!;
    const expected=[[3,6,0],[3,8,0],[2,8,0],[2,6,0]];
    const error=Math.max(...mesh.positions.flatMap((pt,i)=>pt.map((v,j)=>Math.abs(v-expected[i]![j]!))));
    expect(error).toBeLessThan(1e-12);
    const exported=meshesToObj([mesh]).split("\n").filter(l=>l.startsWith("v ")).map(l=>l.split(" ").slice(1).map(Number));
    expect(exported).toEqual(expected);
    const ray=new Raycaster(new Vector3(2.25,7,5),new Vector3(0,0,-1));
    const hits=p.meshes.filter(m=>{
      const geometry=new BufferGeometry().setAttribute("position",new Float32BufferAttribute(m.positions.flat(),3)).setIndex(m.indices);
      const material=new MeshBasicMaterial({side:DoubleSide});
      const hit=ray.intersectObject(new Mesh(geometry,material)).length>0;
      material.dispose();geometry.dispose();return hit;
    });
    expect(hits.map(m=>m.id)).toEqual(["b"]);
    const again=stageBlockPlacement({...p,blocks:p.blocks!,blockInstances:p.blockInstances!},"ib",{...delta,rotateDeg:[0,0,-90]});
    if(!again.ok) throw Error(again.error);
    again.next.meshes[1]!.positions.flat().forEach((v,i)=>expect(v).toBeCloseTo(before.meshes[1]!.positions.flat()[i]!,12));
    console.log("ib external-pivot corner max error",error);
  });
  it("scales around an external pivot with a translation and preserves overrides",()=>{
    const scene=fixture();
    const r=stageBlockPlacement(scene,"ib",{...delta,scale:[2,2,2],rotateDeg:[0,0,0],translate:[1,2,3]});
    if (!r.ok) throw Error(r.error);
    expect(r.next.blockInstances[1]).toMatchObject({scale:2,insertion:[12,4,3]});
    expect(r.next.meshes[1]!.roughness).toEqual(.25);
    expect(r.next.meshes[1]!.edges).toEqual([[12,4,3],[16,4,3]]);
    expect(r.next.blocks).toBe(scene.blocks);
  });
  it("keeps unexplained world data, wrong ownership, locks and unsupported transforms unchanged",()=>{
    for(const corrupt of ["corners","edges","member","mixed","duplicate","angle"]){
      const doc=fixture();
      if(corrupt==="corners") doc.meshes[1]!.positions[0]![0]+=0.2;
      if(corrupt==="edges") doc.meshes[1]!.edges=[];
      if(corrupt==="member") doc.blockInstances[1]!.objectIds=["missing"];
      if(corrupt==="mixed") doc.blockInstances[1]!.objectIds.push("a");
      if(corrupt==="duplicate") doc.blockInstances[2]!.objectIds=["b"];
      if(corrupt==="angle") doc.blockInstances[1]!.angleDeg=45;
      const before=JSON.stringify(doc);
      expect(stageBlockPlacement(doc,"ib",delta).ok).toBe(false);
      expect(JSON.stringify(doc)).toBe(before);
    }
    expect(stageBlockPlacement(fixture(),"ib",delta,new Set(["b"])).ok).toBe(false);
    for(const extra of [{scale:[1,2,3]},{scale:[-1,1,1]},{copy:true},{rotateDeg:[90,0,0]},{scaleMatrix:[1,0,0,0,1,0,0,0,2]}])
      expect(stageBlockPlacement(fixture(),"ib",{...delta,...extra} as GumballTransformDelta).ok).toBe(false);
  });
});

describe("Gumball: several independent whole mesh blocks",()=>{
  function setup() {
    const {meshes,blocks,blockInstances}=fixture();
    const ctx={session:{},revision:5,scene:{blocks,blockInstances,sceneMeshes:meshes,sceneCurves:[]},unavailable:new Set<string>()};
    const ids=["a","b"];
    const results:Array<Pick<typeof ctx.scene,"sceneMeshes"|"blockInstances">>=[];
    const errors:string[]=[];
    const finish=beginBlockBatch(ids,ctx,()=>({...ctx,ids:[...ids].reverse()}),p=>results.push(p),e=>errors.push(e));
    return {ctx,results,errors,finish};
  }
  it("moves both insertions about one external pivot in one patch, without the third",()=>{
    const {ctx,results,finish}=setup();
    const original=structuredClone(ctx.scene);
    expect(finish(delta)).toBe(true);
    expect(finish(delta)).toBe(false);
    expect(results).toHaveLength(1);
    expect(ctx.scene).toEqual(original);
    const patch=results[0]!;
    expect(patch.blockInstances[0]!.insertion[0]).toBeCloseTo(5);
    expect(patch.blockInstances[1]!.insertion[1]).toBeCloseTo(6);
    expect(patch.blockInstances[2]).toBe(ctx.scene.blockInstances[2]);
    expect(patch.sceneMeshes[2]).toBe(ctx.scene.sceneMeshes[2]);
  });
  it("leaves both untouched on second-owner failure or unsupported scale",()=>{
    for(const mode of ["locked","stale","multi","nonuniform","negative","tilt","mixed"]){
      const {ctx,results,errors,finish}=setup();
      const second=ctx.scene.blockInstances[1]!;
      const input=structuredClone(delta);
      if(mode==="locked") ctx.unavailable.add("b");
      if(mode==="stale") second.insertion[1]+=1;
      if(mode==="multi") {second.objectIds.push("c");ctx.scene.blockInstances.pop();}
      if(mode==="nonuniform") input.scale=[1,2,1];
      if(mode==="negative") input.scale=[-1,-1,-1];
      if(mode==="tilt") input.rotateDeg[0]=10;
      if(mode==="mixed") ctx.scene.blockInstances.splice(1,1);
      const original=structuredClone(ctx.scene);
      expect(finish(input)).toBe(false);
      expect(errors).toHaveLength(1);
      expect(results).toHaveLength(0);
      expect(ctx.scene).toEqual(original);
    }
  });
});
