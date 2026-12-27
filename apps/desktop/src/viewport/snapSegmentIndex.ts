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
export function shareSegmentRun(all:SnapSegment[],run:SnapSegment[]){
  if(run.length<=leafSize){all.push(...run);return;}
  if(!indices.has(run))prepareSegmentIndex(run);
  sharedRuns.set(all,{offset:all.length,run});
}
const leafSize=48;

export function prepareSegmentIndex(segments:SnapSegment[]){
  const range=sharedRuns.get(segments);
  if(!range&&segments.length<=leafSize)return;
  const point=new Vector3();
  function build(from:number,to:number):Block{
    if(to-from<=leafSize){
      const bounds=new Box3();
      for(let i=from;i<to;i++){
        const {a,b}=segments[i];
        bounds.expandByPoint(point.fromArray(a));
        bounds.expandByPoint(point.fromArray(b));
      }
      return {from,to,bounds,sphere:bounds.getBoundingSphere(new Sphere())};
    }
    const middle=Math.floor((from+to)/2);
    const left=build(from,middle),right=build(middle,to);
    const bounds=left.bounds.clone().union(right.bounds);
    return {from,to,left,right,bounds,sphere:bounds.getBoundingSphere(new Sphere())};
  }
  if(!range){
    indices.set(segments,{trees:[{root:build(0,segments.length),source:segments}],closed:segments.filter(s=>s.closedCurve)});
    return;
  }
  // Insert the immutable tree between the local prefix and suffix. Its
  // leaves still address the original array even on a body-only delta.
  const shared=indices.get(range.run)!;
  const first=range.offset;
  const trees=shared.trees.slice();
  if(first)trees.unshift({root:build(0,first),source:segments});
  if(first<segments.length)trees.push({root:build(first,segments.length),source:segments});
  const closed=segments.slice(0,first).filter(s=>s.closedCurve)
    .concat(shared.closed,segments.slice(first).filter(s=>s.closedCurve));
  indices.set(segments,{trees,closed});
}
export function hasSnapSegments(segments:SnapSegment[]){
  return segments.length>0||sharedRuns.has(segments);
}

export function closedSegments(segments:SnapSegment[]){
  return indices.get(segments)?.closed??segments;
}

export function segmentAperture(segments:SnapSegment[],ray:Ray,pixels:number,perspScale:number,orthoScale:number){
  const hits:SnapSegment[]=[];
  visitSegmentAperture(segments,ray,()=>pixels,perspScale,orthoScale,seg=>hits.push(seg));
  return hits;
}

// A full nearest-hit window can only tighten. Re-read its outer radius
// before visiting a subtree, without changing source order for equal hits.
export function visitSegmentAperture(segments:SnapSegment[],ray:Ray,pixels:()=>number,perspScale:number,orthoScale:number,accept:(seg:SnapSegment)=>void){
  const index=indices.get(segments);
  if(!index){for(const segment of segments)accept(segment);return;}
  const offset=new Vector3();
  const {origin,direction}=ray;
  const axial=!perspScale && Number(direction.x===0)+Number(direction.y===0)+Number(direction.z===0)===2;
  function visit(node:Block,source:SnapSegment[]){
    if (axial) {
      // In a world-axis parallel view each block projects to a rectangle.
      // A sphere around a long strip would include many unrelated rows.
      const d=pixels()*Math.max(1e-6,orthoScale);
      const {min,max}=node.bounds;
      if ((!direction.x && (origin.x<min.x-d || origin.x>max.x+d)) ||
          (!direction.y && (origin.y<min.y-d || origin.y>max.y+d)) ||
          (!direction.z && (origin.z<min.z-d || origin.z>max.z+d))) return;
    } else {
      const {center,radius}=node.sphere;
      // Any closest point on the ray has depth no greater than the block's
      // far support. Inflate by the same pixel cone used by the narrow phase.
      const far=Math.max(0,offset.subVectors(center,ray.origin).dot(ray.direction)+radius);
      const limit=radius+pixels()*Math.max(1e-6,far*perspScale,orthoScale);
      if(ray.distanceSqToPoint(center)>limit*limit)return;
    }
    if(node.left&&node.right){visit(node.left,source);visit(node.right,source);return;}
    for(let i=node.from;i<node.to;i++)accept(source[i]);
  }
  for(const tree of index.trees)visit(tree.root,tree.source);
}
