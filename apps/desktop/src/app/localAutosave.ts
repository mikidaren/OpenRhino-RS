import { useEffect, useLayoutEffect, useRef } from "react";

import {createBrowserRecoveryStorage,createDesktopRecoveryStorage,withinAutosaveLimit,recoveryError,
  type LocalAutosaveRecord,type RecoveryHeader,type RecoveryInventory,type RecoveryStorage} from "./localRecoveryStorage";
export {withinAutosaveLimit,type LocalAutosaveRecord};
export type LocalAutosaveStamp=Readonly<{session:object;revision:number;kernel?:object;assetEdit?:number;draft?:unknown;projectId?:string;name?:string}>;
export type RecoveryStatus=Readonly<{kind:"idle"|"pending"|"saved"|"failed";savedAt?:number;source?:RecoveryHeader["source"];message?:string}>;
const sessionIds=new WeakMap<object,string>();
function sessionId(stamp:LocalAutosaveStamp){
  if(stamp.projectId)return stamp.projectId;
  let id=sessionIds.get(stamp.session);if(!id){id=crypto.randomUUID();sessionIds.set(stamp.session,id);}return id;
}
type Ports = {
  readStamp():LocalAutosaveStamp;
  resources?():Blob|undefined;
  onStatus?(status:RecoveryStatus):void;
  // Explicit false means the exact owner is temporarily busy without a new revision.
  capture(signal:AbortSignal,current:()=>boolean):Promise<string|false|undefined>;
};
const sameDraft = (a?:unknown,b?:unknown) =>
  Object.is(a,b) || (Array.isArray(a) && Array.isArray(b) && a.length===b.length && a.every((v,i)=>Object.is(v,b[i])));
const same = (a:LocalAutosaveStamp,b:LocalAutosaveStamp) =>
  a.session===b.session && a.revision===b.revision && a.kernel===b.kernel && a.assetEdit===b.assetEdit && a.projectId===b.projectId && a.name===b.name && sameDraft(a.draft,b.draft);

export function createLocalAutosave({readStamp,capture,resources,onStatus,storage=createBrowserRecoveryStorage(),delay=1200}:Ports&{storage?:RecoveryStorage;delay?:number}) {
  let seen=readStamp(),stopped=false;
  let signal:AbortController|undefined;
  let timer:ReturnType<typeof setTimeout>|undefined;
  let queued:(()=>void)|undefined;
  function cancel() {
    clearTimeout(timer);
    timer=undefined;queued=undefined;
    signal?.abort();
  }
  function flush() {
    clearTimeout(timer);
    timer=undefined;
    const run=queued;queued=undefined;run?.();
  }
  function observe() {
    if(stopped)return;
    const next=readStamp(),before=seen;
    if(same(next,before))return;
    seen=next;cancel();
    // New, Open and explicit Recover are not edits to autosave.
    if(next.session!==before.session){onStatus?.({kind:"idle"});return;}
    onStatus?.({kind:"pending"});
    const controller=signal=new AbortController(),savedAt=Date.now();
    const current=()=>!controller.signal.aborted&&same(readStamp(),next);
    let retries=3;
    const attempt=()=>{
      if(!current())return;
      void (async()=>{
        try {
          const text=await capture(controller.signal,current);
          if(!current())return;
          if(text===false&&retries>0){retries--;queued=attempt;timer=setTimeout(flush,delay);}
          else if(text===false){onStatus?.({kind:"failed",message:"The document is still busy; recovery will retry after the next edit or command completes."});}
          else if(text){
            if(!withinAutosaveLimit(text))throw Error("The project exceeds the native project envelope capacity (256 MiB).");
            const assets=resources?.(),record={text,savedAt,projectId:sessionId(next),name:next.name,...(assets?{assets}:{})};
            const row=await storage.write(record,controller.signal,current);
            if(current()&&row!==false)onStatus?.({kind:"saved",savedAt:row?.savedAt??Date.now(),source:row?.source});
          }else onStatus?.({kind:"idle"});
        }catch(error){if(current())onStatus?.({kind:"failed",message:recoveryError(error)});}

      })();
    };
    queued=attempt;timer=setTimeout(flush,delay);
  }
  function defer(){
    if(!queued)return;
    clearTimeout(timer);
    timer=setTimeout(flush,delay);
  }
  return {observe,flush,defer,
    async inventory():Promise<RecoveryInventory>{
      try{return stopped?{items:[],issues:[]}:await (storage.inventory?.()??Promise.resolve({items:[],issues:[]}));}
      catch(error){return {items:[],issues:[recoveryError(error)]};}
    },
    async read(candidate?:RecoveryHeader){
      try{return stopped?undefined:await storage.read(candidate);}
      catch(error){onStatus?.({kind:"failed",message:recoveryError(error)});return undefined;}
    },
    dispose(){stopped=true;cancel();},
  };
}

export function useLocalAutosave(enabled:boolean,ports:Ports,onAvailable:(inventory:RecoveryInventory)=>void,desktop=false) {
  const live=useRef({ports,onAvailable});
  const ref=useRef<ReturnType<typeof createLocalAutosave>>();
  useLayoutEffect(()=>{live.current={ports,onAvailable};});
  useEffect(()=>{
    if(!enabled)return;
    const autosave=ref.current=createLocalAutosave({
      readStamp:()=>live.current.ports.readStamp(),
      resources:()=>live.current.ports.resources?.(),
      capture:(signal,current)=>live.current.ports.capture(signal,current),
      onStatus:status=>live.current.ports.onStatus?.(status),storage:desktop?createDesktopRecoveryStorage():createBrowserRecoveryStorage(),
    });
    let active=true;
    void autosave.inventory().then(inventory=>{if(active&&(inventory.items.length||inventory.issues.length))live.current.onAvailable(inventory);});
    const onHidden=()=>{if(document.visibilityState==="hidden"){autosave.observe();autosave.flush();}};
    document.addEventListener("visibilitychange",onHidden);
    return ()=>{
      active=false;ref.current=undefined;autosave.dispose();
      document.removeEventListener("visibilitychange",onHidden);
    };
  },[enabled,desktop]);
  useEffect(()=>{ref.current?.observe();});
  return ref;
}
