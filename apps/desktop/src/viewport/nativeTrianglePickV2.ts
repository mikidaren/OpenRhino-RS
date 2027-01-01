import {Box3,BufferAttribute,BufferGeometry,Matrix4,Mesh,Ray,Vector3,type Intersection,type Raycaster} from "three";

// An optional second (triangle) broad phase for a single, already authenticated
// native display resident. The existing occurrence tree still owns world-AABB
// pruning. Below this size, Three's original linear narrow phase is cheaper.
const MIN_TRIANGLES=2048;
type Node={box:Box3;start:number;end:number}|{box:Box3;left:Node;right:Node};
type BuildResult={root:Node;ordinals:Uint32Array};
const yieldInterval=2048;
const finite=(x:number)=>Number.isFinite(x);

/** Partition ordinal bounds by their spatial midpoint without changing the
 * source index. Yield through long scans so even large meshes cannot monopolize
 * a frame; pathological coincident boxes still get balanced ordinal ranges. */
function* build(positions:BufferAttribute,index:BufferAttribute):Generator<void,BuildResult|undefined,void>{
  const count=index.count/3,bounds=new Float64Array(count*6),ordinals=new Uint32Array(count);
  for(let i=0;i<count;i++){
    if(i&&i%yieldInterval===0)yield;
    ordinals[i]=i;const k=i*6;
    const a=index.getX(i*3),b=index.getX(i*3+1),c=index.getX(i*3+2);
    if(![a,b,c].every(j=>Number.isInteger(j)&&j>=0&&j<positions.count))return;
    for(let axis=0;axis<3;axis++){
      const x=positions.array[a*3+axis],y=positions.array[b*3+axis],z=positions.array[c*3+axis];
      if(!finite(x)||!finite(y)||!finite(z))return;
      bounds[k+axis]=Math.min(x,y,z);bounds[k+axis+3]=Math.max(x,y,z);
    }
  }
  function* split(start:number,end:number):Generator<void,Node,void>{
    const min=[Infinity,Infinity,Infinity],max=[-Infinity,-Infinity,-Infinity];
    for(let j=start;j<end;j++){
      if(j>start&&(j-start)%yieldInterval===0)yield;
      const k=ordinals[j]*6;
      for(let axis=0;axis<3;axis++){min[axis]=Math.min(min[axis],bounds[k+axis]);max[axis]=Math.max(max[axis],bounds[k+axis+3]);}
    }
    const box=new Box3(new Vector3(min[0],min[1],min[2]),new Vector3(max[0],max[1],max[2]));
    if(end-start<=12)return {box,start,end};
    const dx=max[0]-min[0],dy=max[1]-min[1],dz=max[2]-min[2];
    const axis=dx>=dy&&dx>=dz?0:dy>=dz?1:2,center=min[axis]*.5+max[axis]*.5;
    let i=start,j=end-1,steps=0;
    while(i<=j){
      if(++steps%yieldInterval===0)yield;
      const k=ordinals[i]*6;
      if(bounds[k+axis]*.5+bounds[k+axis+3]*.5<center)i++;
      else{const value=ordinals[i];ordinals[i]=ordinals[j];ordinals[j--]=value;}
    }
    const mid=i-start<(end-start)/16||end-i<(end-start)/16?start+((end-start)>>1):i;
    yield;
    return {box,left:yield* split(start,mid),right:yield* split(mid,end)};
  }
  return {root:yield* split(0,count),ordinals};
}

function eligible(mesh:Mesh){
  const g=mesh.geometry,p=g.getAttribute("position"),i=g.index;
  return !Array.isArray(mesh.material)&&p instanceof BufferAttribute&&p.itemSize===3&&!p.normalized&&
    i instanceof BufferAttribute&&i.itemSize===1&&!i.normalized&&i.count%3===0&&i.count/3>=MIN_TRIANGLES&&
    g.drawRange.start===0&&g.drawRange.count>=i.count&&Object.keys(g.morphAttributes).length===0&&
    g.groups.length===0?{p,i}:undefined;
}

/** Testable narrow-phase adapter. A private, never rendered BufferGeometry
 * view borrows immutable attributes/index. Its drawRange visits the original
 * ordinal runs using Three.Mesh.raycast, not an approximation or new triangle
 * intersection algorithm. The source geometry and all authored IDs stay put. */
