/** Optional concrete transport; the production entry does not create it. */
import {mixedCadJobBuffers,type MixedCadReply} from "./packedCadMixedTransfer";
import type {MixedCadHostTransport} from "./packedMixedCadHost";

export function createPackedMixedCadBrowserTransport():MixedCadHostTransport {
  let worker:Worker|null=null,abortPending:(()=>void)|null=null;
  const terminate=()=>{worker?.terminate();worker=null;};
  return {
    request(job,signal){
      if(signal.aborted||abortPending)return Promise.reject(Error("Mixed object-snap Worker unavailable"));
      const target=worker??(worker=new Worker(new URL("./packedMixedCadIndex.worker.ts",import.meta.url),{type:"module"}));
      return new Promise<MixedCadReply>((resolve,reject)=>{
        let settled=false;
        const cleanup=()=>{
          if(settled)return false;
          settled=true;
          if(abortPending===abort)abortPending=null;
          signal.removeEventListener("abort",abort);
          target.removeEventListener("error",abort);
          target.removeEventListener("messageerror",abort);
          target.removeEventListener("message",message);
          return true;
        };
        const abort=()=>{
          if(!cleanup())return;
          if(worker===target)terminate();
          reject(Error("Mixed object-snap Worker aborted or failed"));
        };
        const message=(event:MessageEvent<MixedCadReply>)=>{if(cleanup())resolve(event.data);};
        abortPending=abort;
        signal.addEventListener("abort",abort,{once:true});
        target.addEventListener("error",abort);
        target.addEventListener("messageerror",abort);
        target.addEventListener("message",message);
        try{target.postMessage(job,mixedCadJobBuffers(job));}catch{abort();}
      });
    },
    dispose(){if(abortPending)abortPending();else terminate();},
  };
}
