import type { Group, Object3D } from "three";
import { buildSceneMesh, type MeshRecord } from "./materials";
import { disposeObject } from "./constants";

type Inputs = Parameters<typeof buildSceneMesh>[0];
type Row = { inputs: Inputs; roots: Object3D[]; record: MeshRecord };

// App regenerates defaultArchProps when a neighbouring body is committed.
// Compare every own field, not just today's list of PBR overrides.
function sameFields<T extends object>(a:T,b:T,skip?:keyof T) {
  const keys=Object.keys(a) as (keyof T)[];
  return keys.length===Object.keys(b).length && keys.every(k=>
    Object.prototype.hasOwnProperty.call(b,k) && (k===skip || Object.is(a[k],b[k])));
}

function sameInputs(a:Inputs,b:Inputs) {
  return sameFields(a,b,"archProps") && (a.archProps===b.archProps ||
    !!a.archProps && !!b.archProps && sameFields(a.archProps,b.archProps));
}

// Scope is one viewport and at most the previous visible generation. A removed,
// hidden or replaced row is retired, never kept around as a detached GPU cache.
export class ExactMeshPass {
  private rows = new Map<number,Row>();

  clear() { this.rows.clear(); }

  begin(model:Group) {
    const previous=this.rows;
    this.rows=new Map();
    const retired=new Set(model.children);
    // Preserve the same authored and pick order as a full rebuild. World-space
    // edges may be siblings; anchored edges are children of the shaded mesh.
    for (const obj of retired) model.remove(obj);
    return {
      build:(inputs:Inputs)=>{
        const row=previous.get(inputs.meshIndex);
        if (row && inputs.standalone && row.inputs.model===model &&
            sameInputs(row.inputs,inputs) &&
            row.roots.every(obj=>retired.has(obj) && obj.matrixAutoUpdate)) {
          for (const obj of row.roots) { retired.delete(obj); model.add(obj); }
          row.record.setSelected(false); // selectionUpdater starts with an empty set
          this.rows.set(inputs.meshIndex,row);
          return row.record;
        }
        const start=model.children.length;
        const record=buildSceneMesh(inputs);
        if (inputs.standalone)
          this.rows.set(inputs.meshIndex,{inputs:{...inputs,archProps:inputs.archProps && {...inputs.archProps}},record,roots:model.children.slice(start)});
        return record;
      },
      finish:()=>{ for (const obj of retired) disposeObject(obj); retired.clear(); },
    };
  }
}
