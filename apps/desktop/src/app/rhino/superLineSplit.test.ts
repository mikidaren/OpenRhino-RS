import { expect,it } from "vitest";
import { createSuperLineAuthority,planSuperLineSplit } from "./superLineSplit";
import type { CurveData } from "../../types/blueprint";
import { toVec3,type Pt } from "../../core/geometry/math";
const line=(id:string,a:Pt,b:Pt,layer="Draw"):CurveData=>({id,name:id,layer,kind:"Line",closed:false,points:[toVec3(a),toVec3(b)],color:[3,4,5]});
const original=()=>line("source",[0,0,0],[4,0,0]);
const scope=(...curves:CurveData[])=>({curves,canEdit:()=>true,nextName:(name:string)=>name+" child"});
it("builds a T junction with exact child identity, original geometry/metadata and one detached plan",()=>{
 const a=original(),b=line("other",[6,0,1],[7,0,1]),s=line("stroke",[2,0,0],[2,1,0],"Active");
 const live=scope(b,a),before=structuredClone(live.curves),hit={curve:a,segmentIndex:0,point:[2,0,0] as Pt};
 const p=planSuperLineSplit(live,s,hit,0);
 expect(p?.kind).toBe("split");if(p?.kind!=="split")throw Error("unexpected");
 expect(p.curves.map(c=>c.id)).toEqual(["other","source","source/superline/2,0,0","stroke"]);
 expect(p.lineage).toEqual({oldId:"source",firstId:"source",secondId:"source/superline/2,0,0",point:[2,0,0]});
 expect(p.curves.slice(1,3).map(c=>c.points)).toEqual([
  [{x:0,y:0,z:0},{x:2,y:0,z:0}],[{x:2,y:0,z:0},{x:4,y:0,z:0}],
 ]);
 expect(p.curves[0]).toBe(b);expect(p.curves[3]).toBe(s);
 expect(p.curves[1]).toMatchObject({name:a.name,layer:a.layer,color:a.color});
 expect(p.curves[2]).toMatchObject({name:"source child",layer:a.layer,color:a.color});
 expect(live.curves).toEqual(before);
 const backwards=planSuperLineSplit(live,line("stroke",[2,1,0],[2,0,0]),hit,1);
 expect(backwards?.kind==="split"&&backwards.lineage).toEqual(p.lineage);
});
it("refuses off-edge/endpoint/guide/locked/stale identity/overlap, not tied to names",()=>{
 const a=original(),incoming=line("stroke",[2,0,0],[2,1,0]);
 const h={curve:a,segmentIndex:0,point:[2,0,0] as Pt};
 const live=scope(a);
 expect(planSuperLineSplit({...live,canEdit:()=>false},incoming,h,0)).toBeNull();
 expect(planSuperLineSplit(live,incoming,{...h,curve:structuredClone(a)},0)).toBeNull();
 expect(planSuperLineSplit(live,incoming,{...h,segmentIndex:1},0)).toBeNull();
 expect(planSuperLineSplit(live,line("stroke",[2,0,.00001],[2,1,0]),{...h,point:[2,0,.00001]},0)).toBeNull();
 expect(planSuperLineSplit(live,line("stroke",[0,0,0],[0,1,0]),{...h,point:[0,0,0]},0)).toBeNull();
 expect(planSuperLineSplit(live,line("stroke",[2,0,0],[5,0,0]),h,0)).toEqual({kind:"overlap"});
 expect(planSuperLineSplit(scope(a,a),incoming,h,0)).toBeNull();
 expect(planSuperLineSplit(scope(a,line("source/superline/2,0,0",[0,4,0],[1,4,0])),incoming,h,0)).toEqual({kind:"id-conflict"});
});
it("remembers exact authored IDs through Undo but not transforms, deletion/new scope or lookalike imports",()=>{
 const s={},a=original(),auth=createSuperLineAuthority();
 expect(auth.owns(s,a)).toBe(false);auth.record(s,a);
 expect(auth.owns(s,structuredClone(a))).toBe(true);
 expect(auth.owns(s,line("source",[0,0,0],[5,0,0]))).toBe(false);
 const imported=line("imported",[0,0,0],[4,0,0]);imported.name=a.name;
 expect(auth.owns(s,imported)).toBe(false);
 const h={curve:a,segmentIndex:0,point:[2,0,0] as Pt},stroke=line("stroke",[2,0,0],[2,1,0]);
 expect(planSuperLineSplit(scope(),stroke,h,0)).toBeNull();
 const p=planSuperLineSplit(scope(a),stroke,h,0);
 if(p?.kind!=="split")throw Error("unexpected");
 for(const child of p.curves.slice(0,2))auth.record(s,child);
 expect(auth.owns(s,structuredClone(a))).toBe(true);
 expect(auth.owns(s,structuredClone(p.curves[0]!))).toBe(true);
 expect(auth.owns(s,structuredClone(p.curves[1]!))).toBe(true);
 expect(auth.owns({},a)).toBe(false);
});

