import * as THREE from "three";
import {nativeDocumentDisplayV2} from "./nativeDocumentDisplayV2";
import type {KernelDisplayPick,KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import type {KernelDisplayPickV2,KernelCurveRenderCacheV2,KernelReadLeaseV2,KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2,buildKernelViewportResidentV2} from "../app/kernelViewportV2";

export type KernelViewportBinding=Readonly<{
  view:KernelReadProjection;
  resolve:(cache:KernelRenderCache,kind:"face"|"edge",index:number)=>KernelDisplayPick|undefined;
  picked:(pick:KernelDisplayPick)=>void;
}>;

export type KernelViewportV2Binding=ReturnType<typeof bindKernelViewportV2> & Readonly<{
  picked:(pick:KernelDisplayPickV2,intent:"body"|"subObject",extend?:boolean)=>void;
  blocked?:()=>void;
  curve?: Readonly<{readLease:ReadCurveLease;selected?:ExactCurvePickV2;picked:(pick:ExactCurvePickV2)=>void}>;
}>;

type Resident={surface:THREE.Mesh;wire:THREE.LineSegments;dispose:()=>void}
  & ({version:1;cache:KernelRenderCache}|{version:2;cache:KernelRenderCacheV2});
/** An exact standalone curve address, never a B-Rep body or a shell edge. */
export type ExactCurvePickV2 = KernelReadLeaseV2&Readonly<{kind:"curve";entityId:string}>;
type ReadCurveLease = ()=>KernelReadLeaseV2|undefined;
type CurveResident = {cache:KernelCurveRenderCacheV2;wire:THREE.Line;resting:THREE.Material;locked:boolean};
type CurvePickProof = {view:KernelReadProjectionV2;resident:CurveResident;clipEpoch:number};
type PickResult<T> = Readonly<{claimed:true;pick?:T}>;
type PickResultV2 = PickResult<KernelDisplayPickV2> & Readonly<{point?:THREE.Vector3;normal?:THREE.Vector3}>;
const claim=Object.freeze({claimed:true as const});
const positions=(rows:KernelRenderCache["positions"])=>new THREE.Float32BufferAttribute(rows.flatMap(p=>[...p]),3);
const visible=(o:THREE.Object3D):boolean=>o.visible&&(!o.parent||visible(o.parent));
const objectVisible=(o:THREE.Object3D)=>{
  const mat=(o as THREE.Mesh).material;
  return visible(o)&&(!mat||(Array.isArray(mat)?mat.some(m=>m.visible):mat.visible));
};
function withinClip(camera:THREE.Camera,point:THREE.Vector3) {
  const z=point.clone().project(camera).z;
  return Number.isFinite(z)&&z>=-1&&z<=1;
}

/** Dedicated renderer presentation. None of these Three allocations are authoring inputs. */
export class KernelReadDisplay {
  readonly group=new THREE.Group();
  #frame?:KernelReadProjection;
  #frameV2?:KernelReadProjectionV2;
  #native?:ReturnType<typeof nativeDocumentDisplayV2>;
  #residents:Resident[]=[];
  #curveWires:CurveResident[]=[];
  #curvePickProofs=new WeakMap<ExactCurvePickV2,CurvePickProof>();
  #curveClipEpoch=0;
  #exactSelectionResting=new Map<Resident,{surface:THREE.Material|THREE.Material[];wire:THREE.Material|THREE.Material[]}>();
  #surface=new THREE.MeshStandardMaterial({color:0xbbc7da,roughness:0.75});
  #wire=new THREE.LineBasicMaterial({color:0x3a4658});
  #selectedCurveWire=new THREE.LineBasicMaterial({color:0x11bde8});
  #selectedSurface=new THREE.MeshStandardMaterial({color:0xffd43b,emissive:0x4d3b00,emissiveIntensity:0.65,roughness:0.75});
  #selectedWire=new THREE.LineBasicMaterial({color:0xffd43b});

  sync(view:KernelReadProjection|undefined,viewV2?:KernelReadProjectionV2) {
    if(this.#frame===view&&this.#frameV2===viewV2)return;
    this.#clear();
    this.#frame=view;
    this.#frameV2=viewV2;
    if(viewV2?.documentGraph?.status==="ready"){
      this.#native=nativeDocumentDisplayV2(viewV2.documentGraph,this.#surface,this.#wire);
      this.group.add(this.#native.root);
    }
    for(const cache of view?.caches??[]) {
      const faces=new THREE.BufferGeometry();
      faces.setAttribute("position",positions(cache.positions));
      faces.setAttribute("normal",positions(cache.normals));
      faces.setIndex([...cache.indices]); // preserve Rust triangle ordinal
      const edges=new THREE.BufferGeometry();
      edges.setAttribute("position",positions(cache.edges)); // preserve Rust segment ordinal
      const surface=new THREE.Mesh(faces,this.#surface),wire=new THREE.LineSegments(edges,this.#wire);
      this.group.add(surface,wire);
      this.#residents.push({version:1,cache,surface,wire,dispose:()=>{
        this.group.remove(surface,wire);
        faces.dispose();edges.dispose();
      }});
    }
    const exactVisible=viewV2?.documentGraph?.status==="unavailable"?undefined:viewV2;
    for(const cache of exactVisible?.caches??[]) {
      const style=this.#native?.modelStyle(cache.bodyId);
      const item=buildKernelViewportResidentV2(cache,style?this.#native!.material(style,true):this.#surface,
        style?this.#native!.material(style,false):this.#wire);
      if(!item)continue;
      if(style?.hidden)item.root.visible=false;
      this.group.add(item.root);
      this.#residents.push({version:2,...item});
    }
    for(const cache of exactVisible?.curveCaches??[]) {
      const geometry=new THREE.BufferGeometry().setAttribute("position",positions(cache.positions));
      const style=this.#native?.modelStyle(cache.entityId),resting=style?this.#native!.material(style,false):this.#wire;
      const wire=cache.representation==="line"
        ? new THREE.LineSegments(geometry,resting)
        : new THREE.Line(geometry,resting); // One connected chain; closure is explicit.
      const {x,y,z}=cache.placement.origin; // The curve projector certifies identity basis.
      wire.position.set(x,y,z);
      if(style?.hidden)wire.visible=false;
      this.group.add(wire);
      this.#curveWires.push({cache,wire,resting,locked:!!style?.locked});
    }
    this.group.updateMatrixWorld(true);
  }

  clip(planes:THREE.Plane[]) {
    if(Boolean(this.#wire.clippingPlanes?.length)!==Boolean(planes.length))this.#curveClipEpoch++;
    this.#surface.clippingPlanes=planes;
    this.#wire.clippingPlanes=planes;
    this.#selectedCurveWire.clippingPlanes=planes;
    this.#selectedSurface.clippingPlanes=planes;
    this.#selectedWire.clippingPlanes=planes;
    this.#native?.setClipping(planes);
    if(planes.length)this.setExactCurveHighlightV2();
  }

  pick(binding:KernelViewportBinding,ray:THREE.Raycaster,camera:THREE.Camera,
       ordinary:THREE.Object3D[],allow:boolean,edgeRadius:number):PickResult<KernelDisplayPick>|undefined {
    const hit=this.#hit(ray,camera,ordinary,edgeRadius,r=>allow&&r.version===1&&this.#frame===binding.view);
    if(!hit||!("resident" in hit))return hit;
    const {resident,kind,index}=hit;
    if(resident.version!==1)return claim;
    const pick=binding.resolve(resident.cache,kind,index);
    return pick?.documentId===binding.view.documentId&&pick.revision===binding.view.revision?{claimed:true,pick}:claim;
  }

  pickV2(binding:KernelViewportV2Binding,ray:THREE.Raycaster,camera:THREE.Camera,
         ordinary:THREE.Object3D[],allow:boolean,edgeRadius:number):PickResultV2|undefined {
    const hit=this.#hit(ray,camera,ordinary,edgeRadius,r=>allow&&r.version===2&&!this.#native?.modelStyle(r.cache.bodyId)?.locked&&this.#frameV2===binding.view);
    if(!hit||!("resident" in hit))return hit;
    const {resident,kind,index}=hit;
    if(resident.version!==2)return claim;
    const pick=binding.resolve(resident.cache,kind,index);
    if(!pick)return claim;
    const point=hit.hit.point;
    // A display normal is for pointer projection, never the authored face's edit authority.
    const normal=hit.hit.face?.normal.clone().applyNormalMatrix(new THREE.Matrix3().getNormalMatrix(resident.surface.matrixWorld));
    return {claimed:true,pick,point,normal};
  }

  /** No gesture wiring here. Callers must inhibit picking during transient
   * edits and supply the same flat ordinary occluders as body picking. */
  pickExactCurveV2(view:KernelReadProjectionV2,readLease:ReadCurveLease,ray:THREE.Raycaster,
                  camera:THREE.Camera,ordinary:THREE.Object3D[],allow:boolean,radius:number):PickResult<ExactCurvePickV2>|undefined {
    if(!Number.isFinite(radius)||radius<=0)return;
    const candidates=this.#curveWires.filter(({wire})=>objectVisible(wire));
    if(!candidates.length)return;
    const prior=ray.params.Line.threshold;
    ray.params.Line.threshold=radius;
    try {
      const hits=ray.intersectObjects(candidates.map(({wire})=>wire),false)
        .filter(h=>h.index!==undefined&&withinClip(camera,h.point));
      const [hit]=hits;
      if(!hit)return;
      const epsilon=Math.max(1e-6,hit.distance*1e-7);
      const occluders=[...this.#residents.map(({surface})=>surface),...(this.#native?.occluders??[]),...ordinary].filter(objectVisible);
      const firstBlock=(probe:THREE.Raycaster)=>probe.intersectObjects(occluders,false).find(h=>withinClip(camera,h.point));
      const block=firstBlock(ray);
      if(block&&block.distance<hit.distance-epsilon)return;
      if((block&&block.distance<=hit.distance+epsilon)||hits.slice(1).some(h=>h.object!==hit.object&&h.distance<=hit.distance+epsilon))return claim;
      if(!allow||this.#wire.clippingPlanes?.length||!this.#currentCurveView(view,readLease))return claim;

      // A near miss still lands on the actual rendered line. Test visibility
      // at that pixel too, not merely at the input pointer's ray.
      const projected=hit.point.clone().project(camera);
      if(![projected.x,projected.y,projected.z].every(n=>Number.isFinite(n)&&Math.abs(n)<=1) ||
        !(camera instanceof THREE.PerspectiveCamera||camera instanceof THREE.OrthographicCamera))return claim;
      const actual=new THREE.Raycaster(undefined,undefined,ray.near,ray.far);
      actual.layers.mask=ray.layers.mask;
      actual.params.Line.threshold=radius;
      actual.setFromCamera(new THREE.Vector2(projected.x,projected.y),camera);
      const cover=firstBlock(actual);
      if(cover&&cover.distance<=actual.ray.origin.distanceTo(hit.point)+epsilon)return claim;

      const resident=candidates.find(({wire})=>wire===hit.object);
      if(!resident||resident.locked||!view.curveCaches?.includes(resident.cache)||!this.#currentCurveView(view,readLease))return claim;
      const pick=Object.freeze({kind:"curve" as const,entityId:resident.cache.entityId,documentId:view.documentId,revision:view.revision});
      this.#curvePickProofs.set(pick,{view,resident,clipEpoch:this.#curveClipEpoch});
      return {claimed:true,pick};
    } finally {ray.params.Line.threshold=prior;}
  }

  ownsExactCurvePickV2(view:KernelReadProjectionV2,readLease:ReadCurveLease,pick:unknown):pick is ExactCurvePickV2 {
    if(!pick||typeof pick!=="object"||this.#wire.clippingPlanes?.length||!this.#currentCurveView(view,readLease))return false;
    const proof=this.#curvePickProofs.get(pick as ExactCurvePickV2);
    return !!proof&&proof.view===view&&proof.clipEpoch===this.#curveClipEpoch&&
      this.#curveWires.includes(proof.resident)&&objectVisible(proof.resident.wire);
  }

  setExactCurveHighlightV2(view?:KernelReadProjectionV2,readLease?:ReadCurveLease,pick?:unknown) {
    const selected=view&&readLease&&this.ownsExactCurvePickV2(view,readLease,pick)
      ? this.#curvePickProofs.get(pick)?.resident : undefined;
    for(const resident of this.#curveWires)resident.wire.material=resident===selected?this.#selectedCurveWire:resident.resting;
  }

  #currentCurveView(view:KernelReadProjectionV2,readLease:ReadCurveLease) {
    const current=readLease();
    return this.#frameV2===view&&current?.documentId===view.documentId&&current.revision===view.revision;
  }

  setExactSelectionV2(view:KernelReadProjectionV2|undefined,pick?:KernelDisplayPickV2) {
    for (const [resident,resting] of this.#exactSelectionResting) { resident.surface.material=resting.surface; resident.wire.material=resting.wire; }
    this.#exactSelectionResting.clear();
    if (!view || !pick || this.#frameV2!==view) return;
    const resident=this.#residents.find(row=>row.version===2 && row.cache.bodyId===pick.bodyId && objectVisible(row.surface));
    if (!resident) return;
    const surface=resident.surface.material,wire=resident.wire.material;
    this.#exactSelectionResting.set(resident,{surface,wire});
    resident.surface.material=this.#selectedSurface;
    resident.wire.material=this.#selectedWire;
  }

  maskV2(view:KernelReadProjectionV2,bodyId:string) {
    if(this.#frameV2!==view)return;
    const row=this.#residents.find(r=>r.version===2&&r.cache.bodyId===bodyId&&objectVisible(r.surface));
    if(!row)return;
    const {surface,wire}=row, surfaceVisible=surface.visible, wireVisible=wire.visible;
    return {
      hide(){surface.visible=false;wire.visible=false;},
      restore(){surface.visible=surfaceVisible;wire.visible=wireVisible;},
    };
  }

  #hit(ray:THREE.Raycaster,camera:THREE.Camera,ordinary:THREE.Object3D[],
       edgeRadius:number,allow:(resident:Resident)=>boolean) {
    if(!this.#residents.length)return;
    const residents=this.#residents,owned=residents.map(r=>r.surface).filter(objectVisible);
    const hit=ray.intersectObjects(owned,false).find(h=>withinClip(camera,h.point));
    if(!hit)return;
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const obstruction=ray.intersectObjects([...ordinary,...(this.#native?.occluders??[])].filter(objectVisible),false)
      .find(h=>withinClip(camera,h.point)&&h.distance<=hit.distance+epsilon);
    if(obstruction)return obstruction.distance<hit.distance-epsilon?undefined:claim;
    if(this.#surface.clippingPlanes?.length)return claim;
    const item=residents.find(r=>r.surface===hit.object);
    if(!item||!allow(item)||hit.faceIndex==null)return claim;
    // A clipped, coincident or ambiguous front never authorizes an exact ID.
    if(ray.intersectObjects(owned.filter(o=>o!==hit.object),false)
        .some(h=>withinClip(camera,h.point)&&Math.abs(h.distance-hit.distance)<=epsilon))return claim;
    let kind:"face"|"edge"="face",index=hit.faceIndex;
    const rayEdgeThreshold=ray.params.Line.threshold;
    ray.params.Line.threshold=edgeRadius;
    try {
      const edges=edgeRadius>0?ray.intersectObject(item.wire,false).filter(h=>
        h.index!==undefined&&withinClip(camera,h.point)&&h.point.distanceTo(hit.point)<=edgeRadius*1.75):[];
      if(edges.length) {
        // Two authored edges near a corner do not identify a unique edge.
        if(edges.length!==1)return claim;
        kind="edge";
        index=Math.floor(edges[0]!.index!/2); // non-indexed THREE.LineSegments vertex offset
      }
    } finally {
      ray.params.Line.threshold=rayEdgeThreshold;
    }
    return {resident:item,kind,index,hit};
  }

  selectedBodyBoundsV2(view:KernelReadProjectionV2, bodyId:string):THREE.Box3|null {
    if (this.#frameV2 !== view || !bodyId) return null;
    const resident = this.#residents.find(row => row.version === 2 && row.cache.bodyId === bodyId);
    if (!resident) return null;
    resident.surface.updateWorldMatrix(true, false);
    const box = new THREE.Box3().setFromObject(resident.surface);
    return box.isEmpty() ? null : box;
  }

  nativeBounds(view:KernelReadProjectionV2):THREE.Box3|null {
    if(this.#frameV2!==view||!this.#native)return null;
    const box=new THREE.Box3().setFromObject(this.#native.root);
    return box.isEmpty()?null:box;
  }

  #clear() {
    this.setExactSelectionV2(undefined);
    for(const resident of this.#residents)resident.dispose();
    this.#residents=[];
    for(const {wire} of this.#curveWires) {
      this.group.remove(wire);
      wire.geometry.dispose();
    }
    this.#curveWires=[];
    this.#native?.dispose();this.#native=undefined;
  }

  dispose() {
    this.sync(undefined);
    this.group.removeFromParent();
    this.#surface.dispose();this.#wire.dispose();this.#selectedCurveWire.dispose();
  }
}
