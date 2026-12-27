import type {createExactAuthoringV2,ExactAuthoringLeaseV2,ExactUnionPreviewLeaseV2,ExactBooleanReplacementCommandV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import {isSolidBatchCommandV2,type ExactSolidBatchFeatureCommandV2} from "./exactSolidBatchFeatureV2";
import type {ExactUnionReplacementV2} from "../viewport/exactUnionReplacementSceneV2";

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
export type ExactUnionRequestV2=Readonly<{
  lease:ExactAuthoringLeaseV2; operands:readonly string[]; current():boolean;published?():void;
  controller:Pick<Authoring,"previewUnionReplacement"|"markPreviewUnionReplacementRendered"|"commitPreviewUnionReplacement"|"cancelPreviewOutputs">;
}>;
export type ExactBooleanRequestV2=ExactUnionRequestV2 & Readonly<{
  command:ExactBooleanReplacementCommandV2; source:KernelReadProjectionV2; name:string;
  controller:ExactUnionRequestV2["controller"]&Pick<Authoring,"previewBooleanReplacement">;
}>;
export type ExactEdgeFeatureRequestV2=ExactUnionRequestV2 & Readonly<{
  command:ExactEdgeFeatureBatchV2;source:KernelReadProjectionV2;name:string;
  controller:ExactUnionRequestV2["controller"]&Pick<Authoring,"previewEdgeReplacement">;
}>;
export type ExactSolidBatchFeatureRequestV2=ExactUnionRequestV2 & Readonly<{
  command:ExactSolidBatchFeatureCommandV2;source:KernelReadProjectionV2;name:string;
  controller:ExactUnionRequestV2["controller"]&Pick<Authoring,"previewSolidBatchReplacement">;
}>;
type Request=ExactUnionRequestV2|ExactBooleanRequestV2|ExactEdgeFeatureRequestV2|ExactSolidBatchFeatureRequestV2;
const solidRequest=(r:ExactBooleanRequestV2|ExactEdgeFeatureRequestV2|ExactSolidBatchFeatureRequestV2):r is ExactSolidBatchFeatureRequestV2=>isSolidBatchCommandV2(r.command);
const edgeRequest=(r:ExactBooleanRequestV2|ExactEdgeFeatureRequestV2|ExactSolidBatchFeatureRequestV2):r is ExactEdgeFeatureRequestV2=>
  r.command.type==="fillet_edges"||r.command.type==="chamfer_edges";
type Draft={request:Request;abort:AbortController;token?:ExactUnionPreviewLeaseV2;painted:boolean;confirming:boolean;submitting:boolean};
type Report=(level:"info"|"result"|"error",message:string)=>void;

/** Replacement and additive previews use disjoint receipts. This owner exposes
 * no execute port; a refused draft cannot fall back to the binary edit. */
export function createExactUnionDraftV2(present:(overlay?:ExactUnionReplacementV2)=>void,report:Report){
  let active:Draft|undefined,settled:Promise<void>=Promise.resolve();
  const label=(req:Request)=>"command" in req?req.name:"BooleanUnion";
  const queue=(req:Request,f:()=>Promise<void>)=>{settled=settled.then(f).catch(()=>{report("error",label(req)+": unable to verify native state.");});};
  const current=(d:Draft)=>d===active&&!d.abort.signal.aborted&&d.request.current();
  const close=(d:Draft)=>{if(d===active){active=undefined;present();}};
  async function retire(d:Draft){
    const token=d.token;if(!token)return;d.token=undefined;
    const r=await d.request.controller.cancelPreviewOutputs(d.request.lease,token);
    if(r.kind==="quarantined")report("error",label(d.request)+": cancellation could not be verified.");
  }
  function cancel(announce=false){
    const d=active;if(!d)return false;
    if(d.submitting)return true; // commit already dispatched; consume repeats, never resubmit
    d.abort.abort();close(d);queue(d.request,()=>retire(d));
    if(announce)report("info",label(d.request)+": preview cancelled.");
    return true;
  }
  function stage(req:Request){
    if(active?.submitting)return;
    cancel();
    if(!req.current())return;
    const d:Draft=active={request:req,abort:new AbortController(),painted:false,confirming:false,submitting:false};
    const name=label(req);
    queue(req,async()=>{
      if(!current(d)){close(d);return;}
      try{
      const result=await ("command" in req?
        solidRequest(req)?req.controller.previewSolidBatchReplacement(req.lease,"viewport-solid-feature",req.command,req.source,()=>current(d),d.abort.signal):
        edgeRequest(req)?req.controller.previewEdgeReplacement(req.lease,"viewport-edge-feature",req.command,req.source,()=>current(d),d.abort.signal):
        req.controller.previewBooleanReplacement(req.lease,"viewport-boolean",req.command,req.source,()=>current(d),d.abort.signal):
        req.controller.previewUnionReplacement(req.lease,"viewport-union",req.operands,()=>current(d),d.abort.signal));
      if(result.kind!=="preview"){
        if(d===active){
          close(d);
          if(result.kind==="rejected"&&result.code==="previewUnchanged")
            report("info",name+": these solids produce no change.");
          else report("error",name+": "+(result.kind==="rejected"?result.message??result.code:result.kind));
        }
        return;
      }
      d.token=result.lease;
      if(!current(d)){close(d);await retire(d);return;}
      present({lease:result.lease,projection:result.projection,rendered(ids,masked,projection,proof){
        if(!current(d)){if(d===active)cancel(true);return;}
        if(req.controller.markPreviewUnionReplacementRendered(req.lease,result.lease,ids,masked,projection,proof)){
          d.painted=true;report("info",name+": "+(ids.length?"Native replacement preview drawn.":"No solid remains in the preview.")+" Press Enter to commit or Esc to cancel.");
        }else{
          cancel();report("error",name+": replacement no longer matches your selection. Select the solids again.");
        }
      },retired(reason){if(d===active){cancel(!reason);if(reason)report("info",name+": "+reason);}}});
      }catch{close(d);await retire(d);report("error",name+": could not verify the preview. No geometry changed.");}
    });
  }
  function enter(){
    const d=active;if(!d)return false;
    if(d.confirming||d.submitting)return true;
    if(!current(d)){cancel(true);return true;}
    const name=label(d.request);
    if(!d.token||!d.painted){report("info",name+": wait for the native replacement to draw, then press Enter.");return true;}
    const token=d.token;d.confirming=true;
    queue(d.request,async()=>{
      if(!current(d)){close(d);await retire(d);return;}
      d.submitting=true;
      try{
        const result=await d.request.controller.commitPreviewUnionReplacement(d.request.lease,token);
        if(result.kind==="published"){d.token=undefined;d.request.published?.();report("result",name+": exact edit committed. One Undo restores the inputs.");}
        else{
          report("error",name+": "+(result.kind==="rejected"?result.message??result.code:result.kind));
          await retire(d);
        }
      }finally{close(d);}
    });
    return true;
  }
  function invalidate(){if(active&&!current(active))cancel(true);}
  return {stage,enter,cancel,invalidate,active:()=>!!active,settled:()=>settled};
}