it("rejects either proposed ID occupied by a non-curve model owner without rewriting scene geometry",()=>{
 const source=original(),stroke=line("stroke",[2,0,0],[2,1,0]),other=line("other",[-2,0,0],[-1,0,0]);
 const before=structuredClone([source,other]);
 const hit={curve:source,segmentIndex:0,point:[2,0,0] as Pt};
 for(const occupied of ["source/superline/2,0,0","stroke","source"]){
   expect(planSuperLineSplit({...scope(source,other),modelIds:new Set([occupied])},stroke,hit,0))
    .toEqual({kind:"id-conflict"});
   expect([source,other]).toEqual(before);
 }
});

it("replaces one current edge by exactly three ordered nonoverlapping intervals using two receipts",()=>{
 const a=original(),neighbor=line("other",[0,3,0],[4,3,0]),live=scope(neighbor,a);
 const lo:Pt=[1,0,0],hi:Pt=[2.5,0,0];
 const hit=(point:Pt)=>({curve:a,segmentIndex:0,point});
 const draft=line("not-stored",lo,hi,"Active");
 const p=planSuperLineSplit(live,draft,hit(lo),0,hit(hi));
 if(p?.kind!=="interior-split")throw Error("unexpected");
 expect(p.curves).toHaveLength(4);
 expect(p.curves[0]).toBe(neighbor);
 expect(p.curves.slice(1).map(c=>c.points.map(v=>v.x))).toEqual([[0,1],[1,2.5],[2.5,4]]);
 expect(p.curves.slice(1).every(c=>c.layer===a.layer&&c.color===a.color)).toBe(true);
 expect(p.lineage.ids).toEqual(["source","source/superline/1,0,0","source/superline/2.5,0,0"]);
 expect(planSuperLineSplit(live,line("different",hi,lo),hit(hi),0,hit(lo))).toEqual(p);
 expect(a.points[1]!.x).toBe(4);
 for(const id of p.lineage.ids)expect(planSuperLineSplit({...live,modelIds:new Set([id])},draft,hit(lo),0,hit(hi))).toEqual({kind:"id-conflict"});
 expect(planSuperLineSplit(live,draft,hit(lo),0)).toEqual({kind:"overlap"});
 expect(planSuperLineSplit(live,line("off-edge",lo,[2,0.01,0]),hit(lo),0,hit([2,0.01,0]))).toBeNull();
 expect(planSuperLineSplit(live,draft,hit(lo),0,{...hit(hi),curve:structuredClone(a)})).toEqual({kind:"overlap"});
 expect(planSuperLineSplit(live,draft,hit(lo),0,hit([2,0,0]))).toEqual({kind:"overlap"});
 expect(planSuperLineSplit(live,line("same",lo,lo),hit(lo),0,hit(lo))).toBeNull();
 const sliver:Pt=[1.000000001,0,0];
 expect(planSuperLineSplit(live,line("short",lo,sliver),hit(lo),0,hit(sliver))).toEqual({kind:"overlap"});
 expect(planSuperLineSplit({...live,canEdit:()=>false},draft,hit(lo),0,hit(hi))).toEqual({kind:"unauthorized-overlap"});
 expect(planSuperLineSplit({...live,canEdit:()=>false},line("free",lo,[2,1,0]),hit(lo),0,hit([2,1,0]))).toBeNull();
});
