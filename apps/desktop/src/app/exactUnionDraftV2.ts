import type {createExactAuthoringV2,ExactAuthoringLeaseV2,ExactUnionPreviewLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactUnionReplacementV2} from "../viewport/exactUnionReplacementSceneV2";

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
export type ExactUnionRequestV2=Readonly<{
  lease:ExactAuthoringLeaseV2; operands:readonly string[]; current():boolean;published?():void;
  controller:Pick<Authoring,"previewUnionReplacement"|"markPreviewUnionReplacementRendered"|"commitPreviewUnionReplacement"|"cancelPreviewOutputs">;
}>;
type Draft={request:ExactUnionRequestV2;abort:AbortController;token?:ExactUnionPreviewLeaseV2;painted:boolean;confirming:boolean;submitting:boolean};
type Report=(level:"info"|"result"|"error",message:string)=>void;

/** Replacement and additive previews use disjoint receipts. This owner exposes
 * no execute port; a refused draft cannot fall back to the binary edit. */
export function createExactUnionDraftV2(present:(overlay?:ExactUnionReplacementV2)=>void,report:Report){
  let active:Draft|undefined,settled:Promise<void>=Promise.resolve();
  const queue=(f:()=>Promise<void>)=>{settled=settled.then(f).catch(()=>{report("error","BooleanUnion: unable to verify native state.");});};
  const current=(d:Draft)=>d===active&&!d.abort.signal.aborted&&d.request.current();
  const close=(d:Draft)=>{if(d===active){active=undefined;present();}};
  async function retire(d:Draft){
    const token=d.token;if(!token)return;d.token=undefined;
    const r=await d.request.controller.cancelPreviewOutputs(d.request.lease,token);
    if(r.kind==="quarantined")report("error","BooleanUnion: cancellation could not be verified.");
  }
  function cancel(announce=false){
    const d=active;if(!d)return false;
    if(d.submitting)return true; // commit already dispatched; consume repeats, never resubmit
    d.abort.abort();close(d);queue(()=>retire(d));
    if(announce)report("info","BooleanUnion: preview cancelled.");
    return true;
  }
  function stage(req:ExactUnionRequestV2){
    if(active?.submitting)return;
    cancel();
    if(!req.current())return;
    const d:Draft=active={request:req,abort:new AbortController(),painted:false,confirming:false,submitting:false};
    queue(async()=>{
      if(!current(d)){close(d);return;}
      try{
      const result=await req.controller.previewUnionReplacement(req.lease,"viewport-union",req.operands,()=>current(d),d.abort.signal);
      if(result.kind!=="preview"){
        if(d===active){close(d);report("error","BooleanUnion: "+(result.kind==="rejected"?result.message??result.code:result.kind));}
        return;
      }
      d.token=result.lease;
      if(!current(d)){close(d);await retire(d);return;}
      present({lease:result.lease,projection:result.projection,rendered(ids,masked,projection,proof){
        if(!current(d)){if(d===active)cancel(true);return;}
        if(req.controller.markPreviewUnionReplacementRendered(req.lease,result.lease,ids,masked,projection,proof)){
          d.painted=true;report("info","BooleanUnion: connected replacement preview drawn. Press Enter to commit or Esc to cancel.");
        }else{
          cancel();report("error","BooleanUnion: replacement receipt no longer matches its source selection.");
        }
      },retired(reason){if(d===active){cancel(!reason);if(reason)report("info","BooleanUnion: "+reason);}}});
      }catch{close(d);await retire(d);report("error","BooleanUnion: unable to verify the native preview. No fallback was attempted.");}
    });
  }
  function enter(){
    const d=active;if(!d)return false;
    if(d.confirming||d.submitting)return true;
    if(!current(d)){cancel(true);return true;}
    if(!d.token||!d.painted){report("info","BooleanUnion: wait for the native replacement to draw, then press Enter.");return true;}
    const token=d.token;d.confirming=true;
    queue(async()=>{
      if(!current(d)){close(d);await retire(d);return;}
      d.submitting=true;
      try{
        const result=await d.request.controller.commitPreviewUnionReplacement(d.request.lease,token);
        if(result.kind==="published"){d.token=undefined;d.request.published?.();report("result","BooleanUnion: exact union committed. One Undo restores the inputs.");}
        else{
          report("error","BooleanUnion: "+(result.kind==="rejected"?result.message??result.code:result.kind));
          await retire(d);
        }
      }finally{close(d);}
    });
    return true;
  }
  function invalidate(){if(active&&!current(active))cancel(true);}
  return {stage,enter,cancel,invalidate,active:()=>!!active,settled:()=>settled};
}
