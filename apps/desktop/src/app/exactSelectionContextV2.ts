import { invoke } from "@tauri-apps/api/core";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { KernelDisplayPickV2, KernelReadLeaseV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import type { bindExactSubobjectEditV2 } from "./exactSubobjectEditV2";

type Picks=Pick<ReturnType<typeof createExactInteractionSelectionV2>,"get"|"version">;
type Binding=Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"bodyEditSelection"|"ownsCurve"|"ownsPoint"|"ownsBody">
  & Pick<ReturnType<typeof bindExactSubobjectEditV2>,"owns">;
export interface SelectionContextPortsV2{
  exactV2:{active():{controller:{canSave():boolean}}|undefined; current():KernelReadLeaseV2|undefined};
  documentStore:{readonly session:object;getKernelReadProjectionV2():KernelReadProjectionV2|undefined};
  exactPicks:Picks;viewV2:Binding|undefined;isTauri:boolean;
  blocked(kind:"body"|"curve"|"point",id:string):boolean;
}
type Target={kind:"body"|"curve"|"point"|"face"|"edge";entityId:string;topologyId?:string;objectId?:string};

function viewportTargets(ports:SelectionContextPortsV2,b:Binding,snapshot:ReturnType<Picks["get"]>):Target[]|undefined{
  const view=b.view,graph=view.documentGraph,rows:Target[]=[];
  if(graph?.status==="unavailable"||snapshot.view&&snapshot.view!==view)return;
  if(!snapshot.view)return rows;
  const byEntity=new Map(graph?.objects.map(o=>[o.entityId,o])),layers=new Map(graph?.layers.map(l=>[l.id,l]));
  const seen=new Set<string>();
  const add=(target:Target)=>{
    const {kind,entityId}=target,row=byEntity.get(entityId);
    if(ports.blocked(kind==="face"||kind==="edge"?"body":kind,entityId))return false;
    if(row){
      if(row.owner.kind!=="model"||row.mode!=="normal")return false;
      for(let id:string|null=row.layer;id!==null;){
        const layer=layers.get(id);
        if(!layer?.visible||layer.locked)return false;
        id=layer.parent;
      }
      target.objectId=row.id;
    }
    const key=JSON.stringify([kind,entityId,target.topologyId]);
    if(!seen.has(key)){seen.add(key);rows.push(target);}
    return true;
  };
  const body=(p:KernelDisplayPickV2)=>b.owns(p)&&!!b.bodyEditSelection(p)&&add({kind:"body",entityId:p.bodyId});
  const sub=(p:KernelDisplayPickV2)=>b.owns(p)&&!b.ownsBody(p)&&add({kind:p.kind,entityId:p.bodyId,topologyId:p.id});
  const {group,body:single,curve,subObjects}=snapshot;
  if(single){
    // An extended pick retains the preceding target for ordered native commands.
    // Prove both handles even if they name the same topology element.
    const accept=single.intent==="body"?body:sub;
    if(single.previous&&!accept(single.previous)||!accept(single.pick))return;
  }
  if(group&&!group.bodies.every(body)||subObjects&&!subObjects.every(sub))return;
  const curves=group?.curves??(curve?[curve]:[]),points=group?.points??[];
  if(curves.length){
    const present=new Set(view.curveCaches?.map(c=>c.entityId));
    if(!curves.every(p=>present.has(p.entityId)&&b.ownsCurve(p)&&add({kind:"curve",entityId:p.entityId})))return;
  }
  if(points.length){
    const present=new Set(view.pointCaches?.map(c=>c.entityId));
    if(!points.every(p=>present.has(p.entityId)&&b.ownsPoint(p)&&add({kind:"point",entityId:p.entityId})))return;
  }
  return rows;
}

type Request={documentId:string;expectedRevision:number};
type ReadNative=(request:Request)=>Promise<unknown>;
const readNative:ReadNative=request=>invoke("native_selection_context_v1",{request});
const generation=(n:unknown)=>typeof n==="number"&&Number.isSafeInteger(n)&&n>=0;
function nativeScope(value:unknown,lease:KernelReadLeaseV2){
  if(!value||typeof value!=="object")return;
  const r=value as Record<string,unknown>;
  if(r.documentId!==lease.documentId||r.revision!==lease.revision||r.selectionStatus!=="unavailable")return;
  if(r.nativeFocus==="unavailable"&&r.selectionGeneration===null&&r.planeGeneration===null)return {focus:"unavailable"};
  if(r.nativeFocus==="verified"&&generation(r.selectionGeneration)&&generation(r.planeGeneration))
    return {focus:"verified",selectionGeneration:r.selectionGeneration,planeGeneration:r.planeGeneration};
}

/** Read-only, for a human inspecting the workbench. IDs are never passed to the host as a selection
 * or returned as an edit capability. An IPC round-trip cannot promote renderer picks to OS input. */
export async function describeSelectionContextV2(p:SelectionContextPortsV2|undefined,zh:boolean,read:ReadNative=readNative,
  bindingCurrent:(scope:SelectionContextPortsV2)=>boolean=()=>true):Promise<string>{
  const missing=zh?"SelectionContext：无当前精确文档上下文。":"SelectionContext: no current exact context.";
  const stale=zh?"SelectionContext：文档、修订或选集已改变，已丢弃结果。":"SelectionContext: document, revision or selection changed; result discarded.";
  if(!p)return missing;
  const {exactV2,documentStore,exactPicks,viewV2:b}=p;
  const lease=exactV2.current(),owner=exactV2.active(),session=documentStore.session,view=documentStore.getKernelReadProjectionV2();
  if(!b||!view||!owner?.controller.canSave()||!lease||b.view!==view||lease.documentId!==view.documentId||lease.revision!==view.revision)return missing;
  const snapshot=exactPicks.get(),epoch=exactPicks.version;
  const current=()=>{const l=exactV2.current();return bindingCurrent(p)&&documentStore.session===session&&exactV2.active()===owner&&owner.controller.canSave()&&
    l?.documentId===lease.documentId&&l.revision===lease.revision&&documentStore.getKernelReadProjectionV2()===view&&
    exactPicks.version===epoch&&exactPicks.get()===snapshot;};
  let host:ReturnType<typeof nativeScope>;
  if(p.isTauri){
    try{host=nativeScope(await read({documentId:lease.documentId,expectedRevision:lease.revision}),lease);}catch{/* fail closed */}
    if(!current())return stale;
    if(!host)return zh?"SelectionContext：原生宿主无法核验当前上下文；不报告对象 ID。":"SelectionContext: native host could not verify this context; no IDs reported.";
  }
  const targets=viewportTargets(p,b,snapshot);
  if(!current())return stale;
  if(!targets)return zh?"SelectionContext：当前文档中无法核验完整视口选集；不报告对象 ID。":"SelectionContext: the complete viewport selection could not be verified; no IDs reported.";
  const native=zh?"原生实时选集不可验证":"native live selection unavailable";
  const visible=targets.length?JSON.stringify(targets.slice(0,8)):(zh?"无已核验的根对象或子拓扑拾取":"no verified root or subtopology picks");
  return 'SelectionContext: '+JSON.stringify({documentId:lease.documentId,revision:lease.revision,viewportSelectionGeneration:epoch,
    undoDepth:view.undoDepth,redoDepth:view.redoDepth,...(host?{nativeScope:host}:{runtime:"web"})})+
    (zh?'；工作台视口拾取 ':'; viewport picks ')+targets.length+': '+visible+(targets.length>8?(zh?"（仅列前 8 项）":" (first 8 shown)"):"")+'; '+native+'.';
}
