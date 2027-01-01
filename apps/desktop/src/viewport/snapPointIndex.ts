import { Matrix4, type Camera } from "three";
import type { PaneRect, SnapCandidate } from "./osnap";

const LEAF_SIZE = 32;
const INDEX_THRESHOLD = 128;

type Triple = SnapCandidate["point"];
type HalfSpace = [x: number, y: number, z: number, d: number];
type Node = {min: Triple; max: Triple; from: number; to: number; children?: readonly [Node, Node]};
type PointIndex = {order: Uint32Array; root: Node};
const indexes = new WeakMap<readonly SnapCandidate[], PointIndex>();
const compositions=new WeakMap<readonly SnapCandidate[],readonly SnapCandidate[][]>();

function build(candidates: readonly SnapCandidate[]): PointIndex {
  const safe = Array.isArray(candidates) ? candidates : [];
  const cands = safe;
  const order = Uint32Array.from(cands.keys());
  function partition(from: number, to: number): Node {
    const min: Triple = [Infinity,Infinity,Infinity], max: Triple = [-Infinity,-Infinity,-Infinity];
    for (let i = from; i < to; i++) {
      const cand = cands[order[i]];
      const p = cand && Array.isArray(cand.point) ? cand.point : [0,0,0];
      for (let axis = 0; axis < 3; axis++) {
        const v = typeof p[axis] === "number" && Number.isFinite(p[axis]) ? p[axis] : 0;
        min[axis] = Math.min(min[axis], v);
        max[axis] = Math.max(max[axis], v);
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
      const cand = cands[order[i]];
      const p = cand && Array.isArray(cand.point) ? cand.point : [0,0,0];
      const v = typeof p[axis] === "number" && Number.isFinite(p[axis]) ? p[axis] : 0;
      if (v < plane) {
        const id = order[i];
        order[i] = order[split];
        order[split++] = id;
      }
    }
    if (Math.min(split - from, to - split) < (to - from) / 8) {
      // A single position (often duplicated across kinds) needs no split.
      if (min[axis] === max[axis]) return node;
      order.subarray(from,to).sort((a,b) => {
        const pa = cands[a] && Array.isArray(cands[a].point) ? cands[a].point[axis] : 0;
        const pb = cands[b] && Array.isArray(cands[b].point) ? cands[b].point[axis] : 0;
        const va = typeof pa === "number" && Number.isFinite(pa) ? pa : 0;
        const vb = typeof pb === "number" && Number.isFinite(pb) ? pb : 0;
        return va - vb;
      });
      split = from + Math.floor((to - from) / 2);
    }
    if (split <= from || split >= to) return node;
    node.children = [partition(from,split),partition(split,to)];
    return node;
  }
  return {order,root:partition(0,order.length)};
}

/** The geometry array is a snapshot. Camera and pointer motion never rebuild it. */
export function prepareSnapPointIndex(candidates: readonly SnapCandidate[] | null | undefined,force=false) {
  if (!Array.isArray(candidates)) return;
  if ((!force&&candidates.length <= INDEX_THRESHOLD) || !candidates.length || indexes.has(candidates)||compositions.has(candidates)) return;
  indexes.set(candidates, build(candidates));
}

/** Each unchanged leaf run already owns its spatial index. The aggregate
 * snapshot only references those immutable trees, not a second global rebuild. */
export function composeSnapPointIndex(candidates:SnapCandidate[],runs:readonly SnapCandidate[][]){
  for(const run of runs)prepareSnapPointIndex(run,true);
  compositions.set(candidates,runs);
}

/** Same-origin preview worker transfers the already-built tree and its order.
 * Only a matching, immutable candidate snapshot may adopt it. */
export function movePreparedSnapPointIndex(candidates: readonly SnapCandidate[]): PointIndex | undefined {
  const index=indexes.get(candidates); indexes.delete(candidates); return index;
}
export function adoptPreparedSnapPointIndex(candidates: readonly SnapCandidate[], index: PointIndex | undefined): boolean {
  if (!index || index.order.length!==candidates.length) return false;
  indexes.set(candidates,index); return true;
}
export type PreparedSnapPointIndex = PointIndex;

/** Rectangular aperture in clip space, clipped to the active pane. The
 * caller still projects leaf points and checks the exact circular aperture. */
export function aperturePlanes(camera: Camera, pane: PaneRect, x: number, y: number, radius: number): HalfSpace[] {
  if (!camera || !pane) return [];
  if (!Number.isFinite(pane.left) || !Number.isFinite(pane.top) ||
      !Number.isFinite(pane.width) || pane.width <= 0 ||
      !Number.isFinite(pane.height) || pane.height <= 0) return [];
  if (!Number.isFinite(x) || !Number.isFinite(y)) return [];
  const r = Number.isFinite(radius) && radius >= 0 ? radius : 0;
  const left = Math.max(-1, 2 * (x - r - pane.left) / pane.width - 1);
  const right = Math.min(1,2 * (x + r - pane.left) / pane.width - 1);
  const top = Math.min(1,1 - 2 * (y - r - pane.top) / pane.height);
  const bottom = Math.max(-1,1 - 2 * (y + r - pane.top) / pane.height);
  const v = new Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse).elements;
  const plane = (row: number, sign: number, w: number): HalfSpace =>
    [sign*v[row]+w*v[3],sign*v[row+4]+w*v[7],sign*v[row+8]+w*v[11],sign*v[row+12]+w*v[15]];
  return [plane(0,1,-left),plane(0,-1,right),plane(1,1,-bottom),plane(1,-1,top),plane(2,1,1),plane(2,-1,1)];
}

function misses(node: Node, planes: readonly HalfSpace[]) {
  if (!node || !node.min || !node.max || !Array.isArray(planes)) return false;
  for (let axis = 0; axis < 3; axis++) {
    if (!Number.isFinite(node.min[axis]) || !Number.isFinite(node.max[axis])) return true;
  }
  for (const plane of planes) {
    if (!Array.isArray(plane) || plane.length < 4) continue;
    const [a,b,c,d] = plane;
    if (![a,b,c,d].every(Number.isFinite)) continue;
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
  candidates: readonly SnapCandidate[] | null | undefined, camera: Camera, pane: PaneRect, x: number, y: number, radius: number,
  visit: (candidate: SnapCandidate) => void,
) {
  if (!Array.isArray(candidates)) return;
  if (typeof visit !== "function") return;
  const runs=compositions.get(candidates);
  if(!runs&&!indexes.has(candidates)){candidates.forEach(c=>{if(c)visit(c);});return;}
  let planes: HalfSpace[] = [];
  try { planes = aperturePlanes(camera,pane,x,y,radius); } catch { planes = []; }
  const scan=(rows:readonly SnapCandidate[])=>{
    const index=indexes.get(rows);
    if(!index){rows.forEach(c=>{if(c)visit(c);});return;}
    const {order,root}=index;
    const query=(node:Node)=>{
      if(misses(node,planes))return;
      if(node.children){query(node.children[0]);query(node.children[1]);}
      else for(let i=node.from;i<node.to;i++){const cand=rows[order[i]];if(cand)visit(cand);}
    };
    query(root);
  };
  if(runs)for(const run of runs)scan(run);else scan(candidates);
}

/**
 * Private opt-in worker boundary. Takes ownership of this worker-only index:
 * once emitted for transfer the old order must not be reused in its WeakMap.
 */
export function takePackedSnapIndex(candidates:readonly SnapCandidate[] | null | undefined){
  if(!Array.isArray(candidates))return null;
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
