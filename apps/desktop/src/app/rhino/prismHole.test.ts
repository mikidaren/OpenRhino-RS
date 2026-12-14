import { expect, it } from "vitest";
import { holeRequest, checkHoleMap, twoHoleRings } from "./prismHole";
import type { CurveData } from "../../types/blueprint";
import type { PrismLoop } from "../../api/prismKernel";

const rect=(id:string,a:number,b:number,c:number,d:number):CurveData=>({
  kind:"Polyline",id,closed:true,points:[[a,b],[c,b],[c,d],[a,d]].map(([x,y])=>({x,y,z:0})),
});

it("assigns outer and opening roles without editing authored order or winding",()=>{
  const slab=rect("slab",0,0,6,4), hole=rect("hole",2,1,4,2);
  hole.points.reverse();
  const result=holeRequest([hole,slab],0.2,"s");
  expect(result).toEqual(holeRequest([slab,hole],0.2,"s"));
  expect(result).toMatchObject({version:4,op:"createPiercedProfile",outer:[[0,0],[6,0],[6,4],[0,4]],
    inner:[[2,2],[4,2],[4,1],[2,1]]});
  for (const bad of [slab,rect("r",0,1,4,2),rect("r",3,3,7,5),rect("r",8,8,9,9),{...hole,closed:false}])
    expect(()=>holeRequest([slab,bad],0.2,"s")).toThrow();
});

it("maps the two trims on each cap and all opening reveals to distinct face IDs",()=>{
  const loop:PrismLoop={loopId:"L",edgeIds:["a","b","c","d"],corners:[]};
  const faces=["s/face/z+","s/face/z-",...["s","s/hole"].flatMap(prefix=>
    [0,1,2,3].map(i=>prefix+"/face/wall/"+i))].map((faceId,i)=>({faceId,loops:i<2?[loop,loop]:[loop]}));
  const ids=faces.flatMap(({faceId},i)=>Array(i<2?8:2).fill(faceId));
  const topology={faces,shellId:"s",volume:4.4};
  checkHoleMap(topology,ids);
  expect(()=>checkHoleMap(topology,ids.map(id=>id.replace("s/hole/","s/")))).toThrow();
  expect(()=>checkHoleMap(topology,ids.slice(1))).toThrow();
  faces[1].loops.pop();
  expect(()=>checkHoleMap(topology,ids)).toThrow();
});

const u=()=>({...rect("u",0,0,8,6),points:[[0,0],[8,0],[8,6],[5,6],[5,2],[3,2],[3,6],[0,6]].map(([x,y])=>({x,y,z:0}))});

it("assigns a single outer candidate for Holes regardless of curve order; Rust owns ring winding and order",()=>{
  const slab=u(),left=rect("left",1,1,2,3),right=rect("right",6,2,7,5);
  left.points.reverse();
  const before=structuredClone([slab,left,right]);
  for(const curves of [[left,right,slab],[right,slab,left],[slab,right,left]]){
    const {outer,innerRings}=twoHoleRings(curves,.2);
    expect(outer).toEqual(slab.points.map(({x,y})=>[x,y]));
    expect(innerRings).toEqual(curves.filter(c=>c!==slab).map(c=>c.points.map(({x,y})=>[x,y])));
  }
  expect([slab,left,right]).toEqual(before);
});

it("rejects ambiguous roles, incomplete rings, arcs and nonzero Z; no fake polygon certification",()=>{
  const slab=u(),left=rect("left",1,1,2,3),right=rect("right",6,2,7,5);
  for(const bad of [left,{...right,closed:false},{...right,kind:"Arc" as const},
    {...right,points:right.points.map(p=>({...p,z:1e-10}))},rect("r",6,1,8,2),rect("r",7,1,9,3)])
    expect(()=>twoHoleRings([slab,left,bad],.2)).toThrow(/Holes/);
  expect(()=>twoHoleRings([slab,left],.2)).toThrow(/Holes/);
  // Both stay inside the bounding box; the kernel, not this adapter, must reject them.
  for(const bad of [rect("notch",3.5,3,4.5,4),rect("overlap",1.5,1,2.5,2)])
    expect(twoHoleRings([slab,left,bad],.2).innerRings).toHaveLength(2);
});
