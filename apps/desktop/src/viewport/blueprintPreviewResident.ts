import type * as T from "three";
import type {TriMeshData} from "../types/blueprint";
import {buildSceneMesh,type MeshRecord} from "./materials";

type Inputs=Parameters<typeof buildSceneMesh>[0];
type Row={inputs:Inputs; record:MeshRecord; roots:T.Object3D[]; shadow:boolean; edgeVisible?:boolean};
const sameFields=(a?:object,b?:object)=>a===b||!!a&&!!b&&
  Object.keys(a).length===Object.keys(b).length&&Object.entries(a).every(([key,value])=>
    Object.prototype.hasOwnProperty.call(b,key)&&Object.is(value,(b as Record<string,unknown>)[key]));
const ordinary=(o:T.Object3D)=>o.matrixAutoUpdate&&o.matrixWorldAutoUpdate&&o.layers.mask===1&&
  o.position.x===0&&o.position.y===0&&o.position.z===0&&o.quaternion.x===0&&o.quaternion.y===0&&
  o.quaternion.z===0&&o.quaternion.w===1&&o.scale.x===1&&o.scale.y===1&&o.scale.z===1&&o.renderOrder===0;

// The detached native preview route has immutable world-space geometry, no
// authored transform/edit context and no CAD selection owner. Other routes use
// their original builder. No residency decision is made from an ID prefix.
function reusable(inputs:Inputs,certified:boolean) {
  return certified&&inputs.displayMode==="shaded"&&inputs.isLocked&&!inputs.dimmed&&
    !inputs.standalone&&!inputs.exactOrigin&&!inputs.uvMapping;
}
function sameAppearance(a:Inputs,b:Inputs){
  return a.meshIndex===b.meshIndex&&sameFields(a.archProps,b.archProps)&&sameFields(a.displayOverrides,b.displayOverrides);
}
function remember(inputs:Inputs,record:MeshRecord,roots:T.Object3D[]):Row{
  return {inputs:{...inputs,archProps:inputs.archProps&&{...inputs.archProps},
    displayOverrides:inputs.displayOverrides&&{...inputs.displayOverrides}},
    record,roots,shadow:record.object.castShadow,edgeVisible:record.displayEdge?.visible};
}

/** Keep at most the previous rendered generation, keyed by the immutable
 * source object (never merely an entity ID). Preserve Three creation ordering:
 * an unchanged prefix retains whole residents, later unchanged rows transfer
 * GPU buffers to fresh object/material wrappers. Equal-depth translucent wires
 * and coplanar opaque surfaces still sort in the same order as a full rebuild. */
class BlueprintPreviewResident {
  private rows=new Map<TriMeshData,Row>();
  get hasRows(){return this.rows.size>0;}
  clear(){this.rows.clear();}
  begin(model:T.Group,detached:T.Object3D[]){
    const previous=this.rows;
    this.rows=new Map();
    const retired=new Set(detached),keepGeometry=new Set<T.BufferGeometry>();
    let prefix=true,prefixRoots=0;
    const build=(inputs:Inputs,certified:boolean)=>{
      const eligible=reusable(inputs,certified);
      const row=eligible?previous.get(inputs.mesh):undefined;
      // A row may occur only once in the next publication; no shared/double owner.
      if(row)previous.delete(inputs.mesh);
      const old=row&&row.roots.every(root=>retired.has(root));
      const retained=prefix&&old&&row&&sameAppearance(row.inputs,inputs)&&row.roots.every((root,i)=>
        detached[prefixRoots+i]===root&&ordinary(root));
      if(retained&&row){
        for(const root of row.roots){retired.delete(root);model.add(root);}
        prefixRoots+=row.roots.length;
        // A fresh generation has fresh visibility before the normal LOD pass.
        row.record.object.visible=true;
        row.record.object.castShadow=row.shadow;
        if(row.record.displayEdge){
          row.record.displayEdge.visible=row.edgeVisible!;
          delete row.record.displayEdge.userData.lodEdgeVisible;
        }
        this.rows.set(inputs.mesh,row);
        return row.record;
      }
      prefix=false;
      // Transfer only the actual buffer objects owned by that retired row.
      // Rebuild all appearance and object state; do not transfer stale handles.
      const reuseGeometry=old&&row?{surface:row.record.object.geometry,edge:row.record.displayEdge?.geometry}:undefined;
      const start=model.children.length;
      const record=buildSceneMesh({...inputs,reuseGeometry});
      if(reuseGeometry){
        if(record.object.geometry===reuseGeometry.surface)keepGeometry.add(reuseGeometry.surface);
        if(reuseGeometry.edge&&record.displayEdge?.geometry===reuseGeometry.edge)keepGeometry.add(reuseGeometry.edge);
      }
      if(eligible)this.rows.set(inputs.mesh,remember(inputs,record,model.children.slice(start)));
      return record;
    };
    return {build,finish:()=>{
      for(const root of retired)root.traverse(object=>{
        const drawable=object as T.Mesh;
        if(drawable.geometry&&!keepGeometry.has(drawable.geometry))drawable.geometry.dispose();
        const material=drawable.material;
        if(Array.isArray(material))material.forEach(m=>m.dispose());
        else material?.dispose();
      });
      retired.clear();
    }};
  }
}
const passes=new WeakMap<T.Group,BlueprintPreviewResident>();
export function blueprintPreviewResident(model:T.Group){
  let pass=passes.get(model);
  if(!pass)passes.set(model,pass=new BlueprintPreviewResident());
  return pass;
}
