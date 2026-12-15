import { Box3, Vector3, type Group, type Scene } from "three";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import type { DxfLineReference } from "../cad/retainedDxfLines";

type Prepared = { group:Group; dispose:()=>void };
type Support = { build:(ref:DxfLineReference)=>Prepared;
  bounds:(ref:DxfLineReference)=>{min:[number,number,number];max:[number,number,number]}|null };
export type CadReferenceRenderState = "empty"|"loading"|"ready"|"failed"|"context-lost";

async function loadSupport():Promise<Support> {
  const [render,data]=await Promise.all([
    import("../cad/retainedDxfLinePreview"), import("../cad/retainedDxfLines"),
  ]);
  return {build:render.buildRetainedDxfLinePreview,bounds:data.retainedReferenceBounds};
}

/** Read-only scene sibling. No model edit/selection records, no visible
 * partial batch if lazy preparation or any certified asset failed. */
export function createCadReferenceRenderOwner(
  scene:Scene, notify:(state:CadReferenceRenderState)=>void,
  load:()=>Promise<Support>=loadSupport,
) {
  let desired:RetainedDxfAssets|undefined;
  let disposed=false, suspended=false, shown=true, generation=0;
  let ready:Prepared[]=[], readyBox:Box3|null=null;
  let state:CadReferenceRenderState="empty";
  function publish(next:CadReferenceRenderState) {
    state=next;
    notify(next);
  }
  function release(handles:Prepared[]) {
    for(const item of handles) {
      item.group.removeFromParent();
      item.dispose();
    }
  }
  async function prepare(assets:RetainedDxfAssets, epoch:number) {
    const batch:Prepared[]=[];
    try {
      const support=await load();
      if(epoch!==generation) return;
      const box=new Box3();
      for(const asset of assets) {
        const bounds=support.bounds(asset.reference);
        if(bounds) box.union(new Box3(new Vector3(...bounds.min),new Vector3(...bounds.max)));
        batch.push(support.build(asset.reference));
      }
      if(epoch!==generation) { release(batch);return; }
      for(const item of batch) {
        item.group.visible=shown;
        scene.add(item.group);
      }
      ready=batch;
      readyBox=box.isEmpty()?null:box;
      publish("ready");
    } catch {
      release(batch);
      if(epoch===generation) { ready=[];readyBox=null;publish("failed"); }
    }
  }
  function refresh() {
    const epoch=++generation;
    release(ready);ready=[];readyBox=null;
    if(!desired?.length) publish("empty");
    else if(suspended) publish("context-lost");
    else {
      publish("loading");
      void prepare(desired,epoch);
    }
  }
  return {
    set(assets:RetainedDxfAssets|undefined) {
      if(disposed || desired===assets) return;
      desired=assets;
      refresh();
    },
    setShown(value:boolean) {
      shown=value;
      for(const item of ready) item.group.visible=value;
    },
    contextLost() { if(!disposed&&!suspended){suspended=true;refresh();} },
    contextRestored() { if(!disposed&&suspended){suspended=false;refresh();} },
    state:()=>state,
    bounds:()=>shown ? readyBox : null,
    dispose() {
      if(disposed) return;
      disposed=true;generation++;desired=undefined;
      release(ready);ready=[];readyBox=null;
    },
  };
}
