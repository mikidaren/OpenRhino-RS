import {shareSegmentRun} from "./snapSegmentIndex";
import {copyPencilReferences,registerPencilReference} from "./exactPencilReferenceV2";
import * as THREE from "three";
import {buildGumballSnapshot,gumballModeForHandleKind,type GumballPickRecordLike} from "./gumball";
import type {RhinoGumballHandleKind} from "./rhinoGumball";
import type {GumballTransformDelta} from "../types/blueprint";
import type {ExactBatchSelectionV2} from "../app/exactBatchTargetsV2";

import type {KernelCurveRenderCacheV2, KernelDisplayPlacementV2, KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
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
export const exactSnapPointKeyV2=(c:SnapCandidate)=>c.kind+":"+key(c.point);
const lineKey=(a:Point,b:Point)=>{const x=key(a),y=key(b);return x<y?x+"|"+y:y+"|"+x;};
export const exactSnapSegmentKeyV2=(s:SnapSegment)=>lineKey(s.a,s.b);

// Delta reads retain unchanged, frozen curve rows by identity. Keep the
// largest consecutive sampled run as a unit, preserving source order and
// duplicate suppression when a small command changes the rest of the model.
type CurveRun={
  rows:readonly KernelCurveRenderCacheV2[];
  segments:SnapSegment[];
  points:SnapCandidate[];
  byEdge:Map<string,number>;
};
const runs=new WeakMap<KernelCurveRenderCacheV2,CurveRun>();
function sampledRun(rows:readonly KernelCurveRenderCacheV2[]){
  let start=0,end=0,size=0;
  for(let i=0;i<rows.length;){
    if(rows[i].representation==="line"){i++;continue;}
    let j=i,n=0;
    while(j<rows.length&&rows[j].representation!=="line")n+=rows[j++].positions.length;
    if(n>size){start=i;end=j;size=n;}
    i=j;
  }
  if(size>=4096)return {start,end};
}

/** Extend ordinary snap buffers with the committed, visible exact read. Curve
 * chords are eligible for Near, but internal tessellation samples are not
 * topological End points. No triangle diagonals or stale document previews. */
export function appendExactSnapsV2(candidates:SnapCandidate[],segments:SnapSegment[],view:KernelReadProjectionV2,
  visible:(id:string)=>boolean, hiddenBodies:ReadonlySet<string>, hiddenCurves:ReadonlySet<string>,building?:CurveRun) {
  if(view.documentGraph?.status==="unavailable")return;
  const seen=new Set(candidates.map(exactSnapPointKeyV2));
  function add(kind:SnapCandidate["kind"],p:Point,nativeTopology?:true) {
    const k=kind+":"+key(p);
    if(!seen.has(k)){seen.add(k);candidates.push({kind,point:p,...(nativeTopology?{nativeTopology}:{})});}
  }
  const end=(p:Point,nativeTopology?:true)=>{add("End",p,nativeTopology);add("Point",p,nativeTopology);};
  const mid=(a:Point,b:Point)=>add("Mid",[(a[0]+b[0])/2,(a[1]+b[1])/2,(a[2]+b[2])/2]);
  const seenSegments=new Set(segments.map(exactSnapSegmentKeyV2));
  let priorRun:CurveRun|undefined;
  function seg(a:Point,b:Point){
    const k=lineKey(a,b);
    if(building){
      if(building.byEdge.has(k))return;
      building.byEdge.set(k,segments.length);
    }else{
      if(seenSegments.has(k)||priorRun?.byEdge.has(k))return;
      seenSegments.add(k);
    }
    segments.push({a,b,closedCurve:false});
  }
  for(const {entityId,point:{x,y,z}} of view.pointCaches??[]){
    if(!hiddenCurves.has(entityId)&&visible(entityId))add("Point",[x,y,z]);
  }
  for(const body of view.caches){
    if(hiddenBodies.has(body.bodyId)||!visible(body.bodyId))continue;
    for(const p of body.rimQuadrants??[])add("Quad",world(p,body.placement));
    // The native topology is the authority for discrete body snaps, not
    // tessellation joints. Closed seams are Vertex but have no open End.
    const nativeVerticesById=new Map((body.topologyVertices??[]).map(v=>[v.id,world(v.position,body.placement)]));
    for(const p of nativeVerticesById.values())add("Vertex",p,true);
    if(body.topologyEdgeSnaps){
      for(const edge of body.topologyEdgeSnaps){
        if(edge.start!==edge.end){
          const a=nativeVerticesById.get(edge.start),b=nativeVerticesById.get(edge.end);
          if(a&&b){end(a,true);end(b,true);}
        }
        add("Mid",world(edge.midpoint,body.placement),true);
      }
    }

    // Wire buffers are packed to f32. Use the original Rust vertex whenever
    // its packed coordinate identifies a unique point in this body.
    const vertices=new Map<string,readonly number[]|null>();
    for(const {position} of body.topologyVertices??[]){
      const packed=position.map(Math.fround).join(",");
      const before=vertices.get(packed);
      vertices.set(packed,before===undefined||before?.every((x,i)=>x===position[i])?position:null);
    }
    const endpoint=(p:readonly number[])=>world(vertices.get(p.join(","))??p,body.placement);
    const boundary=new Map<string,Point>(), seenEdges=new Set<string>();
    const groups=new Map<string,{a:Point;b:Point;count:number}>();
    for(let i=0;i<body.edgeSegmentIds.length;i++){
      const id=body.edgeSegmentIds[i],a=endpoint(body.edges[i*2]),b=endpoint(body.edges[i*2+1]);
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
    if(!body.topologyEdgeSnaps)for(const p of boundary.values())end(p);
    for(const [id,{a,b,count}] of groups)if(count===1){
      if(!body.topologyEdgeSnaps)mid(a,b);
      registerPencilReference(segments,JSON.stringify([body.bodyId,id]),a,b);
    }
  }
  const rows=(view.curveCaches??[]).filter(c=>!hiddenCurves.has(c.entityId)&&visible(c.entityId)&&c.positions.length>=2);
  const run=building?undefined:sampledRun(rows);
  for(let i=0;i<rows.length;i++){
    const curve=rows[i];
    if(run&&i===run.start){
      let batch=runs.get(curve);
      if(!batch||batch.rows.length!==run.end-i||batch.rows.some((row,j)=>rows[i+j]!==row)){
        batch={rows:rows.slice(i,run.end),segments:[],points:[],byEdge:new Map()};
        appendExactSnapsV2(batch.points,batch.segments,{...view,caches:[],pointCaches:[],curveCaches:batch.rows},()=>true,hiddenBodies,hiddenCurves,batch);
        runs.set(curve,batch);
      }
      for(const c of batch.points)add(c.kind,c.point);
      const skip=new Set<number>();
      for(const k of seenSegments){
        const j=batch.byEdge.get(k);
        if(j!==undefined)skip.add(j);
      }
      if(!skip.size){
        shareSegmentRun(segments,batch.segments);
      }else{
        for(let j=0;j<batch.segments.length;j++)if(!skip.has(j))segments.push(batch.segments[j]);
      }
      copyPencilReferences(batch.segments,segments);
      priorRun=batch;
      i=run.end-1;
      continue;
    }
    const pts=curve.positions.map(p=>world(p,curve.placement));
    for(let i=1;i<pts.length;i++)seg(pts[i-1]!,pts[i]!);
    const first=pts[0]!, last=pts[pts.length-1]!;
    const closed=key(first)===key(last);
    if(!closed){end(first);end(last);}
    if(curve.representation==="line"){mid(first,last);registerPencilReference(segments,JSON.stringify([curve.entityId]),first,last);continue;}
    if(curve.representation==="conic_polyline"&&pts.length>=3){
      if(!closed){const m=pts[Math.floor((pts.length-1)/2)]!;add("Mid",m);}
      else{
        const sample=pts.slice(0,-1);
        let minX=Infinity,maxX=-Infinity,minY=Infinity,maxY=-Infinity,minZ=Infinity,maxZ=-Infinity;
        for(const p of sample){
          if(p[0]<minX)minX=p[0];if(p[0]>maxX)maxX=p[0];
          if(p[1]<minY)minY=p[1];if(p[1]>maxY)maxY=p[1];
          if(p[2]<minZ)minZ=p[2];if(p[2]>maxZ)maxZ=p[2];
        }
        const center:Point=[(minX+maxX)/2,(minY+maxY)/2,(minZ+maxZ)/2];
        add("Cen",center);
        const {x_axis,y_axis}=curve.placement;
        for(const axis of [[x_axis.x,x_axis.y,x_axis.z],[-x_axis.x,-x_axis.y,-x_axis.z],[y_axis.x,y_axis.y,y_axis.z],[-y_axis.x,-y_axis.y,-y_axis.z]] as const){
          let best=sample[0]!,bestDot=-Infinity;
          for(const p of sample){
            const d=(p[0]-center[0])*axis[0]+(p[1]-center[1])*axis[1]+(p[2]-center[2])*axis[2];
            if(d>bestDot){bestDot=d;best=p;}
          }
          add("Quad",best);
        }
      }
      continue;
    }
    if(curve.representation!=="nurbs_polyline")continue;
    const verts:Point[]=[];
    for(const p of pts){
      const prev=verts[verts.length-1];
      if(!prev||Math.hypot(p[0]-prev[0],p[1]-prev[1],p[2]-prev[2])>1e-9)verts.push(p);
    }
    const isClosed=verts.length>=2&&key(verts[0]!)===key(verts[verts.length-1]!);
    if(isClosed)verts.pop();
    const n=verts.length;
    if(n<2)continue;
    const anchors=new Set<number>();
    if(!isClosed){anchors.add(0);anchors.add(n-1);}
    const unit=(a:Point,b:Point):Point|null=>{
      const dx=b[0]-a[0],dy=b[1]-a[1],dz=b[2]-a[2],len=Math.hypot(dx,dy,dz);
      return len>1e-12?[dx/len,dy/len,dz/len]:null;
    };
    const startIdx=isClosed?0:1, endIdx=isClosed?n:n-1;
    for(let i=startIdx;i<endIdx;i++){
      if(isClosed&&n<3)break;
      const u=unit(verts[(i+n-1)%n]!,verts[i]!),v=unit(verts[i]!,verts[(i+1)%n]!);
      if(u&&v&&u[0]*v[0]+u[1]*v[1]+u[2]*v[2]<0.97){end(verts[i]!);anchors.add(i);}
    }
    const segCount=isClosed?n:n-1;
    for(let i=0;i<segCount;i++){
      const next=(i+1)%n;
      if(anchors.has(i)&&anchors.has(next)){
        mid(verts[i]!,verts[next]!);
        registerPencilReference(segments,JSON.stringify([curve.entityId,i]),verts[i]!,verts[next]!);
      }
    }
  }
}

/** A standalone owner run has no omitted/shared segment offsets; its immutable
 * rows can be composed by the incremental viewport index. */
export function collectExactSnapChunkV2(view:KernelReadProjectionV2) {
  const run:CurveRun={rows:[],points:[],segments:[],byEdge:new Map()};
  appendExactSnapsV2(run.points,run.segments,view,()=>true,new Set(),new Set(),run);
  return {points:run.points,segments:run.segments};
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

function basisFromPlacement(p:KernelDisplayPlacementV2):THREE.Quaternion|undefined {
  const x=new THREE.Vector3(p.x_axis.x,p.x_axis.y,p.x_axis.z);
  const y=new THREE.Vector3(p.y_axis.x,p.y_axis.y,p.y_axis.z);
  const z=new THREE.Vector3(p.normal.x,p.normal.y,p.normal.z);
  if(![x,y,z].every(v=>Number.isFinite(v.x)&&Number.isFinite(v.y)&&Number.isFinite(v.z)&&Math.abs(v.lengthSq()-1)<1e-3))return;
  return new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(x.normalize(),y.normalize(),z.normalize()));
}

export function exactObjectQuaternionV2(
  selection:ExactBatchSelectionV2|undefined,
  instanceQuaternion?:(id:string)=>THREE.Quaternion|undefined,
):THREE.Quaternion|undefined {
  if(selection?.bodies.length){
    return basisFromPlacement(selection.bodies[0].placement);
  }
  if(selection?.instances?.length&&instanceQuaternion){
    const q=instanceQuaternion(selection.instances[0]!);
    if(q)return q;
  }
  if(selection?.curves.length){
    const c=selection.curves[0];
    const p=c.placement;
    const isIdentity=Math.abs(p.x_axis.x-1)<1e-6&&Math.abs(p.x_axis.y)<1e-6&&Math.abs(p.x_axis.z)<1e-6&&
      Math.abs(p.y_axis.x)<1e-6&&Math.abs(p.y_axis.y-1)<1e-6&&Math.abs(p.y_axis.z)<1e-6&&
      Math.abs(p.normal.x)<1e-6&&Math.abs(p.normal.y)<1e-6&&Math.abs(p.normal.z-1)<1e-6;
    if(!isIdentity)return basisFromPlacement(p);
    if(c.positions.length>=2){
      const a=world(c.positions[0],p);
      for(let i=1;i<c.positions.length;i++){
        const b=world(c.positions[i],p);
        const x=new THREE.Vector3(b[0]-a[0],b[1]-a[1],b[2]-a[2]);
        if(x.lengthSq()<=1e-9)continue;
        x.normalize();
        const worldUp=new THREE.Vector3(0,0,1);
        const z=worldUp.addScaledVector(x,-x.dot(worldUp));
        if(z.lengthSq()<=1e-9)z.set(0,1,0).addScaledVector(x,-x.y);
        if(z.lengthSq()<=1e-9)return;
        z.normalize();
        const y=new THREE.Vector3().crossVectors(z,x).normalize();
        return new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(x,y,z));
      }
    }
  }
  return;
}
