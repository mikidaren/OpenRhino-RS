import * as THREE from "three";
import type {KernelDisplayPick,KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";

export type KernelViewportBinding=Readonly<{
  view:KernelReadProjection;
  resolve:(cache:KernelRenderCache,kind:"face"|"edge",index:number)=>KernelDisplayPick|undefined;
  picked:(pick:KernelDisplayPick)=>void;
}>;

type Resident={cache:KernelRenderCache;surface:THREE.Mesh;wire:THREE.LineSegments};
type PickResult=Readonly<{claimed:true;pick?:KernelDisplayPick}>;
const claim:PickResult=Object.freeze({claimed:true});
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
  #residents:Resident[]=[];
  #surface=new THREE.MeshStandardMaterial({color:0xbbc7da,roughness:0.75});
  #wire=new THREE.LineBasicMaterial({color:0x3a4658});

  sync(view:KernelReadProjection|undefined) {
    if(this.#frame===view)return;
    this.#clear();
    this.#frame=view;
    for(const cache of view?.caches??[]) {
      const faces=new THREE.BufferGeometry();
      faces.setAttribute("position",positions(cache.positions));
      faces.setAttribute("normal",positions(cache.normals));
      faces.setIndex([...cache.indices]); // preserve Rust triangle ordinal
      const edges=new THREE.BufferGeometry();
      edges.setAttribute("position",positions(cache.edges)); // preserve Rust segment ordinal
      const surface=new THREE.Mesh(faces,this.#surface),wire=new THREE.LineSegments(edges,this.#wire);
      this.group.add(surface,wire);
      this.#residents.push({cache,surface,wire});
    }
    this.group.updateMatrixWorld(true);
  }

  clip(planes:THREE.Plane[]) {
    this.#surface.clippingPlanes=planes;
    this.#wire.clippingPlanes=planes;
  }

  pick(binding:KernelViewportBinding,ray:THREE.Raycaster,camera:THREE.Camera,
       ordinary:THREE.Object3D[],allow:boolean,edgeRadius:number):PickResult|undefined {
    if(!this.#residents.length)return;
    const residents=this.#residents,owned=residents.map(r=>r.surface).filter(objectVisible);
    const hit=ray.intersectObjects(owned,false).find(h=>withinClip(camera,h.point));
    if(!hit)return;
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const obstruction=ray.intersectObjects(ordinary.filter(objectVisible),false)
      .find(h=>withinClip(camera,h.point)&&h.distance<=hit.distance+epsilon);
    if(obstruction)return obstruction.distance<hit.distance-epsilon?undefined:claim;
    if(!allow||this.#frame!==binding.view||this.#surface.clippingPlanes?.length)return claim;
    const item=residents.find(r=>r.surface===hit.object);
    if(!item||hit.faceIndex==null)return claim;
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
    const pick=binding.resolve(item.cache,kind,index);
    return pick?.documentId===binding.view.documentId&&pick.revision===binding.view.revision?{claimed:true,pick}:claim;
  }

  #clear() {
    for(const {surface,wire} of this.#residents) {
      this.group.remove(surface,wire);
      surface.geometry.dispose();wire.geometry.dispose();
    }
    this.#residents=[];
  }

  dispose() {
    this.sync(undefined);
    this.group.removeFromParent();
    this.#surface.dispose();this.#wire.dispose();
  }
}
