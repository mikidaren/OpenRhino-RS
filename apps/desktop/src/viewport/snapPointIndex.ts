import { Matrix4, type Camera } from "three";
import type { PaneRect, SnapCandidate } from "./osnap";

const LEAF_SIZE = 32;
const INDEX_THRESHOLD = 128;

type Triple = SnapCandidate["point"];
type HalfSpace = [x: number, y: number, z: number, d: number];
type Node = {min: Triple; max: Triple; from: number; to: number; children?: readonly [Node, Node]};
type PointIndex = {order: Uint32Array; root: Node};
const indexes = new WeakMap<readonly SnapCandidate[], PointIndex>();

function build(candidates: readonly SnapCandidate[]): PointIndex {
  const order = Uint32Array.from(candidates.keys());
  function partition(from: number, to: number): Node {
    const min: Triple = [Infinity,Infinity,Infinity], max: Triple = [-Infinity,-Infinity,-Infinity];
    for (let i = from; i < to; i++) {
      const p = candidates[order[i]].point;
      for (let axis = 0; axis < 3; axis++) {
        min[axis] = Math.min(min[axis],p[axis]);
        max[axis] = Math.max(max[axis],p[axis]);
      }
    }
    const node: Node = {min,max,from,to};
    if (to - from <= LEAF_SIZE) return node;
    let axis = 0;
    for (let j = 1; j < 3; j++) {
      if (max[j] - min[j] > max[axis] - min[axis]) axis = j;
    }
    // Split spatially, using the median when an outlier would otherwise
    // create a long chain of one-point branches.
    const plane = .5 * min[axis] + .5 * max[axis];
    let split = from;
    for (let i = from; i < to; i++) {
      if (candidates[order[i]].point[axis] < plane) {
        const id = order[i];
        order[i] = order[split];
        order[split++] = id;
      }
    }
    if (Math.min(split - from, to - split) < (to - from) / 8) {
      // A single position (often duplicated across kinds) needs no split.
      if (min[axis] === max[axis]) return node;
      order.subarray(from,to).sort((a,b) => candidates[a].point[axis] - candidates[b].point[axis]);
      split = from + Math.floor((to - from) / 2);
    }
    node.children = [partition(from,split),partition(split,to)];
    return node;
  }
  return {order,root:partition(0,order.length)};
}

/** The geometry array is a snapshot. Camera and pointer motion never rebuild it. */
export function prepareSnapPointIndex(candidates: readonly SnapCandidate[]) {
  if (candidates.length <= INDEX_THRESHOLD || indexes.has(candidates)) return;
  indexes.set(candidates,build(candidates));
}

/** Rectangular aperture in clip space, clipped to the active pane. The
 * caller still projects leaf points and checks the exact circular aperture. */
export function aperturePlanes(camera: Camera, pane: PaneRect, x: number, y: number, radius: number): HalfSpace[] {
  const left = Math.max(-1,2 * (x - radius - pane.left) / pane.width - 1);
  const right = Math.min(1,2 * (x + radius - pane.left) / pane.width - 1);
  const top = Math.min(1,1 - 2 * (y - radius - pane.top) / pane.height);
  const bottom = Math.max(-1,1 - 2 * (y + radius - pane.top) / pane.height);
  const v = new Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse).elements;
  const plane = (row: number, sign: number, w: number): HalfSpace =>
    [sign*v[row]+w*v[3],sign*v[row+4]+w*v[7],sign*v[row+8]+w*v[11],sign*v[row+12]+w*v[15]];
  return [plane(0,1,-left),plane(0,-1,right),plane(1,1,-bottom),plane(1,-1,top),plane(2,1,1),plane(2,-1,1)];
}

function misses(node: Node, planes: readonly HalfSpace[]) {
  for (const [a,b,c,d] of planes) {
    const x = a * (a < 0 ? node.min[0] : node.max[0]);
    const y = b * (b < 0 ? node.min[1] : node.max[1]);
    const z = c * (c < 0 ? node.min[2] : node.max[2]);
    // Reject only when the support corner is safely outside, including
    // numeric cancellation at the pane, near and far boundaries.
    if (x+y+z+d < -32 * Number.EPSILON * (1 + Math.abs(x)+Math.abs(y)+Math.abs(z)+Math.abs(d))) return true;
  }
  return false;
}

export function visitSnapPointAperture(
  candidates: readonly SnapCandidate[], camera: Camera, pane: PaneRect, x: number, y: number, radius: number,
  visit: (candidate: SnapCandidate) => void,
) {
  const index = indexes.get(candidates);
  if (!index) {
    candidates.forEach(visit);
    return;
  }
  const {order,root} = index;
  const planes = aperturePlanes(camera,pane,x,y,radius);
  const query = (node: Node) => {
    if (misses(node,planes)) return;
    if (node.children) {
      query(node.children[0]);
      query(node.children[1]);
    } else {
      for (let i = node.from; i < node.to; i++) visit(candidates[order[i]]);
    }
  };
  query(root);
}

/**
 * Private opt-in worker boundary. Takes ownership of this worker-only index:
 * once emitted for transfer the old order must not be reused in its WeakMap.
 */
export function takePackedSnapIndex(candidates:readonly SnapCandidate[]){
  const index=indexes.get(candidates);
  if(!index)return null;
  indexes.delete(candidates);
  const queue=[index.root],ids=new Map<Node,number>([[index.root,0]]);
  for(let i=0;i<queue.length;i++)for(const child of queue[i].children??[]){
    ids.set(child,queue.length);queue.push(child);
  }
  const bounds=new Float64Array(queue.length*6),links=new Uint32Array(queue.length*4);
  for(let i=0;i<queue.length;i++){
    const node=queue[i],b=i*6,k=i*4, kids=node.children;
    bounds.set(node.min,b);bounds.set(node.max,b+3);
    links[k]=node.from;links[k+1]=node.to;
    links[k+2]=kids?ids.get(kids[0])!:0xffffffff;links[k+3]=kids?ids.get(kids[1])!:0xffffffff;
  }
  return {bounds,links,order:index.order};
}
