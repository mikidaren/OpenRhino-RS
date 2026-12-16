import {addPt,crossPt,dotPt,lengthPt,scalePt,subPt,type Pt} from "./math";
import {proveNativeRectangleDivider,type RectangleDividerIds,type RectangleDividerSource} from "./rectangleDivider";

type Pair<T> = readonly [T,T];
export type SketchRectangleDivider = Readonly<{
  anchors: Pair<Readonly<{edgeId:string;t:number;point:Readonly<Pt>}>>;
  cornerIds: RectangleDividerSource["cornerIds"];
  ids: Readonly<RectangleDividerIds>;
  step:Readonly<{regionId:string;farSeamEdgeId:string;riserEdgeIds:Pair<string>}>;
  heights:Pair<number>;
}>;

/** One certified open shell: two top regions and, only where their heights
 * differ, one connecting wall. Neither a closed solid nor a second owner. */
export function buildRectangleDividerDisplay(source:RectangleDividerSource,d:SketchRectangleDivider,limit:number) {
  const [p,q]=d.anchors;
  const proof=proveNativeRectangleDivider(source,{...p,point:[...p.point]},{...q,point:[...q.point]},d.ids);
  if(!proof)return;
  const edgesById=new Map([proof.divider,...proof.lineage.flatMap(l=>l.replacements)].map(e=>[e.id,e]));
  for(const id of proof.untouchedEdgeIds) {
    const i=source.outerEdgeIds.indexOf(id);
    edgesById.set(id,{id,from:source.cornerIds[i]!,to:source.cornerIds[(i+1)%4]!});
  }
  const vertices=new Map<string,Pt>(source.cornerIds.map((id,i)=>[id,source.corners[i]!]));
  for(const {id,point} of proof.newVertices)vertices.set(id,point);
  const n=crossPt(subPt(source.corners[1],source.corners[0]),subPt(source.corners[3],source.corners[0]));
  const normal=scalePt(n,1/lengthPt(n));
  const allowed=(p:Pt)=>p.every(x=>Number.isFinite(x)&&Math.abs(x)<=limit);
  const positions:Pt[]=[],normals:Pt[]=[],indices:number[]=[],edges:Pt[]=[],triangleRegionIds:string[]=[];
  const regions:{regionId:string;loops:{edgeId:string;reversed:boolean}[][]}[]=[];
  const addFace=(pts:Pt[],direction:Pt,area:number,regionId:string)=>{
    if(pts.length<3||pts.length>5||!pts.every(allowed)||!direction.every(Number.isFinite)||!(area>0&&Number.isFinite(area)))return false;
    // A chord clips a convex rectangle into convex loops, so a fan
    // covers each top exactly once and preserves the legacy quad order.
    const base=positions.length;
    let sum=0;
    for(let j=1;j+1<pts.length;j++){
      const u=subPt(pts[j]!,pts[0]!),v=subPt(pts[j+1]!,pts[0]!);
      const part=dotPt(crossPt(u,v),direction)/2;
      if(!(part>0))return false;
      sum+=part;
      indices.push(base,base+j,base+j+1);
      triangleRegionIds.push(regionId);
    }
    if(!(Math.abs(sum-area)<=area*1e-6))return false;
    positions.push(...pts); normals.push(...pts.map(()=>direction));
    return true;
  };
  const step=d.heights[0]!==d.heights[1];
  const pointAt=(p:Pt,height:number)=>addPt(p,scalePt(normal,height));
  const placed=new Map<string,[Pt,Pt]>();
  for(let i=0;i<2;i++) {
    const h=d.heights[i]!, r=proof.regions[i]!;
    const points:Pt[]=[];
    const loop=r.loop.map(coedge=>{
      const e=edgesById.get(coedge.edgeId)!;
      const id=step&&i===1&&e===proof.divider ? d.step.farSeamEdgeId : e.id;
      const base=vertices.get(coedge.reversed?e.to:e.from)!;
      const q=pointAt(base,h);
      points.push(q);
      if(!placed.has(id))placed.set(id,[q,pointAt(vertices.get(coedge.reversed?e.from:e.to)!,h)]);
      return {edgeId:id,reversed:coedge.reversed};
    });
    if(!addFace(points,normal,r.area,r.id))return;
    regions.push({regionId:r.id,loops:[loop]});
  }
  if(step) {
    const a=vertices.get(proof.divider.from)!,b=vertices.get(proof.divider.to)!;
    const [h0,h1]=d.heights;
    const A=pointAt(a,h0),B=pointAt(b,h0),C=pointAt(b,h1),D=pointAt(a,h1);
    const wallCross=crossPt(subPt(B,A),subPt(D,A));
    const wallNormal=scalePt(wallCross,1/lengthPt(wallCross));
    if(!addFace([A,B,C,D],wallNormal,lengthPt(subPt(b,a))*Math.abs(h1-h0),d.step.regionId))return;
    const [start,end]=d.step.riserEdgeIds;
    placed.set(start,[A,D]); placed.set(end,[B,C]);
    regions.push({regionId:d.step.regionId,loops:[[
      {edgeId:proof.divider.id,reversed:false},{edgeId:end,reversed:false},
      {edgeId:d.step.farSeamEdgeId,reversed:true},{edgeId:start,reversed:true},
    ]]});
  }
  for(const pair of placed.values())edges.push(...pair);
  return {positions,normals,indices,edges,triangleRegionIds,regions};
}
