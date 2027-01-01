import type {ExactAuthoringLeaseV2,ExactPreviewOutputV2,ExactPreviewOutputsLeaseV2,createExactAuthoringV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";
export type ExactArrayDraftReportV2=(kind:"info"|"error"|"result",message:string)=>void;

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
export type ExactArrayRequestV2=Readonly<{
  name:string;owner:string;lease:ExactAuthoringLeaseV2;outputs:readonly ExactPreviewOutputV2[];command:unknown;
  current():boolean;
  controller:Pick<Authoring,"previewOutputs"|"markPreviewOutputsRendered"|"commitPreviewOutputs"|"cancelPreviewOutputs">;
}>;
type Draft={
  request:ExactArrayRequestV2;
  abort:AbortController;
  lease?:ExactPreviewOutputsLeaseV2;
  painted:boolean;
  confirmed:boolean;
  committing:boolean;
};

/** Owns one native draft. An early click/Enter never queues confirmation. */
export function createExactArrayDraftV2(present:(view?:ExactOutputsPreviewV2)=>void,report:ExactArrayDraftReportV2){
  let active:Draft|undefined,queue:Promise<void>=Promise.resolve();
  const refused=new WeakSet<ExactArrayRequestV2>();
  function serial(action:()=>Promise<void>){queue=queue.then(action).catch(()=>{});}
  const current=(draft:Draft)=>active===draft&&draft.request.current();
  async function cancelLease(draft:Draft){
    const token=draft.lease;draft.lease=undefined;
    if(!token)return;
    const {controller,lease,name}=draft.request;
    try{
      const result=await controller.cancelPreviewOutputs(lease,token);
      if(result.kind==="quarantined")report("error",name+": native preview cancellation could not be verified.");
    }catch{report("error",name+": native preview cancellation could not be verified.");}
  }
  function close(draft:Draft){
    if(active===draft){active=undefined;present();}
  }
  function cancel(announce=false){
    const draft=active;
    if(!draft||draft.committing)return false;
    draft.abort.abort();close(draft);serial(()=>cancelLease(draft));
    if(announce)report("info",draft.request.name+": native preview cancelled. No geometry changed.");
    return true;
  }
  function invalidate(){
    if(active&&!current(active))cancel(true);
  }
  function tryCommit(draft:Draft){
    if(!current(draft)){invalidate();return;}
    if(!draft.confirmed||!draft.painted||draft.committing||!draft.lease)return;
    draft.committing=true;
    const {controller,lease,name,outputs}=draft.request;
    const token=draft.lease;
    serial(async()=>{
      // Other UI changes can arrive before this queued operation starts.
      if(!current(draft)){
        close(draft);await cancelLease(draft);
        report("info",name+": selection or workplane changed. No geometry changed.");return;
      }
      try{
        const result=await controller.commitPreviewOutputs(lease,token);
        if(result.kind==="published"){
          draft.lease=undefined;
          report("result",name+": "+outputs.length+" exact copies placed. One Undo removes the copies.");
        }else{
          await cancelLease(draft);
          report("error",name+": native array commit "+(result.kind==="rejected"?"refused ("+result.code+")":result.kind)+
            ". Check document state; no fallback was attempted.");
        }
      }catch{
        await cancelLease(draft);
        report("error",name+": native array commit could not be verified. No fallback was attempted.");
      }finally{close(draft);}
    });
  }
  function stage(request:ExactArrayRequestV2){
    if(active?.request===request||active?.committing||refused.has(request)||!request.current())return;
    cancel();
    const draft:Draft=active={request,abort:new AbortController(),painted:false,confirmed:false,committing:false};
    const {controller,lease,owner,outputs,command,name}=request;
    serial(async()=>{
      if(!current(draft)){if(active===draft)cancel(true);return;}
      try{
        const p=await controller.previewOutputs(lease,owner,outputs,command,()=>current(draft),draft.abort.signal);
        if(p.kind==="preview"){
          draft.lease=p.lease;
          if(!current(draft)){close(draft);await cancelLease(draft);return;}
          present({lease:p.lease,projection:p.projection,rendered(ids,projection){
            if(!current(draft)){invalidate();return;}
            if(controller.markPreviewOutputsRendered(lease,p.lease,ids,projection)){
              draft.painted=true;tryCommit(draft);
            }
          }});
        }else if(active===draft){
          refused.add(request);close(draft);
          const detail=p.kind==="rejected"?p.message??p.code:p.kind;
          report("error",name+": native preview refused ("+detail+"). No fallback was attempted.");
        }
      }catch{
        refused.add(request);close(draft);await cancelLease(draft);
        report("error",name+": native array preview could not be verified. No fallback was attempted.");
      }
    });
  }
  function confirm(request:ExactArrayRequestV2){
    stage(request);
    const draft=active;
    if(draft?.request!==request||draft.confirmed)return;
    if(!draft.lease||!draft.painted){
      report("info",request.name+": all exact copies must draw before confirmation. Zoom out if needed, then press Enter or click again.");return;
    }
    draft.confirmed=true;
    tryCommit(draft);
  }
  // All native arrays require a fresh user confirmation after every
  // exact output has actually painted, rather than queuing an early Enter.
  function previewStatus(request:ExactArrayRequestV2):"ready"|"waiting"|"unavailable" {
    const draft=active;
    if(!draft||draft.request!==request||draft.committing||!current(draft))return "unavailable";
    return draft.lease&&draft.painted?"ready":"waiting";
  }
  /** A guide-only pattern must not race a previous, smaller native draft.
   * Wait through the queued late-preview cancellation; the authoring owner
   * still proves the live revision and absence of a lease before execution. */
  async function retireForDirect(){
    if(active?.committing)return false;
    cancel();
    await queue;
    return !active;
  }
  return {stage,confirm,cancel,invalidate,previewStatus,retireForDirect};
}
