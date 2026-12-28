import * as T from "three";
import {NativeOccurrenceIndexV2,type NativeOccurrenceIdentityV2} from "./nativeOccurrenceIndexV2";

export type NativeBucketRowV2=NativeOccurrenceIdentityV2&Readonly<{transform:T.Matrix4}>;
const key=(r:NativeOccurrenceIdentityV2)=>JSON.stringify([r.instanceId,r.instancePath,r.objectId]);

/** Three's instancing shader does not handle instance shear or reversed
 * winding. Transparent surfaces also need per-leaf depth ordering. Admit
 * only regular opaque solid presentation; callers render other rows using
 * their existing per-leaf path, including ghosted/XRay mode changes. */
export function nativeOccurrenceTileV2(matrix:T.Matrix4):T.Vector3 {
  return new T.Vector3(...matrix.elements.slice(12,15).map(x=>Math.round(x/1024)*1024) as [number,number,number]);
}
export function canBatchNativeOccurrenceV2(matrix:T.Matrix4,surface:T.Material,wire:T.Material,anchor=new T.Vector3()){
  const opaque=(m:T.Material)=>!m.transparent&&m.opacity===1&&m.colorWrite&&m.depthWrite&&m.depthTest;
  if(!opaque(surface)||!opaque(wire))return false;
  const e=matrix.elements;
  if(e.some(v=>!Number.isFinite(Math.fround(v)))||e[3]!==0||e[7]!==0||e[11]!==0||e[15]!==1)return false;
  // Local offsets are bounded below the millimetre precision budget; the
  // dyadic anchor is applied by the camera-relative modelView matrix.
  if(Math.max(Math.abs(e[12]-anchor.x),Math.abs(e[13]-anchor.y),Math.abs(e[14]-anchor.z))*2**-23>1e-3)return false;
  const a=new T.Vector3(e[0],e[1],e[2]),b=new T.Vector3(e[4],e[5],e[6]),c=new T.Vector3(e[8],e[9],e[10]);
  if(!a.length()||!b.length()||!c.length())return false;
  a.normalize();b.normalize();c.normalize();
  return Math.abs(a.dot(b))<=1e-10&&Math.abs(a.dot(c))<=1e-10&&Math.abs(b.dot(c))<=1e-10&&
    a.clone().cross(b).dot(c)>0;
}

export const NATIVE_OCCURRENCE_BUFFER_BUDGET_V2=128*1024*1024;
/** Rounded capacity is what Three actually allocates, including instance matrices. */
export function nativeOccurrenceBufferBytesV2(rows:number,edgeVertices:number,allocatedCapacity=1){
  let capacity=Math.max(1,allocatedCapacity);
  while(capacity<rows)capacity*=2;
  return capacity*(16+edgeVertices*3)*Float32Array.BYTES_PER_ELEMENT;
}

function snapshot(row:NativeBucketRowV2):NativeBucketRowV2{
  return {...row,instancePath:[...row.instancePath],transform:row.transform.clone()};
}

/** One caller-owned surface/edge prototype pair and one existing material
 * pair. Batches share the native geometry, own only occurrence matrices and
 * merged edge positions, and expose slot identity for the current read lease.
 * Not edit authority. The caller must rebucket on style/mode changes and run
 * the existing visibility/lock/occlusion checks on ray hits. */
