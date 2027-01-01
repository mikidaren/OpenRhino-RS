import {describe,expect,it} from "vitest";
import type {SnapCandidate} from "./osnap";
import {prepareSnapPointIndex,takePackedSnapIndex} from "./snapPointIndex";

const LEAF_SIZE=32;
type Triple=SnapCandidate["point"];
type Node={min:Triple;max:Triple;from:number;to:number;children?:readonly [Node,Node]};
type PointIndex={order:Uint32Array;root:Node};

// Frozen prepack-free implementation. This oracle deliberately retains the
// renderer's original coordinate sanitization and recursive traversal.
function referenceBuild(candidates: readonly SnapCandidate[]): PointIndex {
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

function referencePacked(rows:SnapCandidate[]){
  const index=referenceBuild(rows);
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
const bytes=(array:ArrayBufferView)=>new Uint8Array(array.buffer,array.byteOffset,array.byteLength);
function assertExact(rows:SnapCandidate[]){
  const original=referencePacked(rows);
  prepareSnapPointIndex(rows,true);
  const actual=takePackedSnapIndex(rows);
  expect(actual).not.toBeNull();
  expect(bytes(actual!.bounds)).toEqual(bytes(original.bounds));
  expect(bytes(actual!.links)).toEqual(bytes(original.links));
  expect(bytes(actual!.order)).toEqual(bytes(original.order));
}
const candidate=(point:unknown)=>({kind:"End",point}) as SnapCandidate;

describe("native snap spatial index exact traversal",()=>{
  it("preserves all bounds and leaf order for repeated architectural grid points and multiple snap kinds",()=>{
    const rows:SnapCandidate[]=[];
    // Rotated decimal bay locations, shared corners, repeated point kinds,
    // and sub-millimetre distinct details. No random input.
    const theta=Math.PI/6,c=Math.cos(theta),s=Math.sin(theta);
    for(let floor=0;floor<4;floor++)for(let i=0;i<24;i++)for(let j=0;j<12;j++){
      const x=i*3.15+.15,y=j*2.3+.23,z=floor*3.001;
      const point:[number,number,number]=[c*x-s*y,s*x+c*y,z];
      rows.push({kind:"End",point},{kind:"Vertex",point:[...point]},{kind:"Mid",point:[point[0]+1e-4,point[1],point[2]]});
    }
    assertExact(rows);
  });
  it("preserves equal-coordinate ties, signed zero and near-subnormal points",()=>{
    assertExact(Array.from({length:129},(_,i)=>candidate([i%3,-0,0])));
    assertExact(Array.from({length:129},()=>candidate([-0,0,0])));
    assertExact(Array.from({length:129},(_,i)=>candidate([i===128?2:1,i%4===0?Number.MIN_VALUE:-0,0])));
  });
  it("preserves stable median fallback and split axes for extreme outliers",()=>{
    assertExact(Array.from({length:129},(_,i)=>candidate([i===128?1e100:i%2,0,0])));
    assertExact(Array.from({length:513},(_,i)=>candidate([i%23===0?-1e100:i%7,i%31===0?1e100:Math.floor(i/7),-0])));
  });
  it("preserves the existing malformed and sparse input sanitizer",()=>{
    const rows=Array.from({length:129},(_,i)=>candidate(i%3===0?null:i%3===1?[0,Infinity,NaN]:[0,"1",-0]));
    delete rows[9];
    rows[7]=null as unknown as SnapCandidate;
    rows[8]={point:{x:0,y:1,z:2}} as unknown as SnapCandidate;
    assertExact(rows);
  });
});
