import {Vector3,type PerspectiveCamera} from "three";
import {certifyRectangleDividerContact} from "../core/geometry/rectangleDivider";
import {dotPt,subPt,type Pt} from "../core/geometry/math";
import type {PencilSurfaceRimHit,SnapHit,TriMeshData} from "../types/blueprint";
import {projectedNearSegment} from "./osnap";

export type RectangleRim=Readonly<{
  corners:readonly [Readonly<Pt>,Readonly<Pt>,Readonly<Pt>,Readonly<Pt>];
  edgeIds:readonly [string,string,string,string];
}>;
type Front={kind:"bound";source:TriMeshData}|{kind:"denied"}|undefined;
type View={camera:PerspectiveCamera;frame:{left:number;top:number;width:number;height:number};
  probe(x:number,y:number):Front;rim(source:TriMeshData):RectangleRim|undefined;
  competingCurve(point:Pt):boolean};

const certifiedRimHits=new WeakSet<PencilSurfaceRimHit>();
function certifyRenderedRim(hit:PencilSurfaceRimHit) {
  Object.freeze(hit.point);
  Object.freeze(hit);
  certifiedRimHits.add(hit);
  return hit;
}
export function isRectanglePencilRimHit(hit:PencilSurfaceRimHit|undefined):hit is PencilSurfaceRimHit {
  return !!hit&&certifiedRimHits.has(hit);
}

/** Pick an actual front native rectangle rim, not a similarly placed line.
 * The mathematical segment lookup happens only after the render/scene pair
 * is authenticated. A small inward ray permits ordinary silhouette clicks. */
export function pickRectanglePencilRim(view:View,x:number,y:number,snap:SnapHit|null):PencilSurfaceRimHit|undefined {
  if(snap?.pencilEdge || (snap && !["Near","Mid","Grid"].includes(snap.kind)))return;
  const {camera,frame,probe}=view;
  if(!(frame.width>0&&frame.height>0))return;
  const first=probe(x,y);
  if(first?.kind==="denied")return;
  let source=first?.source;
  if(!source) {
    for(const [dx,dy] of [[2,0],[-2,0],[0,2],[0,-2]]) {
      const hit=probe(x+dx,y+dy);
      if(hit?.kind==="denied" || (hit&&source&&hit.source!==source))return;
      if(hit)source=hit.source;
    }
  }
  if(!source)return;
  const rim=view.rim(source);if(!rim)return;
  const inClip=(n:number)=>Number.isFinite(n)&&Math.abs(n)<=1+64*Number.EPSILON;
  function screen(p:Readonly<Pt>) {
    const v=new Vector3(...p).project(camera);
    return inClip(v.x)&&inClip(v.y)&&inClip(v.z) ?
      {x:frame.left+(v.x+1)*frame.width*.5,y:frame.top+(1-v.y)*frame.height*.5} : undefined;
  }
  const center=screen([0,1,2].map(j=>rim.corners.reduce((sum,p)=>sum+p[j]/4,0)) as Pt);
  const hits=rim.edgeIds.flatMap((edgeId,i)=>{
    const a=[...rim.corners[i]!] as Pt,b=[...rim.corners[(i+1)%4]!] as Pt;
    const mid:Pt=a.map((v,j)=>v+(b[j]!-v)*.5) as Pt;
    const m=screen(mid);
    let closest=m&&Math.hypot(x-m.x,y-m.y)<=3?{point:mid,t:.5}:projectedNearSegment({a,b,closedCurve:false},camera,{x,y},frame);
    if(snap&&snap.kind!=="Grid") {
      // Respect an existing stronger visible snap only if it lies on this
      // particular authenticated rim; do not use it to discover an owner.
      const edge=subPt(b,a);
      const t=dotPt(subPt(snap.point,a),edge)/dotPt(edge,edge);
      const canonical=certifyRectangleDividerContact(rim.corners,rim.edgeIds,{edgeId,t,point:snap.point});
      if(!canonical)return [];
      closest={t,point:canonical.point};
    }
    if(!closest)return [];
    const canonical=certifyRectangleDividerContact(rim.corners,rim.edgeIds,{edgeId,...closest});
    const pixel=canonical&&screen(canonical.point);
    if(!canonical||!pixel)return [];
    const d=Math.hypot(pixel.x-x,pixel.y-y);
    return d<=7?[{source,edgeId,t:closest.t,point:canonical.point,pixel,d}]:[];
  }).sort((a,b)=>a.d-b.d);
  const [selected,runnerUp]=hits;
  if(!selected||(runnerUp&&runnerUp.d-selected.d<1)||view.competingCurve(selected.point))return;
  const {pixel,d:_d,...receipt}=selected;
  const at=probe(pixel.x,pixel.y);
  if(at?.kind==="bound"&&at.source===source)return certifyRenderedRim(receipt);
  if(at||!center)return;
  const span=Math.hypot(center.x-pixel.x,center.y-pixel.y);
  if(!(span>=2))return;
  const step=Math.min(2/span,.2);
  const inside=probe(pixel.x+(center.x-pixel.x)*step,pixel.y+(center.y-pixel.y)*step);
  if(inside?.kind==="bound"&&inside.source===source)return certifyRenderedRim(receipt);
}
