import { describe, expect, it } from "vitest";
import { proveNativeRectangleDivider, type RectangleDividerAnchor, type RectangleDividerIds, type RectangleDividerSource } from "./rectangleDivider";

const source:RectangleDividerSource={
 kind:"native-rectangle",ownerId:"wall",regionId:"original",
 corners:[[0,0,0],[4,0,0],[4,3,0],[0,3,0]],
 cornerIds:["A","B","C","D"],outerEdgeIds:["AB","BC","CD","DA"],
};
const ids:RectangleDividerIds={
 newVertices:["E","F"],splitEdges:[["AE","EB"],["CF","FD"]],
 dividerEdge:"EF",newRegions:["east","west"],
};
const E:RectangleDividerAnchor={edgeId:"AB",t:.5,point:[2,0,0]};
const F:RectangleDividerAnchor={edgeId:"CD",t:.5,point:[2,3,0]};

describe("native rectangle divider topology proposal",()=>{
 it("keeps one owner, one shared divider, positively oriented 6m² loops, original edges and explicit lineage",()=>{
   const before=structuredClone(source);
   const p=proveNativeRectangleDivider(source,E,F,ids)!;
   expect(p.ownerId).toBe("wall");
   expect(p.replacedRegionId).toBe("original");
   expect(p.newVertices).toEqual([{id:"E",point:[2,0,0]},{id:"F",point:[2,3,0]}]);
   expect(p.divider).toEqual({id:"EF",from:"E",to:"F"});
   expect(p.untouchedEdgeIds).toEqual(["BC","DA"]);
   expect(p.lineage).toEqual([
     {oldEdgeId:"AB",replacements:[{id:"AE",from:"A",to:"E"},{id:"EB",from:"E",to:"B"}]},
     {oldEdgeId:"CD",replacements:[{id:"CF",from:"C",to:"F"},{id:"FD",from:"F",to:"D"}]},
   ]);
   expect(p.regions).toEqual([
     {id:"east",area:6,loop:[{edgeId:"EB",reversed:false},{edgeId:"BC",reversed:false},{edgeId:"CF",reversed:false},{edgeId:"EF",reversed:true}]},
     {id:"west",area:6,loop:[{edgeId:"FD",reversed:false},{edgeId:"DA",reversed:false},{edgeId:"AE",reversed:false},{edgeId:"EF",reversed:false}]},
   ]);
   expect(proveNativeRectangleDivider(source,F,E,ids)).toEqual(p);
   expect(source).toEqual(before);
 });
 it("certifies an unequal split on the other opposing edges without multiplying owners",()=>{
   const p=proveNativeRectangleDivider(source,
     {edgeId:"BC",t:1/3,point:[4,1,0]},{edgeId:"DA",t:2/3,point:[0,1,0]},ids)!;
   expect(p.ownerId).toBe("wall");
   expect(p.regions.map(r=>r.area)).toEqual([8,4]);
   expect(p.untouchedEdgeIds).toEqual(["AB","CD"]);
 });
 it("closes both oriented child loops on a translated vertical native rectangle",()=>{
   const vertical:RectangleDividerSource={...source,corners:[[10,2,7],[10,2,11],[10,5,11],[10,5,7]]};
   const p=proveNativeRectangleDivider(vertical,{...E,point:[10,2,9]},{...F,point:[10,5,9]},ids)!;
   const edges=[
     {id:"BC",from:"B",to:"C"},{id:"DA",from:"D",to:"A"},p.divider,
     ...p.lineage.flatMap(l=>l.replacements),
   ];
   expect(edges).toHaveLength(7);expect(new Set(edges.map(e=>e.id)).size).toBe(7);
   const vertices=new Map([...vertical.corners.map((point,i)=>({id:vertical.cornerIds[i],point})),...p.newVertices].map(v=>[v.id,v.point]));
   for(const region of p.regions){
     const loop=region.loop.map(coedge=>{
       const e=edges.find(e=>e.id===coedge.edgeId)!;
       return coedge.reversed?[e.to,e.from]:[e.from,e.to];
     });
     expect(loop.every((e,i)=>e[1]===loop[(i+1)%loop.length]![0])).toBe(true);
     const pts=loop.map(e=>vertices.get(e[0])!);
     // Positive relative to source normal (-X); z,y is the source order.
     const twice=pts.reduce((sum,a,i)=>{
       const b=pts[(i+1)%pts.length]!;
       return sum+a[2]*b[1]-a[1]*b[2];
     },0);
     expect(twice).toBe(12);expect(region.area).toBe(6);
   }
 });
 it("cuts all four corners in either direction with complementary positive areas and one seam",()=>{
   const anchors:RectangleDividerAnchor[]=[E,{edgeId:"BC",t:.5,point:[4,1.5,0]},F,{edgeId:"DA",t:.5,point:[0,1.5,0]}];
   anchors.forEach((a,i)=>{
     const b=anchors[(i+1)%4]!;
     const cut=proveNativeRectangleDivider(source,a,b,ids)!;
     expect(proveNativeRectangleDivider(source,b,a,ids)).toEqual(cut);
     expect(cut.regions.map(r=>r.area).sort((x,y)=>x-y)).toEqual([1.5,10.5]);
     expect(cut.regions.map(r=>r.loop.length).sort()).toEqual([3,5]);
     expect(cut.regions.flatMap(r=>r.loop.filter(c=>c.edgeId==="EF").map(c=>c.reversed))).toEqual([true,false]);
   });
 });
 it("refuses picked endpoint mismatches, same edges, corners, off-plane points and imported sources",()=>{
   for(const q of [
     {...F,point:[2,3,1e-12] as [number,number,number]},
     {...F,point:[2,3+1e-9,0] as [number,number,number]},
     {edgeId:"AB",t:.75,point:[3,0,0] as [number,number,number]},
     {edgeId:"foreign",t:.5,point:[2,3,0] as [number,number,number]},
     {...F,t:0,point:[4,3,0] as [number,number,number]},
     {...F,t:1-1e-9,point:[4e-9,3,0] as [number,number,number]},
   ])expect(proveNativeRectangleDivider(source,E,q,ids)).toBeNull();
   expect(proveNativeRectangleDivider({...source,kind:"imported"},E,F,ids)).toBeNull();
 });
 it("rejects degenerate rectangle authorities and colliding proposal IDs",()=>{
   expect(proveNativeRectangleDivider({...source,corners:[[0,0,0],[4,0,0],[3,3,0],[0,3,0]]},E,F,ids)).toBeNull();
   expect(proveNativeRectangleDivider({...source,outerEdgeIds:["AB","BC","AB","DA"]},E,F,ids)).toBeNull();
   expect(proveNativeRectangleDivider(source,E,F,{...ids,dividerEdge:"AB"})).toBeNull();
 });
});
