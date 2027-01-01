import {createKernelSessionV2Client} from "./kernelSessionV2";

type WarmTransport={warmup():Promise<void>;dispose():void};

/** A single speculative transport, never a document owner. A normal workspace
 * that mounts first cancels the opportunity; an early one transfers ownership
 * of the same pending/ready warmup rather than launching another worker. */
export function createEarlyKernelWarmupV2<T extends WarmTransport>(make:()=>T){
  let state:"idle"|"started"|"claimed"="idle";
  let pending:T|undefined;
  return {
    start(){
      if(state!=="idle")return;
      state="started";
      let client:T|undefined;
      try{
        client=make();pending=client;
        void client.warmup().catch(()=>{
          if(pending===client&&client){pending=undefined;client.dispose();}
        });
      }catch{
        pending=undefined;client?.dispose();
      }
    },
    take():T|undefined{state="claimed";const client=pending;pending=undefined;return client;},
  };
}

const early=createEarlyKernelWarmupV2(()=>createKernelSessionV2Client({native:false}));
export function startEarlyKernelWarmupV2(){
  if(typeof window==="undefined"||"__TAURI_INTERNALS__" in window||!__PRISM_ARCHIVE_READ__)return;
  early.start();
}
export function takeEarlyKernelWarmupV2(){return early.take();}