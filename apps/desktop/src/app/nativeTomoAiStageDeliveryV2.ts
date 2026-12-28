import {invoke} from "@tauri-apps/api/core";
import {applyStageDelta,type StageDelta,type StageGhost,type StageKey} from "./nativeTomoAiStageProjectionV2";

type DecodeResult={requestId:number;delta?:StageDelta};
export function createNativeTomoAiStageDelivery(){
  let worker:Worker|undefined,cancel:undefined|(()=>void),last:StageGhost|undefined,serial=0;
  let queue=Promise.resolve<unknown>(undefined);
  async function readStage(key:StageKey,baseSequence:number|null,requestId:number,signal:AbortSignal){
    const bytes=await invoke<ArrayBuffer>("tomoai_desktop_progress_viewport",{id:key.runId,sequence:key.sequence,sha256:key.previewSha256,baseSequence});
    if(signal.aborted||requestId!==serial||!(bytes instanceof ArrayBuffer)||!bytes.byteLength)return;
    const w=worker??=new Worker(new URL("./nativeTomoAiStageV2.worker.ts",import.meta.url),{type:"module"});
    return new Promise<StageGhost|undefined>(resolve=>{
      let done=false;
      const finish=(next?:StageGhost)=>{
        if(done)return;done=true;
        signal.removeEventListener("abort",abort);w.removeEventListener("message",read);w.removeEventListener("error",fail);
        if(cancel===abort)cancel=undefined;
        if(next)last=next;resolve(next);
      };
      function read({data}:MessageEvent<DecodeResult>){
        if(data.requestId!==requestId)return;
        finish(!signal.aborted&&data.delta?applyStageDelta(last,data.delta):undefined);
      }
      function fail(){w.terminate();if(worker===w)worker=undefined;finish();}
      function abort(){finish();}
      cancel=abort;
      signal.addEventListener("abort",abort,{once:true});
      w.addEventListener("message",read);w.addEventListener("error",fail);
      try{w.postMessage({requestId,key,baseSequence,bytes},[bytes]);}catch{fail();}
    });
  }
  return {
    load(key:StageKey,signal:AbortSignal){
      cancel?.();const requestId=++serial;
      // One blocking native projection at a time. A faster next stage or
      // cancel drops any stale continuation before invoking native code.
      const job=queue.then(async()=>{
        if(signal.aborted||requestId!==serial)return;
        const prior=last?.nativeStage;
        const base=prior?.runId===key.runId&&prior.source.documentId===key.source.documentId&&prior.source.revision===key.source.revision?prior.sequence:null;
        if(base===key.sequence&&prior?.previewSha256===key.previewSha256)return last;
        const stage=await readStage(key,base,requestId,signal);
        // A retired Worker or a missed base must never apply a sparse patch
        // to a different stage; retry a full read once, without an edit.
        return stage||base===null||signal.aborted||requestId!==serial?stage:readStage(key,null,requestId,signal);
      });
      queue=job.catch(()=>{});return job;
    },
    retire(){serial++;cancel?.();worker?.terminate();worker=undefined;last=undefined;},
  };
}
