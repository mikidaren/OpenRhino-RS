import type * as THREE from "three";
import {buildGumballSnapshot,gumballModeForHandleKind,type GumballPickRecordLike} from "./gumball";
import type {RhinoGumballHandleKind} from "./rhinoGumball";
import type {GumballTransformDelta} from "../types/blueprint";

import type {KernelDisplayPlacementV2, KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {SnapCandidate, SnapSegment} from "./osnap";

type Point = [number,number,number];
function world(p:readonly number[], t:KernelDisplayPlacementV2):Point {
  const {origin:o,x_axis:x,y_axis:y,normal:z}=t;
  return [o.x+p[0]*x.x+p[1]*y.x+p[2]*z.x,o.y+p[0]*x.y+p[1]*y.y+p[2]*z.y,o.z+p[0]*x.z+p[1]*y.z+p[2]*z.z];
}
// Nanometre buckets in model metres. For very large numbers, use their exact
// representation rather than multiplying beyond the safe integer range.
const coord=(v:number)=>Math.abs(v)<9e6?Math.round(v*1e9):"w"+v;
const key=(p:Point)=>coord(p[0])+","+coord(p[1])+","+coord(p[2]);

/** Extend ordinary snap buffers with the committed, visible exact read. Curve
 * chords are eligible for Near, but internal tessellation samples are not
 * topological End points. No triangle diagonals or stale document previews. */
export function appendExactSnapsV2(candidates:SnapCandidate[],segments:SnapSegment[],view:KernelReadProjectionV2,
  visible:(id:string)=>boolean, hiddenBodies:ReadonlySet<string>, hiddenCurves:ReadonlySet<string>) {
  if(view.documentGraph?.status==="unavailable")return;
  const seen=new Set(candidates.map(c=>c.kind+":"+key(c.point)));
  function add(kind:SnapCandidate["kind"],p:Point) {
    const k=kind+":"+key(p);
    if(!seen.has(k)){seen.add(k);candidates.push({kind,point:p});}
  }
  const end=(p:Point)=>{add("End",p);add("Point",p);};
  const mid=(a:Point,b:Point)=>add("Mid",[(a[0]+b[0])/2,(a[1]+b[1])/2,(a[2]+b[2])/2]);
  const lineKey=(a:Point,b:Point)=>{
    const x=key(a),y=key(b);return x<y?x+"|"+y:y+"|"+x;
  };
  const seenSegments=new Set(segments.map(s=>lineKey(s.a,s.b)));
  function seg(a:Point,b:Point){
    const k=lineKey(a,b);
    if(!seenSegments.has(k)){seenSegments.add(k);segments.push({a,b,closedCurve:false});}
  }
  for(const {entityId,point:{x,y,z}} of view.pointCaches??[]){
    if(!hiddenCurves.has(entityId)&&visible(entityId))add("Point",[x,y,z]);
  }
  for(const body of view.caches){
    if(hiddenBodies.has(body.bodyId)||!visible(body.bodyId))continue;
    const boundary=new Map<string,Point>(), seenEdges=new Set<string>();
    const groups=new Map<string,{a:Point;b:Point;count:number}>();
    for(let i=0;i<body.edgeSegmentIds.length;i++){
      const id=body.edgeSegmentIds[i],a=world(body.edges[i*2],body.placement),b=world(body.edges[i*2+1],body.placement);
      const segmentId=id.length+":"+id+":"+lineKey(a,b);
      if(seenEdges.has(segmentId))continue;
      seenEdges.add(segmentId);
      const group=groups.get(id);
      if(group)group.count++;else groups.set(id,{a,b,count:1});
      for(const p of [a,b]){
        const k=id.length+":"+id+":"+key(p);
        if(!boundary.delete(k))boundary.set(k,p);
      }
      seg(a,b);
    }
    for(const p of boundary.values())end(p);
    for(const {a,b,count} of groups.values())if(count===1)mid(a,b);
  }
  for(const curve of view.curveCaches??[]){
    if(hiddenCurves.has(curve.entityId)||!visible(curve.entityId)||curve.positions.length<2)continue;
    const first=world(curve.positions[0],curve.placement);
    let last=first;
    for(let i=1;i<curve.positions.length;i++){
      const next=world(curve.positions[i],curve.placement);seg(last,next);last=next;
    }
    if(key(first)!==key(last)){end(first);end(last);}
    if(curve.representation==="line")mid(first,last);
  }
}

/** Snapshot presentation transforms, not authoring geometry. Only a
 * current pointer-down lease can commit. */
export function beginExactGumballSnapshot<T>(selection:T,kind:RhinoGumballHandleKind,pivot:THREE.Object3D,
    begin:((selection:T)=>((delta:GumballTransformDelta)=>boolean)|undefined)|undefined,current:()=>boolean,
    display?:{bodies:readonly GumballPickRecordLike[];curves:readonly GumballPickRecordLike[]}) {
  if(!current()||!(kind==="move"||kind==="plane"||kind==="rotate"||kind==="scale"))return;
  const commit=begin?.(selection);
  if(!commit)return;
  const snapshot=buildGumballSnapshot({pivot,mode:gumballModeForHandleKind(kind),
    pickedMeshes:display?.bodies??[],pickedCurves:display?.curves??[]});
  let active=true;
  return {snapshot,finish(delta:GumballTransformDelta){
    if(!active)return false;
    active=false;
    return current()&&commit(delta);
  }};
}


// Interactive exact scale snaps to 1/1024 (about 0.098 percentage points).
// A bounded dyadic factor avoids wasting the binary64 significand on
// pointer-sample noise. Rust still certifies every transformed coordinate
// and can atomically reject unsupported geometry; this is not a precision
// fallback. Explicit numeric entries do not go through this pointer snap.
export function exactPointerScaleFactorV2(factor:number):number {
  return Math.max(11,Math.min(102400,Math.round(factor*1024)))/1024;
}
