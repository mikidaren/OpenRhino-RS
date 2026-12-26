import { Box3, Sphere, Vector3, type Ray } from "three";
import type { SnapSegment } from "./osnap";

// Exact strips are already spatially coherent in knot order. Keep that order
// all the way to the stable distance tie-breaker in osnap.
type Block = { sphere:Sphere; from:number; to:number; left?:Block; right?:Block };
const indices=new WeakMap<SnapSegment[],{root:Block;closed:SnapSegment[]}>();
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
  indices.set(segments,{root:build(0,segments.length),closed:segments.filter(s=>s.closedCurve)});
}

export function closedSegments(segments:SnapSegment[]){
  return indices.get(segments)?.closed??segments;
}

export function segmentAperture(segments:SnapSegment[],ray:Ray,pixels:number,perspScale:number,orthoScale:number){
  const index=indices.get(segments);
  if(!index)return segments;
  const hits:SnapSegment[]=[];
  const offset=new Vector3();
  function visit(node:Block){
    const {center,radius}=node.sphere;
    // Any closest point on the ray has depth no greater than the block's
    // far support. Inflate by the same pixel cone used by the narrow phase.
    const far=Math.max(0,offset.subVectors(center,ray.origin).dot(ray.direction)+radius);
    const limit=radius+pixels*Math.max(1e-6,far*perspScale,orthoScale);
    if(ray.distanceSqToPoint(center)>limit*limit)return;
    if(node.left&&node.right){visit(node.left);visit(node.right);return;}
    for(let i=node.from;i<node.to;i++)hits.push(segments[i]);
  }
  visit(index.root);
  return hits;
}
