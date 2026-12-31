import { Box3, Sphere, Vector3, type Ray } from "three";
import type { SnapSegment } from "./osnap";

// Exact strips are already spatially coherent in knot order. Keep that order
// all the way to the stable distance tie-breaker in osnap.
type Block = { bounds:Box3; sphere:Sphere; from:number; to:number; left?:Block; right?:Block };
type Tree={root:Block;source:SnapSegment[]};
const indices=new WeakMap<SnapSegment[],{trees:Tree[];closed:SnapSegment[]}>();
const sharedRuns=new WeakMap<SnapSegment[],{offset:number;run:SnapSegment[]}>();

// Reuse immutable, undivided runs only. A duplicate removed during merge
// changes the offsets and needs its own tree.
export function shareSegmentRun(all:SnapSegment[] | null | undefined,run:SnapSegment[] | null | undefined){
  if(!Array.isArray(all)||!Array.isArray(run))return;
  if(run.length<=leafSize){all.push(...run);return;}
  if(!indices.has(run))prepareSegmentIndex(run);
  sharedRuns.set(all,{offset:all.length,run});
}
const leafSize=48;

export function prepareSegmentIndex(segments:SnapSegment[] | null | undefined,force=false){
  if(!Array.isArray(segments))return;
  const list=segments;
  const range=sharedRuns.get(list);
  if((!range&&!force&&list.length<=leafSize)||!list.length&&!range)return;
  const point=new Vector3();
  function build(from:number,to:number):Block{
    if(to-from<=leafSize){
      const bounds=new Box3();
      for(let i=from;i<to;i++){
        const seg=list[i];
        if(!seg) continue;
        if(Array.isArray(seg.a)&&seg.a.length>=3&&seg.a.every(Number.isFinite)) bounds.expandByPoint(point.fromArray(seg.a));
        if(Array.isArray(seg.b)&&seg.b.length>=3&&seg.b.every(Number.isFinite)) bounds.expandByPoint(point.fromArray(seg.b));
      }
      return {from,to,bounds,sphere:bounds.getBoundingSphere(new Sphere())};
    }
    const middle=Math.floor((from+to)/2);
    const left=build(from,middle),right=build(middle,to);
    const bounds=left.bounds.clone().union(right.bounds);
    return {from,to,left,right,bounds,sphere:bounds.getBoundingSphere(new Sphere())};
  }
  if(!range){
    indices.set(list,{trees:[{root:build(0,list.length),source:list}],closed:list.filter((s)=>!!s&&s.closedCurve===true)});
    return;
  }
  // Insert the immutable tree between the local prefix and suffix. Its
  // leaves still address the original array even on a body-only delta.
  const shared=indices.get(range.run);
  if(!shared){ indices.set(list,{trees:[{root:build(0,list.length),source:list}],closed:list.filter((s)=>!!s&&s.closedCurve===true)}); return; }
  const first=Math.max(0,Math.min(range.offset,list.length));
  const trees=shared.trees.slice();
  if(first)trees.unshift({root:build(0,first),source:list});
  if(first<list.length)trees.push({root:build(first,list.length),source:list});
  const closed=list.slice(0,first).filter((s)=>!!s&&s.closedCurve===true)
    .concat(shared.closed,list.slice(first).filter((s)=>!!s&&s.closedCurve===true));
  indices.set(list,{trees,closed});
}
/** Compose source-ordered immutable runs; unchanged runs retain their trees. */
export function composeSegmentIndex(segments:SnapSegment[],runs:readonly SnapSegment[][]){
  const trees:Tree[]=[],closed:SnapSegment[]=[];
  for(const run of runs){
    if(!run.length)continue;
    if(!indices.has(run))prepareSegmentIndex(run,true);
    const index=indices.get(run);
    if(index){trees.push(...index.trees);for(const segment of index.closed)closed.push(segment);}
  }
  indices.set(segments,{trees,closed});
}

export function hasSnapSegments(segments:SnapSegment[] | null | undefined){
  if(!Array.isArray(segments)) return sharedRuns.has(segments as any);
  return segments.length>0||sharedRuns.has(segments);
}

export function closedSegments(segments:SnapSegment[] | null | undefined){
  if(!Array.isArray(segments)) return [];
  const c=indices.get(segments)?.closed;
  if(Array.isArray(c)) return c;
  return segments.filter((s)=>!!s&&s.closedCurve===true);
}

export function segmentAperture(segments:SnapSegment[] | null | undefined,ray:Ray,pixels:number,perspScale:number,orthoScale:number){
  const hits:SnapSegment[]=[];
  visitSegmentAperture(segments,ray,()=> (Number.isFinite(pixels)?pixels:0),perspScale,orthoScale,seg=>hits.push(seg));
  return hits;
}

// A full nearest-hit window can only tighten. Re-read its outer radius
// before visiting a subtree, without changing source order for equal hits.
export function visitSegmentAperture(segments:SnapSegment[] | null | undefined,ray:Ray,pixels:()=>number,perspScale:number,orthoScale:number,accept:(seg:SnapSegment)=>void){
  if(!Array.isArray(segments)){ if(typeof accept==="function"){}; return; }
  if(typeof accept!=="function") return;
  if(!ray) { for(const segment of segments) if(segment) accept(segment); return; }
  const index=indices.get(segments);
  if(!index){for(const segment of segments) if(segment) accept(segment);return;}
  const offset=new Vector3();
  const expanded=new Box3();
  function visit(node:Block,source:SnapSegment[]){
    if(!node) return;
    if(!Array.isArray(source)) return;
    let px=0;
    try { const v=pixels(); if(Number.isFinite(v)) px=v; } catch { px=0; }
    const safeOrtho = Number.isFinite(orthoScale) && orthoScale >= 0 ? orthoScale : 0;
    const safePersp = Number.isFinite(perspScale) ? perspScale : 0;
    if (!safePersp) {
      // The ray intersects the inflated box for every point in the
      // orthographic aperture, including in rotated parallel views.
      if(!node.bounds) return;
      if(!ray.intersectsBox(expanded.copy(node.bounds).expandByScalar(px*Math.max(1e-6,safeOrtho))))return;
    } else {
      if(!node.sphere) return;
      const {center,radius}=node.sphere;
      if(!center || !Number.isFinite(radius)) return;
      // Any closest point on the ray has depth no greater than the block's
      // far support. Inflate by the same pixel cone used by the narrow phase.
      const far=Math.max(0,offset.subVectors(center,ray.origin).dot(ray.direction)+radius);
      const limit=radius+px*Math.max(1e-6,far*safePersp,safeOrtho);
      if(!Number.isFinite(limit)) return;
      if(ray.distanceSqToPoint(center)>limit*limit)return;
    }
    if(node.left&&node.right){visit(node.left,source);visit(node.right,source);return;}
    const from=Math.max(0,node.from||0), to=Math.min(source.length,node.to||0);
    for(let i=from;i<to;i++) if(source[i]) accept(source[i]);
  }
  for(const tree of index.trees||[]) if(tree) visit(tree.root,tree.source||segments);
}
