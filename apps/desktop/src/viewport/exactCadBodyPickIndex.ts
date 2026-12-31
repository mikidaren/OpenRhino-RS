import {type Box3,type BufferGeometry,type Group,type LineSegments,type Mesh,type Ray} from "three";
import {NativeOccurrenceIndexV2,type NativeOccurrenceV2} from "./nativeOccurrenceIndexV2";

type Resident=Readonly<{root:Group;surface:Mesh;wire:LineSegments}>;
const key=(id:string)=>({instanceId:id,instancePath:[],objectId:id});
function item(id:string,geometry:BufferGeometry,row:Resident):NativeOccurrenceV2|undefined {
  if(!geometry.boundingBox)geometry.computeBoundingBox();
  const bounds=geometry.boundingBox;
  if(bounds&&!bounds.isEmpty()&&
    bounds.min.toArray().every(Number.isFinite)&&bounds.max.toArray().every(Number.isFinite)&&
    row.root.matrix.elements.every(Number.isFinite)){
    // A transformed empty/nonfinite box is not indexable; keep its original
    // narrow-phase path instead of quietly removing a display resident.
    const transformed=bounds.clone().applyMatrix4(row.root.matrix);
    if(!transformed.isEmpty()&&transformed.min.toArray().every(Number.isFinite)&&transformed.max.toArray().every(Number.isFinite))
      return {...key(id),geometry,transform:row.root.matrix};
  }
}
/** Exact read broad phase only. Rays still hit the original Three geometry
 * (including its native triangle/edge ordinals) and caller visibility rules. */
export class ExactCadBodyPickIndex<T extends Resident> {
  #surfaces=new NativeOccurrenceIndexV2();
  #edges=new NativeOccurrenceIndexV2();
  #fallbackSurface=new Map<string,T>();
  #fallbackEdge=new Map<string,T>();
  #rows:ReadonlyMap<string,T>;
  #maxAbs=1;
  constructor(initial:ReadonlyMap<string,T>){
    const surfaces:NativeOccurrenceV2[]=[],edges:NativeOccurrenceV2[]=[];
    for(const [id,row] of initial){
      const face=item(id,row.surface.geometry,row),edge=item(id,row.wire.geometry,row);
      if(face)surfaces.push(face);else this.#fallbackSurface.set(id,row);
      if(edge)edges.push(edge);else this.#fallbackEdge.set(id,row);
    }
    this.#surfaces=new NativeOccurrenceIndexV2(surfaces);
    this.#edges=new NativeOccurrenceIndexV2(edges);
    this.#rows=initial;
    this.#roundingBound();
  }
  /** The presentation sync already compared every native display buffer and
   * transform. Its immutable published map and affected ids avoid repeating
   * the full document traversal, even when only native revision changed. */
  reconcile(next:ReadonlyMap<string,T>,changed:ReadonlySet<string>){
    const refresh=(index:NativeOccurrenceIndexV2,fallback:Map<string,T>,geometry:BufferGeometry,row:T,id:string)=>{
      const prior=index.get(key(id));
      if(prior?.geometry===geometry&&prior.transform.equals(row.root.matrix))return;
      const current=item(id,geometry,row);
      if(current){index.upsert(current);fallback.delete(id);}
      else{index.remove(key(id));fallback.set(id,row);}
    };
    for(const id of changed){
      const row=next.get(id);
      if(row){
        refresh(this.#surfaces,this.#fallbackSurface,row.surface.geometry,row,id);
        refresh(this.#edges,this.#fallbackEdge,row.wire.geometry,row,id);
      }else{
        this.#surfaces.remove(key(id));this.#edges.remove(key(id));this.#fallbackSurface.delete(id);this.#fallbackEdge.delete(id);
      }
    }
    this.#rows=next;
    if(changed.size)this.#roundingBound();
  }
  #roundingBound(){
    // Bound any floating-point cancellation at very large coordinates.
    const bounds=this.#surfaces.bounds();
    if(bounds){
      this.#maxAbs=Math.max(bounds.max.length(),bounds.min.length(),1);
    }
  }
  query(ray:Ray,radius?:number|((box:Box3)=>number)):T[] {
    const edge=radius!==undefined, index=edge?this.#edges:this.#surfaces;
    const fallback=edge?this.#fallbackEdge:this.#fallbackSurface;
    const e=this.#maxAbs*Number.EPSILON*32;
    const allowance=typeof radius==="function"?(box:Box3)=>radius(box)+e:(radius??0)+e;
    if(typeof allowance==="number"&&!Number.isFinite(allowance))return [...this.#rows.values()];
    return [...index.queryRay(ray,allowance).map(r=>this.#rows.get(r.objectId)!),...fallback.values()];
  }
}
