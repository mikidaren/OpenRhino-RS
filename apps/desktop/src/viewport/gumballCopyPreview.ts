import * as THREE from "three";
import {applyGumballDeltaToOriginals,type GumballSnapshot} from "./gumball";
import {createExactGumballGhostBatch} from "./exactGumballGhostBatch";
import {invalidateCurvePickBounds} from "./curvePickSpatialIndex";

type DrawOpportunity=(finish:()=>void)=>()=>void;
const sceneFrames=new WeakMap<THREE.Object3D,DrawOpportunity>();
export function bindGumballPreviewFrames(scene:THREE.Scene,afterDraw:DrawOpportunity){
  sceneFrames.set(scene,afterDraw);
  return ()=>{sceneFrames.delete(scene);};
}

/** Copy uses scene-local render duplicates, never document objects or pick records. */
export function createGumballCopyPreview() {
  let owner:GumballSnapshot|undefined, copies:GumballSnapshot["originals"]=[];
  const materials=new Set<THREE.Material>();
  let batch:ReturnType<typeof createExactGumballGhostBatch>|undefined;
  function fade(source:THREE.Material){
    const material=source.clone();material.transparent=true;material.opacity*=0.42;material.depthWrite=false;
    materials.add(material);return material;
  }
  function clear(){
    batch?.dispose();batch=undefined;
    for(const {object} of copies) object.removeFromParent();
    for(const material of materials) material.dispose();
    materials.clear(); copies=[]; owner=undefined;
  }
  function restore(snapshot:GumballSnapshot) {
    for(const {object,matrix,matrixAutoUpdate} of snapshot.originals) {
      invalidateCurvePickBounds(object);
      object.matrix.copy(matrix);matrix.decompose(object.position,object.quaternion,object.scale);
      object.matrixAutoUpdate=matrixAutoUpdate??true;object.matrixWorldNeedsUpdate=true;
    }
  }
  function show(pivot:THREE.Object3D,snapshot:GumballSnapshot,ghostOnly=false) {
    if(owner!==snapshot) {
      clear();owner=snapshot;
      if(ghostOnly&&snapshot.originals.length>=32)batch=createExactGumballGhostBatch(snapshot,fade);
      copies=(batch?.remaining??snapshot.originals).flatMap(({object,matrix,matrixAutoUpdate})=>{
        if(!object.parent)return [];
        const copy=object.clone(true);
        copy.traverse(child=>{
          const drawable=child as THREE.Mesh;
          if(!drawable.material)return;
          drawable.material=Array.isArray(drawable.material)?drawable.material.map(fade):fade(drawable.material);
          child.raycast=()=>{}; // Visual only, even when a scene consumer raycasts recursively.
        });
        copy.name=ghostOnly?"Exact Gumball preview":"Gumball copy preview";object.parent.add(copy);
        if(ghostOnly)copy.matrixAutoUpdate=false;
        return [{object:copy,matrix,matrixAutoUpdate:ghostOnly?false:matrixAutoUpdate}];
      });
    }
    if(!ghostOnly)restore(snapshot);
    batch?.update(pivot);
    applyGumballDeltaToOriginals(pivot,{...snapshot,originals:copies});
  }
  function afterDrawOpportunity(finish:()=>void){
    let root:THREE.Object3D|undefined=batch?.roots[0]??copies[0]?.object;
    while(root?.parent)root=root.parent;
    return root&&sceneFrames.get(root)?.(finish);
  }
  return {show,clear,restore,afterDrawOpportunity};
}