export class NativeTriangleCandidatesV2 {
  #proxy:Mesh;
  #ray=new Ray();#inverse=new Matrix4();#expanded=new Box3();
  constructor(private readonly data:BuildResult,source:BufferGeometry){
    const view=new BufferGeometry().setIndex(source.index!);
    for(const [key,attribute] of Object.entries(source.attributes))view.setAttribute(key,attribute);
    if(!source.boundingSphere)source.computeBoundingSphere();
    view.boundingBox=source.boundingBox;view.boundingSphere=source.boundingSphere;
    this.#proxy=new Mesh(view);
  }
  /** False means the ordinary exact path should run once instead. */
  cast(mesh:Mesh,raycaster:Raycaster,intersects:Intersection[]):boolean {
    const m=mesh.matrixWorld;
    if(!m.elements.every(finite)||!finite(m.determinant())||m.determinant()===0)return false;
    const local=this.#ray.copy(raycaster.ray).applyMatrix4(this.#inverse.copy(m).invert());
    if(![...local.origin.toArray(),...local.direction.toArray()].every(finite))return false;
    const hits:number[]=[],pending=[this.data.root],abs=local.origin.length();
    if(!finite(abs))return false;
    while(pending.length){
      const node=pending.pop()!,b=node.box;
      const pad=32*Number.EPSILON*Math.max(1,b.min.length(),b.max.length(),abs);
      if(!finite(pad))return false;
      if(!local.intersectsBox(this.#expanded.copy(b).expandByScalar(pad)))continue;
      if("start" in node){for(let i=node.start;i<node.end;i++)hits.push(this.data.ordinals[i]);}
      else pending.push(node.left,node.right);
    }
    // When a ray overlaps most triangle boxes, scanning the original buffer is
    // faster than many small narrow-phase runs. This never refuses a valid hit.
    if(hits.length*2>=this.data.ordinals.length)return false;
    hits.sort((a,b)=>a-b); // preserves original equal-distance triangle tie order
    const proxy=this.#proxy;proxy.matrixWorld.copy(m);proxy.material=mesh.material;
    const base=intersects.length;
    for(let j=0;j<hits.length;){
      const first=hits[j];let last=first;
      while(++j<hits.length&&hits[j]===last+1)last++;
      proxy.geometry.setDrawRange(first*3,(last-first+1)*3);
      proxy.raycast(raycaster,intersects);
    }
    for(let i=base;i<intersects.length;i++)intersects[i].object=mesh;
    return true;
  }
}

/** Attach only to the committed, unbatched body's picker. Geometry changes
 * replace that resident; placements reuse its local index without refitting.
 * All locking/visibility/occlusion/clip/receipt rules remain in its caller.
 * No global prototype changes and no BVH work on the first actual pick. */
export function mountNativeTrianglePickV2(mesh:Mesh):void {
  const source=mesh.geometry,initial=eligible(mesh);
  if(!initial||typeof globalThis.requestIdleCallback!=="function")return;
  const ordinary=mesh.raycast,positionVersion=initial.p.version,indexVersion=initial.i.version;
  const current=()=>{
    const row=eligible(mesh);
    return mesh.geometry===source&&row?.p===initial.p&&row.i===initial.i&&
      row.p.version===positionVersion&&row.i.version===indexVersion;
  };
  let index:NativeTriangleCandidatesV2|undefined,building:ReturnType<typeof build>|undefined,id:number|undefined,attempted=false,seen=0;
  const stop=()=>{
    if(id!==undefined)globalThis.cancelIdleCallback(id);
    id=undefined;building=undefined;index=undefined;attempted=true;
  };
  const pump=(deadline:IdleDeadline)=>{
    id=undefined;
    if(!current()){stop();return;}
    try {
      while(deadline.timeRemaining()>2&&building){
        const next=building.next();
        if(next.done){building=undefined;if(next.value)index=new NativeTriangleCandidatesV2(next.value,source);return;}
      }
      if(building)id=globalThis.requestIdleCallback(pump);
    } catch {stop();} // indexing is optional; the original picker remains valid
  };
  source.addEventListener("dispose",stop);
  mesh.raycast=(ray,intersections)=>{
    if(current()&&index?.cast(mesh,ray,intersections))return;
    const before=intersections.length;ordinary.call(mesh,ray,intersections);
    if(!attempted&&intersections.length>before&&current()&&++seen>=2){
      attempted=true;building=build(initial.p,initial.i);id=globalThis.requestIdleCallback(pump);
    }
  };
}
