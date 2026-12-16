import type {PackedCadReply,PackedCadRequest} from "./packedCadWorkerCore";

export interface PackedCadTransport {
  request(input:PackedCadRequest,signal:AbortSignal):Promise<PackedCadReply>;
  dispose():void;
}
/** User opt-in host calls this, never allocated by normal App startup. */
export function createPackedCadBrowserTransport():PackedCadTransport {
  let worker:Worker|null=null;
  let busy=false;
  let close:(()=>void)|null=null;
  function terminate(){worker?.terminate();worker=null;}
  return {
    request(input,signal){
      if(signal.aborted||busy)return Promise.reject(new Error("Packed CAD worker unavailable"));
      if(!worker)worker=new Worker(new URL("./packedCadIndex.worker.ts",import.meta.url),{type:"module"});
      const target=worker;
      busy=true;
      return new Promise((resolve,reject)=>{
        let settled=false;
        const cleanup=()=>{
          if(settled)return false;
          settled=true;
          target.removeEventListener("message",message);
          target.removeEventListener("error",fail);
          signal.removeEventListener("abort",fail);
          close=null;busy=false;
          return true;
        };
        // A callback already captured by an event adapter must never clear
        // the queue or terminate the replacement worker after cancellation.
        const fail=()=>{if(cleanup()){terminate();reject(new Error("Packed CAD worker aborted or failed"));}};
        const message=(e:MessageEvent<PackedCadReply>)=>{if(cleanup())resolve(e.data);};
        close=fail;
        signal.addEventListener("abort",fail,{once:true});
        target.addEventListener("message",message);
        target.addEventListener("error",fail);
        try{target.postMessage(input,[input.coords.buffer as ArrayBuffer]);}catch{fail();}
      });
    },
    dispose(){if(close)close();else terminate();},
  };
}
