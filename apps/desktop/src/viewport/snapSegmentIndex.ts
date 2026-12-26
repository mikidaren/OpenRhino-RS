import { Box3, Sphere, Vector3, type Ray } from "three";
import type { SnapSegment } from "./osnap";

// Exact strips are already spatially coherent in knot order. Keep that order
// all the way to the stable distance tie-breaker in osnap.
type Block = { sphere:Sphere; from:number; to:number; left?:Block; right?:Block };
type Tree={root:Block;offset:number};
const indices=new WeakMap<SnapSegment[],{trees:Tree[];closed:SnapSegment[]}>();
const sharedRuns=new WeakMap<SnapSegment[],{offset:number;run:SnapSegment[]}>();

// Reuse immutable, undivided runs only. A duplicate removed during merge
// changes the offsets and needs its own tree.
export function shareSegmentRun(all:SnapSegment[],run:SnapSegment[]){
  if(!indices.has(run))prepareSegmentIndex(run);
  sharedRuns.set(all,{offset:all.length,run});
}
const leafSize=48;

export function prepareSegmentIndex(segments:SnapSegment[]){
  if(segments.length<=leafSize)return;
  const point=new Vector3();
  function build(from:number,to:number):Block{
    if(to-from<=leafSize){
      const bounds=new Box3();
      for(let i=from;i<to;i++){
        const {a,b}=segments[i];
        bounds.expandByPoint(point.fromArray(a));
        bounds.expandByPoint(point.fromArray(b));
      }
      return {from,to,sphere:bounds.getBoundingSphere(new Sphere())};
    }
    const middle=Math.floor((from+to)/2);
    const left=build(from,middle),right=build(middle,to);
    const sphere=left.sphere.clone().union(right.sphere);
    return {from,to,left,right,sphere};
  }
  const range=sharedRuns.get(segments);
  const shared=range&&indices.get(range.run);
  if(!range||!shared){
    indices.set(segments,{trees:[{root:build(0,segments.length),offset:0}],closed:segments.filter(s=>s.closedCurve)});
    return;
  }
  const first=range.offset,end=first+range.run.length;
  const trees=shared.trees.map(t=>({root:t.root,offset:first+t.offset}));
  if(first)trees.unshift({root:build(0,first),offset:0});
  if(end<segments.length)trees.push({root:build(end,segments.length),offset:0});
  const closed=segments.slice(0,first).filter(s=>s.closedCurve)
    .concat(shared.closed,segments.slice(end).filter(s=>s.closedCurve));
  indices.set(segments,{trees,closed});
}

export function closedSegments(segments:SnapSegment[]){
  return indices.get(segments)?.closed??segments;
}

export function segmentAperture(segments:SnapSegment[],ray:Ray,pixels:number,perspScale:number,orthoScale:number){
  const index=indices.get(segments);
  if(!index)return segments;
  const hits:SnapSegment[]=[];
  const offset=new Vector3();
  function visit(node:Block,base:number){
    const {center,radius}=node.sphere;
    // Any closest point on the ray has depth no greater than the block's
    // far support. Inflate by the same pixel cone used by the narrow phase.
    const far=Math.max(0,offset.subVectors(center,ray.origin).dot(ray.direction)+radius);
    const limit=radius+pixels*Math.max(1e-6,far*perspScale,orthoScale);
    if(ray.distanceSqToPoint(center)>limit*limit)return;
    if(node.left&&node.right){visit(node.left,base);visit(node.right,base);return;}
    for(let i=node.from;i<node.to;i++)hits.push(segments[base+i]);
  }
  for(const tree of index.trees)visit(tree.root,tree.offset);
  return hits;
}