export class NativeOccurrenceBucketV2{
  readonly root=new T.Group();
  mesh!:T.InstancedMesh;
  edges!:T.LineSegments;
  #rows:NativeBucketRowV2[]=[];
  #slots=new Map<string,number>();
  #index:NativeOccurrenceIndexV2;
  #edgeIndex:NativeOccurrenceIndexV2;
  #capacity=0;
  #proxy:T.Mesh;
  #position:T.BufferAttribute|T.InterleavedBufferAttribute;
  constructor(readonly geometry:T.BufferGeometry,readonly edgePrototype:T.BufferGeometry,
    readonly surface:T.Material,readonly wire:T.Material,rows:readonly NativeBucketRowV2[]=[],anchor=new T.Vector3()){
    this.root.position.copy(anchor);
    this.#position=edgePrototype.getAttribute("position");
    if(!this.#position||this.#position.count%2||!this.#position.count||edgePrototype.index)
      throw new RangeError("Native bucket requires a nonempty nonindexed edge segment prototype");
    for(const row of rows){
      this.#assertAdmitted(row);
      const id=key(row);
      if(this.#slots.has(id))throw new Error("Duplicate native occurrence identity");
      this.#slots.set(id,this.#rows.length);this.#rows.push(snapshot(row));
    }
    this.#index=new NativeOccurrenceIndexV2(this.#rows.map(r=>this.#indexed(r,geometry)));
    this.#edgeIndex=new NativeOccurrenceIndexV2(this.#rows.map(r=>this.#indexed(r,edgePrototype)));
    this.#proxy=new T.Mesh(geometry,surface);
    this.#proxy.matrixAutoUpdate=false;
    this.#allocate(this.#rows.length);
    this.#refreshBounds();
  }
  #assertAdmitted(row:NativeBucketRowV2){
    if(!canBatchNativeOccurrenceV2(row.transform,this.surface,this.wire,this.root.position))
      throw new RangeError("Native occurrence needs individual rendering");
  }
  #local(matrix:T.Matrix4){
    const m=matrix.clone(),a=this.root.position;
    m.elements[12]-=a.x;m.elements[13]-=a.y;m.elements[14]-=a.z;return m;
  }
  #indexed(row:NativeBucketRowV2,geometry:T.BufferGeometry){
    return {...row,geometry,transform:this.#local(row.transform)};
  }
  get capacity(){return this.#capacity;}
  get allocatedBytes(){return nativeOccurrenceBufferBytesV2(0,this.#position.count,this.#capacity);}
  identityAt(slot:number):NativeBucketRowV2|undefined{return this.#rows[slot];}
  slotOf(id:NativeOccurrenceIdentityV2):number|undefined{return this.#slots.get(key(id));}
  #allocate(required:number){
    let cap=Math.max(1,this.#capacity);
    while(cap<required)cap*=2;
    if(this.mesh){
      this.root.remove(this.mesh,this.edges);
      this.mesh.dispose();this.edges.geometry.dispose();
    }
    this.#capacity=cap;
    this.mesh=new T.InstancedMesh(this.geometry,this.surface,cap);
    this.mesh.instanceMatrix.setUsage(T.DynamicDrawUsage);
    this.mesh.raycast=(ray,hits)=>this.#raycast(ray,hits);
    const positions=new T.BufferAttribute(new Float32Array(cap*this.#position.count*3),3).setUsage(T.DynamicDrawUsage);
    const edgeGeometry=new T.BufferGeometry().setAttribute("position",positions);
    this.edges=new T.LineSegments(edgeGeometry,this.wire);
    // Individual solid edges were display-only, not editable occurrence hits.
    this.edges.raycast=()=>{};
    this.root.add(this.mesh,this.edges);
    for(let slot=0;slot<this.#rows.length;slot++)this.#write(slot,false);
    this.mesh.instanceMatrix.needsUpdate=true;positions.needsUpdate=true;
  }
  #write(slot:number,mark:boolean){
    const transform=this.#local(this.#rows[slot].transform),n=this.#position.count,start=slot*n;
    this.mesh.setMatrixAt(slot,transform);
    const dest=this.edges.geometry.getAttribute("position") as T.BufferAttribute;
    const p=new T.Vector3();
    for(let i=0;i<n;i++){
      p.fromBufferAttribute(this.#position,i).applyMatrix4(transform);
      dest.setXYZ(start+i,p.x,p.y,p.z);
    }
    if(mark){
      this.mesh.instanceMatrix.addUpdateRange(slot*16,16);this.mesh.instanceMatrix.needsUpdate=true;
      dest.addUpdateRange(start*3,n*3);dest.needsUpdate=true;
    }
  }
  #refreshBounds(){
    this.mesh.count=this.#rows.length;
    this.edges.geometry.setDrawRange(0,this.#rows.length*this.#position.count);
    // Use active rows, never unused capacity (which remains allocated).
    this.mesh.boundingBox=this.#index.bounds()??new T.Box3();
    this.mesh.boundingSphere=this.mesh.boundingBox.getBoundingSphere(new T.Sphere());
    this.edges.geometry.boundingBox=this.#edgeIndex.bounds()??new T.Box3();
    this.edges.geometry.boundingSphere=this.edges.geometry.boundingBox.getBoundingSphere(new T.Sphere());
  }
  upsert(input:NativeBucketRowV2):boolean{
    this.#assertAdmitted(input);
    const before=this.slotOf(input);
    if(before!==undefined&&this.#rows[before].transform.equals(input.transform))return false;
    const row=snapshot(input),slot=before??this.#rows.length;
    this.#index.upsert(this.#indexed(row,this.geometry));
    this.#edgeIndex.upsert(this.#indexed(row,this.edgePrototype));
    this.#rows[slot]=row;this.#slots.set(key(row),slot);
    if(this.#rows.length>this.#capacity)this.#allocate(this.#rows.length);
    else this.#write(slot,true);
    this.#refreshBounds();return true;
  }
  remove(id:NativeOccurrenceIdentityV2):boolean{
    const slot=this.slotOf(id);if(slot===undefined)return false;
    this.#index.remove(id);this.#edgeIndex.remove(id);this.#slots.delete(key(id));
    const last=this.#rows.pop()!;
    if(slot<this.#rows.length){
      this.#rows[slot]=last;this.#slots.set(key(last),slot);this.#write(slot,true);
    }
    this.#refreshBounds();return true;
  }
  #raycast(raycaster:T.Raycaster,hits:T.Intersection[]){
    // Spatial index uses double-precision occurrence transforms to retain the
    // original renderer Mesh's raycast coordinates and triangle ordinals.
    const local=raycaster.ray.clone().applyMatrix4(this.mesh.matrixWorld.clone().invert());
    for(const candidate of this.#index.queryRay(local,0)){
      const slot=this.slotOf(candidate);if(slot===undefined)continue;
      this.#proxy.matrixWorld.multiplyMatrices(this.mesh.matrixWorld,candidate.transform);
      const localHits:T.Intersection[]=[];
      this.#proxy.raycast(raycaster,localHits);
      for(const hit of localHits){
        hit.object=this.mesh;hit.instanceId=slot;hits.push(hit);
      }
    }
  }
  /** Visibility can temporarily hide the whole bucket without retiring its
   * allocation or prototype. Refill empty buckets in one balanced build. */
  clear(){
    this.#rows=[];this.#slots.clear();
    this.#index=new NativeOccurrenceIndexV2();this.#edgeIndex=new NativeOccurrenceIndexV2();
    this.#refreshBounds();
  }
  refill(rows:readonly NativeBucketRowV2[]){
    if(this.#rows.length)throw new Error("Native bucket refill requires an empty bucket");
    const snapshots:NativeBucketRowV2[]=[],slots=new Map<string,number>();
    for(const row of rows){
      this.#assertAdmitted(row);const k=key(row);
      if(slots.has(k))throw new Error("Duplicate native occurrence identity");
      slots.set(k,snapshots.length);snapshots.push(snapshot(row));
    }
    const index=new NativeOccurrenceIndexV2(snapshots.map(r=>this.#indexed(r,this.geometry)));
    const edgeIndex=new NativeOccurrenceIndexV2(snapshots.map(r=>this.#indexed(r,this.edgePrototype)));
    this.#rows=snapshots;this.#slots=slots;this.#index=index;this.#edgeIndex=edgeIndex;
    if(rows.length>this.#capacity)this.#allocate(rows.length);
    else{
      this.mesh.instanceMatrix.clearUpdateRanges();
      const pos=this.edges.geometry.getAttribute("position") as T.BufferAttribute;pos.clearUpdateRanges();
      for(let slot=0;slot<rows.length;slot++)this.#write(slot,false);
      this.mesh.instanceMatrix.needsUpdate=true;pos.needsUpdate=true;
    }
    this.#refreshBounds();
  }
  /** Frustum is in bucket-local coordinates. The supplied narrow-phase
   * callback receives a reusable Mesh proxy with the original face buffer. */
  marquee(frustum:T.Frustum,test:(mesh:T.Mesh,row:NativeBucketRowV2)=>boolean):NativeBucketRowV2[]{
    const proxy=new T.Mesh(this.geometry,this.surface);
    proxy.matrixAutoUpdate=false;
    const result:NativeBucketRowV2[]=[];
    for(const candidate of this.#index.queryFrustum(frustum)){
      const slot=this.slotOf(candidate);if(slot===undefined)continue;
      const row=this.#rows[slot];
      proxy.matrix.multiplyMatrices(this.mesh.matrixWorld,candidate.transform);
      if(test(proxy,row))result.push(row);
    }
    return result;
  }
  dispose(){
    this.root.removeFromParent();this.root.remove(this.mesh,this.edges);
    this.mesh.dispose();this.edges.geometry.dispose();
    // Prototype buffers and materials remain caller-owned.
  }
}
