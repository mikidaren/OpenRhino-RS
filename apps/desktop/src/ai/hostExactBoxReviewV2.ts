import {captureExactPlanAuthorityV2} from "./exactPlanAuthorityV2";
import {prepareAiBoxMetresV2} from "./exactBoxPlanV2";
import type {AiExactActionV2,AiExactBoxMetresV2} from "./exactAiActionV2";
import type {createExactAppSessionV2,PinnedPrimitiveOwnerV2} from "../app/exactAppSessionV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
type App=ReturnType<typeof createExactAppSessionV2>;
export function prepareHostExactBoxReviewV2(metres:AiExactBoxMetresV2,p:{
  operation:App;scope():boolean;documentCurrent():boolean;session():object;projection():KernelReadProjectionV2|undefined;
  selectionVersion():number;planeVersion():number;eligible():boolean;
  submit(raw:string,current:()=>boolean,pinned:PinnedPrimitiveOwnerV2):Promise<string|void>;
}):AiExactActionV2|undefined {
  const plan=prepareAiBoxMetresV2(metres);if(plan.kind!=="ready")return;
  const op=p.operation,epoch=op.blankEpoch();
  const proof=captureExactPlanAuthorityV2(()=>{
    if(!p.scope()||!p.documentCurrent())return;
    return {session:p.session(),selectionVersion:p.selectionVersion(),planeVersion:p.planeVersion(),
      owner:op.active(),lease:op.current(),projection:p.projection(),blankEpoch:p.eligible()?op.blankEpoch():undefined};
  });
  if(!proof)return;
  let cancelled=false;
  return {cancel(){cancelled=true;proof.cancel();},async confirm(){
    try{
      const result=await proof.run((owner,lease,allowed)=>p.submit(plan.rawArgs,allowed,{owner,lease}),
        epoch===undefined?undefined:async claim=>{await op.ensure(()=>!cancelled&&p.documentCurrent()&&p.scope()&&p.eligible(),{epoch,claim});});
      if(cancelled||!p.documentCurrent())return "expired";
      if(result===undefined)return "expired";
      return result==="published"?"published":result==="quarantined"?"unconfirmed":"refused";
    }catch{return cancelled||!p.documentCurrent()?"expired":"unconfirmed";}
  }};
}
