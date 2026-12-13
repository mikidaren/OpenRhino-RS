import {it,expect} from "vitest";
import {stageNativeSubDEdit} from "./nativeSubDEdit";
import {subdivisionEdgeKey as key,type SubDCage} from "../core/geometry/subd";
import {seamCurves} from "../core/geometry/subdSeams";

type Edge=[number,number];
// Two roof ribbons with a stepped ridge and a nonuniform plan grid.
function roof(side:number,n:number):SubDCage {
  const cage:SubDCage={name:"roof",layer:"Default",color:[120,130,140],smooth:true,level:2,vertices:[],faces:[]};
  for(let row=0;row<2;row++){
    for(let i=0;i<=n;i++){
      const inner=side===0?row===1:row===0;
      cage.vertices.push([i*i,inner?(side ? .1 : -.1):(side?4:-4),inner?[0,1,3,2,1][i]!+side*.2:0]);
    }
  }
  for(let i=0;i<n;i++)cage.faces.push([i,i+1,n+2+i,n+1+i]);
  return cage;
}
const edges=(n:number,base:number):Edge[]=>Array.from({length:n},(_,i)=>[base+i,base+i+1]);
function stage(n:number,left=edges(n,n+1),right=edges(n,0),a=roof(0,n),b=roof(1,n)){
  const pick=(meshId:string,vertices:Edge)=>({meshId,controlComponent:{kind:"edge" as const,vertices}});
  const picks=[...left.map(e=>pick("a",e)),...right.map(e=>pick("b",e))];
  return stageNativeSubDEdit("Stitch",{Location:"Average"},picks,new Map([["a",a],["b",b]]));
}
it.each([2,3,4])("joins %i equal-count roof spans without duplicate knots",async(n)=>{
  const left=edges(n,n+1).reverse(),right=edges(n,0);
  const r=await stage(n,left,right);
  if(!r.ok)throw Error(r.message);
  const c=r.nextCages.get("a")!;
  expect(c.vertices).toHaveLength(3*(n+1));
  expect(c.faces).toHaveLength(2*n);
  const incidences=new Map<string,string[]>();
  for(const f of c.faces)f.forEach((v,i)=>{
    const w=f[(i+1)%f.length]!,k=key(v,w);
    incidences.set(k,[...incidences.get(k)??[],v+"-"+w]);
  });
  for(const [p,q] of left)expect(incidences.get(key(p,q))!.sort()).toEqual([p+"-"+q,q+"-"+p].sort());
  expect(seamCurves(c,left).map(cv=>cv.points.length)).toEqual(Array(n).fill(5));
  for(let i=0;i<=n;i++){
    expect(c.vertices[n+1+i]![1]).toBeCloseTo(0);
    expect(c.vertices[n+1+i]![2]).toBeCloseTo([0,1,3,2,1][i]!+.1);
  }
});
it("rejects unequal or oversized sets before geometry staging",async()=>{
 expect((await stage(3,edges(3,4),edges(2,0))).ok).toBe(false);
 expect((await stage(5,edges(5,6),edges(5,0))).ok).toBe(false);
});
it("rejects disconnected, repeated, non-boundary or closed picks",async()=>{
 for(const bad of [[[4,5],[6,7]],[[4,5],[5,4]],[[4,5],[5,1]]] as Edge[][])
   await expect(stage(3,bad,edges(2,0))).rejects.toThrow();
 const box:Edge[]=[[0,1],[1,3],[3,2],[2,0]];
 await expect(stage(1,box,box)).rejects.toThrow();
 await expect(stage(1,box.slice(0,3),box.slice(0,3))).rejects.toThrow(/chord/);
});
it("keeps material and endpoint orientation guards on multi-edge joins",async()=>{
 const b=roof(1,3);
 b.layer="glass";
 await expect(stage(3,undefined,undefined,undefined,b)).rejects.toThrow(/matching/);
 b.layer="Default";
 b.faces.forEach(f=>f.reverse());
 await expect(stage(3,undefined,undefined,undefined,b)).rejects.toThrow(/directions/);
});
