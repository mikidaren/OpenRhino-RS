import {it,expect} from "vitest";
import {isNativeSubDEdit,stageNativeSubDEdit} from "./nativeSubDEdit";
import {resolveCommandInput} from "../rhino/commands";
import {subdCageToMesh, subdivisionEdgeKey as key,type SubDCage} from "../core/geometry/subd";

function plate(x:number):SubDCage {
 return {name:"Plate",layer:"Default",color:[160,160,160],smooth:false,level:2,
  vertices:[[x,0,0],[x+1,0,0],[x+1,1,0],[x,1,0]],faces:[[0,1,2,3]],creases:[[0,1]]};
}
const A=plate(0),B=plate(1.2);
const edge=(meshId:string,a:number,b:number)=>({meshId,controlComponent:{kind:"edge" as const,vertices:[a,b] as [number,number]}});
const pair=[edge("left",1,2),edge("right",3,0)];
const sources=new Map([["left",A],["right",B]]);
async function stitch(args="",entries=pair,cages=sources){
 const parsed=resolveCommandInput("Stitch "+args)!;
 if(!isNativeSubDEdit(parsed.spec.name))throw Error("Stitch rejects authored picks");
 return stageNativeSubDEdit(parsed.spec.name,parsed.options,entries,cages);
}
it("actually welds the two chosen edges across a gap, without a connector face",async()=>{
 const r=await stitch();
 if(!r.ok)throw Error(r.message);
 expect(r.nextCages.size).toBe(1);
 const c=r.nextCages.get("left")!;
 expect(c.faces).toHaveLength(2);expect(c.vertices).toHaveLength(6);
 expect(c.vertices[1]).toEqual([1.1,0,0]);expect(c.vertices[2]).toEqual([1.1,1,0]);
 expect(c.faces[1]).toEqual([1,4,5,2]);
 expect(c.creases).toEqual([[0,1],[1,4]]);
 expect(A.vertices[1]![0]).toBe(1);expect(B.vertices[0]![0]).toBe(1.2);
});
it("respects pick order, not control index order",async()=>{
 for(const [args,x] of [["First",1],["Location=Second",1.2],["Location=Average",1.1]] as const){
   const r=await stitch(args,[edge("left",2,1),edge("right",0,3)]);
   if(!r.ok)throw Error(r.message);
   expect(r.nextCages.get("left")!.vertices[1]![0]).toBe(x);
 }
 const reversed=await stitch("First",[...pair].reverse());
 if(!reversed.ok)throw Error(reversed.message);
 expect(reversed.nextCages.get("right")!.vertices[0]![0]).toBe(1.2);
});
it("will not combine whole objects, multiple edges, or arbitrary tolerance matches",async()=>{
 for(const picks of [[],pair.slice(0,1),[...pair,edge("left",2,3)],[edge("left",0,1),edge("left",2,3)]])
   expect((await stitch("",picks)).ok).toBe(false);
 expect((await stitch("Tolerance=5")).ok).toBe(false);
 await expect(stitch("Location=Guess")).rejects.toThrow();
});
it("rejects ambiguous or opposite normals, diagonal picks, inverted edits and non-manifold fans",async()=>{
 for(const b of [
   {...B,faces:[[0,3,2,1]]},
   {...B,faces:[[0,1,2,3],[0,3,1]]},
   {...B,faces:[[0,1,2,3],[0,4,5]],vertices:[...B.vertices,[1,1,1],[1,2,1]] as SubDCage["vertices"]},
   {...B,faces:[[0,1,2,3],[0,1,2,3]]},
   plate(-1.2),
 ]){
   await expect(stitch("First",pair,new Map([["left",A],["right",b]]))).rejects.toThrow();
 }
 await expect(stitch("",[edge("left",0,2),edge("right",3,0)])).rejects.toThrow();
});
it("rejects attribute loss and conflicting layers or materials",async()=>{
 const one=subdCageToMesh(A,"left"), two=subdCageToMesh(B,"right");
 for(const change of [{layer:"other"},{roughness:.1},{opacity:.5},{vertexColors:[[1,2,3] as [number,number,number]]}]){
   await expect(stageNativeSubDEdit("Stitch",{},pair,sources,[one,{...two,...change}])).rejects.toThrow();
 }
 expect((await stageNativeSubDEdit("Stitch",{},pair,sources,[one,two])).ok).toBe(true);
});
it("remaps finite sharpness and deduplicates opposing hard seam tags",async()=>{
 const a=structuredClone(A), b=structuredClone(B);
 a.creases=[[1,2]];b.creases=[[0,3]];
 b.vertices.push([3,0,0],[3,1,0]);b.faces.push([1,4,5,2]);b.softCreases=[[1,2,.5,3]];
 const r=await stitch("Average",pair,new Map([["left",a],["right",b]]));
 if(!r.ok)throw Error(r.message);
 const c=r.nextCages.get("left")!;
 expect(c.creases!.map(e=>key(...e))).toEqual([key(1,2)]);
 expect(c.softCreases).toEqual([[4,5,.5,3]]);
 expect(c.faces).toEqual([[0,1,2,3],[1,4,5,2],[4,6,7,5]]);
 expect(b.softCreases).toEqual([[1,2,.5,3]]);
});
it("preserves compatible first-cage material tags and rejects distinct ones",async()=>{
 const a={...A,materialId:"silver",roughness:.3}, b={...B,materialId:"silver",roughness:.3};
 const r=await stitch("",pair,new Map([["left",a],["right",b]]));
 if(!r.ok)throw Error(r.message);
 expect(r.nextCages.get("left")).toMatchObject({materialId:"silver",roughness:.3});
 await expect(stitch("",pair,new Map([["left",a],["right",{...b,materialId:"glass"}]]))).rejects.toThrow();
});
