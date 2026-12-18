import * as THREE from "three";
import type {KernelDisplayPick,KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import type {KernelDisplayPickV2,KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2,buildKernelViewportResidentV2} from "../app/kernelViewportV2";

export type KernelViewportBinding=Readonly<{
  view:KernelReadProjection;
  resolve:(cache:KernelRenderCache,kind:"face"|"edge",index:number)=>KernelDisplayPick|undefined;
  picked:(pick:KernelDisplayPick)=>void;
}>;

export type KernelViewportV2Binding=ReturnType<typeof bindKernelViewportV2> & Readonly<{
  picked:(pick:KernelDisplayPickV2,intent:"body"|"subObject")=>void;
}>;

type Resident={surface:THREE.Mesh;wire:THREE.LineSegments;dispose:()=>void}
  & ({version:1;cache:KernelRenderCache}|{version:2;cache:KernelRenderCacheV2});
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
  #residents:Resident[]=[];
  #surface=new THREE.MeshStandardMaterial({color:0xbbc7da,roughness:0.75});
  #wire=new THREE.LineBasicMaterial({color:0x3a4658});

  sync(view:KernelReadProjection|undefined,viewV2?:KernelReadProjectionV2) {
    if(this.#frame===view&&this.#frameV2===viewV2)return;
    this.#clear();
    this.#frame=view;
    this.#frameV2=viewV2;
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
    for(const cache of viewV2?.caches??[]) {
      const item=buildKernelViewportResidentV2(cache,this.#surface,this.#wire);
      if(!item)continue;
      this.group.add(item.root);
      this.#residents.push({version:2,...item});
    }
    this.group.updateMatrixWorld(true);
  }

  clip(planes:THREE.Plane[]) {
    this.#surface.clippingPlanes=planes;
    this.#wire.clippingPlanes=planes;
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
    const hit=this.#hit(ray,camera,ordinary,edgeRadius,r=>allow&&r.version===2&&this.#frameV2===binding.view);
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
    const obstruction=ray.intersectObjects(ordinary.filter(objectVisible),false)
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

  #clear() {
    for(const resident of this.#residents)resident.dispose();
    this.#residents=[];
  }

  dispose() {
    this.sync(undefined);
    this.group.removeFromParent();
    this.#surface.dispose();this.#wire.dispose();
  }
}
