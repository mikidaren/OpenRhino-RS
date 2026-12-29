import { useEffect, useLayoutEffect, useRef } from "react";

const DB = "tomo3d-local-autosave";
const STORE = "projects";
const KEY = "latest";
const MAX_BYTES = 16 * 1024 * 1024;

export type LocalAutosaveRecord = Readonly<{text:string;savedAt:number;assets?:Blob}>;
export type LocalAutosaveStamp = Readonly<{session:object;revision:number;kernel?:object;assetEdit?:number;draft?:unknown}>;
type Storage = {
  read(): Promise<LocalAutosaveRecord|undefined>;
  write(record:LocalAutosaveRecord, signal:AbortSignal, current:()=>boolean):Promise<void>;
};

export function withinAutosaveLimit(text:string, limit=MAX_BYTES) {
  return text.length>0 && text.length<=limit && new Blob([text]).size<=limit;
}

function validRecord(value:unknown):value is LocalAutosaveRecord {
  const r=value as Partial<LocalAutosaveRecord>|undefined;
  return typeof r?.savedAt==="number" && Number.isSafeInteger(r.savedAt) && r.savedAt>=0 &&
    typeof r.text==="string" && withinAutosaveLimit(r.text);
}

function openDatabase():Promise<IDBDatabase> {
  return new Promise((resolve,reject)=>{
    const request=indexedDB.open(DB,1);
    let blocked=false;
    request.onupgradeneeded=()=>request.result.createObjectStore(STORE);
    request.onblocked=()=>{blocked=true;reject(Error("Local recovery storage is blocked."));};
    request.onerror=()=>reject(request.error);
    request.onsuccess=()=>{
      const db=request.result;
      if(blocked)db.close();
      else {db.onversionchange=()=>db.close();resolve(db);}
    };
  });
}

const indexedDbStorage:Storage = {
  async read() {
    const db=await openDatabase();
    try {
      return await new Promise<LocalAutosaveRecord|undefined>((resolve,reject)=>{
        const tx=db.transaction(STORE),request=tx.objectStore(STORE).get(KEY);
        tx.oncomplete=()=>resolve(validRecord(request.result)?request.result:undefined);
        tx.onabort=()=>reject(tx.error);
      });
    } finally {db.close();}
  },
  async write(record,signal,current) {
    const db=await openDatabase();
    try {
      if(!current())return;
      await new Promise<void>((resolve,reject)=>{
        const tx=db.transaction(STORE,"readwrite"),store=tx.objectStore(STORE),latest=store.get(KEY);
        const abort=()=>{try{tx.abort();}catch{/* Already committed. */}};
        const cleanup=()=>signal.removeEventListener("abort",abort);
        signal.addEventListener("abort",abort,{once:true});
        tx.oncomplete=()=>{cleanup();resolve();};
        tx.onabort=()=>{cleanup();reject(tx.error);};
        latest.onsuccess=()=>{
          if(!current()){abort();return;}
          // Read and replace in one transaction across browser tabs.
          const savedAt=latest.result?.savedAt;
          if(typeof savedAt!=="number"||!Number.isSafeInteger(savedAt)||savedAt<=record.savedAt)
            store.put(record,KEY);
        };
      });
    } finally {db.close();}
  },
};

type Ports = {
  readStamp():LocalAutosaveStamp;
  resources?():Blob|undefined;
  // Explicit false means the exact owner is temporarily busy without a new revision.
  capture(signal:AbortSignal,current:()=>boolean):Promise<string|false|undefined>;
};
const sameDraft = (a?:unknown,b?:unknown) =>
  Object.is(a,b) || (Array.isArray(a) && Array.isArray(b) && a.length===b.length && a.every((v,i)=>Object.is(v,b[i])));
const same = (a:LocalAutosaveStamp,b:LocalAutosaveStamp) =>
  a.session===b.session && a.revision===b.revision && a.kernel===b.kernel && a.assetEdit===b.assetEdit && sameDraft(a.draft,b.draft);

export function createLocalAutosave({readStamp,capture,resources,storage=indexedDbStorage,delay=750}:Ports&{storage?:Storage;delay?:number}) {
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
    if(next.session!==before.session)return;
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
          else if(text&&withinAutosaveLimit(text)){
            const assets=resources?.();
            await storage.write(assets?{text,savedAt,assets}:{text,savedAt},controller.signal,current);
          }
        } catch {/* Storage and checkpoint failures never interfere with editing. */}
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
    async read(){try{return stopped?undefined:await storage.read();}catch{return undefined;}},
    dispose(){stopped=true;cancel();},
  };
}

export function useLocalAutosave(enabled:boolean,ports:Ports,onAvailable:()=>void) {
  const live=useRef({ports,onAvailable});
  const ref=useRef<ReturnType<typeof createLocalAutosave>>();
  useLayoutEffect(()=>{live.current={ports,onAvailable};});
  useEffect(()=>{
    if(!enabled)return;
    const autosave=ref.current=createLocalAutosave({
      readStamp:()=>live.current.ports.readStamp(),
      resources:()=>live.current.ports.resources?.(),
      capture:(signal,current)=>live.current.ports.capture(signal,current),
    });
    let active=true;
    void autosave.read().then(row=>{if(active&&row)live.current.onAvailable();});
    const onHidden=()=>{if(document.visibilityState==="hidden"){autosave.observe();autosave.flush();}};
    document.addEventListener("visibilitychange",onHidden);
    return ()=>{
      active=false;ref.current=undefined;autosave.dispose();
      document.removeEventListener("visibilitychange",onHidden);
    };
  },[enabled]);
  useEffect(()=>{ref.current?.observe();});
  return ref;
}
