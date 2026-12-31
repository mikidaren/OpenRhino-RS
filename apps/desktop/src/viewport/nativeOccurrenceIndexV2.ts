import {Box3,BufferGeometry,Frustum,Matrix4,Ray} from "three";

/** A presentation occurrence, never an editable geometry authority. The
 * geometry belongs to the caller's prototype cache; the index never disposes,
 * clones or rewrites it. A changed prototype must be published as a new buffer. */
export type NativeOccurrenceIdentityV2=Readonly<{
  instanceId:string;instancePath:readonly string[];objectId:string;
}>;
export type NativeOccurrenceV2=NativeOccurrenceIdentityV2&Readonly<{
  geometry:BufferGeometry;transform:Matrix4;
}>;
type Leaf={box:Box3;row:NativeOccurrenceV2;order:number;parent?:Branch};
type Branch={box:Box3;left:Node;right:Node;parent?:Branch};
type Node=Leaf|Branch;
const isLeaf=(n:Node):n is Leaf=>"row" in n;
const key=(r:NativeOccurrenceIdentityV2)=>JSON.stringify([r.instanceId,r.instancePath,r.objectId]);
const finiteBox=(box:Box3)=>!box.isEmpty()&&[...box.min.toArray(),...box.max.toArray()].every(Number.isFinite);

function makeLeaf(row:NativeOccurrenceV2,order:number):Leaf {
  if(!row.geometry.boundingBox)row.geometry.computeBoundingBox();
  const local=row.geometry.boundingBox;
  if(!local||!finiteBox(local)||!row.transform.elements.every(Number.isFinite))
    throw new RangeError("Invalid native occurrence bounds");
  const box=local.clone().applyMatrix4(row.transform);
  if(!finiteBox(box))throw new RangeError("Invalid transformed native occurrence bounds");
  return {box,row:{...row,instancePath:[...row.instancePath],transform:row.transform.clone()},order};
}
function join(left:Node,right:Node,parent?:Branch):Branch {
  const n:Branch={box:left.box.clone().union(right.box),left,right,parent};
  left.parent=n;right.parent=n;
  return n;
}
function build(nodes:Leaf[]):Node {
  if(nodes.length===1)return nodes[0];
  const box=new Box3();
  nodes.forEach(n=>box.union(n.box));
  const extent=box.max.clone().sub(box.min);
  const axis=extent.x>=extent.y&&extent.x>=extent.z?"x":extent.y>=extent.z?"y":"z";
  nodes.sort((a,b)=>(a.box.min[axis]+a.box.max[axis])-(b.box.min[axis]+b.box.max[axis]));
  const mid=nodes.length>>1;
  return join(build(nodes.slice(0,mid)),build(nodes.slice(mid)));
}
function refit(parent:Branch|undefined){
  for(let n=parent;n;n=n.parent)n.box.copy(n.left.box).union(n.right.box);
}
function cost(box:Box3):number {
  const {min,max}=box,x=max.x-min.x,y=max.y-min.y,z=max.z-min.z;
  return x*y+y*z+z*x;
}

/** Conservative broad phase over shared prototype geometry in committed world
 * coordinates. Results preserve insertion order for existing picker tie rules.
 * Always perform the caller's narrow phase with exact renderer geometry, current
 * revision/lease, visibility, locking, occlusion and occurrence-root semantics. */
export class NativeOccurrenceIndexV2 {
  #root?:Node;
  #rows=new Map<string,Leaf>();
  #next=0;
  constructor(rows:readonly NativeOccurrenceV2[]=[]){
    const leaves=rows.map(row=>{
      const id=key(row);
      if(this.#rows.has(id))throw new Error("Duplicate native occurrence identity");
      const leaf=makeLeaf(row,this.#next++);
      this.#rows.set(id,leaf);return leaf;
    });
    if(leaves.length)this.#root=build(leaves);
  }
  get size(){return this.#rows.size;}
  get(id:NativeOccurrenceIdentityV2):NativeOccurrenceV2|undefined{return this.#rows.get(key(id))?.row;}
  bounds(){return this.#root?.box.clone();}
  upsert(row:NativeOccurrenceV2):boolean {
    const id=key(row),previous=this.#rows.get(id);
    if(previous&&previous.row.geometry===row.geometry&&previous.row.transform.equals(row.transform))return false;
    const leaf=makeLeaf(row,previous?.order??this.#next++);
    if(previous){
      // Refit ancestors for a changed placement without rebuilding unrelated
      // prototypes or tree nodes. Replace the leaf in place.
      const parent=previous.parent;
      leaf.parent=parent;
      if(!parent)this.#root=leaf;
      else if(parent.left===previous)parent.left=leaf;
      else parent.right=leaf;
      refit(parent);
    }else this.#insert(leaf);
    this.#rows.set(id,leaf);return true;
  }
  #insert(leaf:Leaf) {
    if(!this.#root){this.#root=leaf;return;}
    const merged=new Box3();
    let n=this.#root;
    while(!isLeaf(n)){
      const score=(child:Node)=>cost(merged.copy(child.box).union(leaf.box))-cost(child.box);
      n=score(n.left)<=score(n.right)?n.left:n.right;
    }
    const parent=n.parent,branch=join(n,leaf,parent);
    if(!parent)this.#root=branch;
    else if(parent.left===n)parent.left=branch;
    else parent.right=branch;
    refit(parent);
  }
  remove(id:NativeOccurrenceIdentityV2):boolean {
    const k=key(id),leaf=this.#rows.get(k);if(!leaf)return false;
    this.#rows.delete(k);
    const parent=leaf.parent;
    if(!parent){this.#root=undefined;return true;}
    const sibling=parent.left===leaf?parent.right:parent.left,ancestor=parent.parent;
    sibling.parent=ancestor;
    if(!ancestor)this.#root=sibling;
    else if(ancestor.left===parent)ancestor.left=sibling;
    else ancestor.right=sibling;
    refit(ancestor);
    return true;
  }
  #query(test:(box:Box3)=>boolean):NativeOccurrenceV2[]{
    if(!this.#root)return [];
    const pending=[this.#root],hits:Leaf[]=[];
    while(pending.length){
      const node=pending.pop()!;if(!test(node.box))continue;
      if(isLeaf(node))hits.push(node);
      else pending.push(node.left,node.right);
    }
    return hits.sort((a,b)=>a.order-b.order).map(n=>n.row);
  }
  /** radius must conservatively enclose the caller's point/curve pick
   * tolerance in world units; meshes can pass zero. */
  queryRay(ray:Ray,radius:number|((box:Box3)=>number)){
    if(typeof radius==="number"&&(!Number.isFinite(radius)||radius<0))throw new RangeError("Invalid ray tolerance");
    const expanded=new Box3();
    return this.#query(box=>{
      const e=16*Number.EPSILON*Math.max(1,
        Math.abs(box.min.x),Math.abs(box.min.y),Math.abs(box.min.z),
        Math.abs(box.max.x),Math.abs(box.max.y),Math.abs(box.max.z),
        Math.abs(ray.origin.x),Math.abs(ray.origin.y),Math.abs(ray.origin.z));
      const tolerance=typeof radius==="number"?radius:radius(box);
      return !Number.isFinite(tolerance)||ray.intersectsBox(expanded.copy(box).expandByScalar(Math.max(0,tolerance)+e));
    });
  }
  queryBox(box:Box3){return this.#query(candidate=>candidate.intersectsBox(box));}
  queryFrustum(frustum:Frustum){return this.#query(box=>frustum.intersectsBox(box));}
}
