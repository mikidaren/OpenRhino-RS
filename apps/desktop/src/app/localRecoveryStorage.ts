import {MAX_KERNEL_PROJECT_BYTES} from "./projectSizeProbe";

const DB="tomo3d-local-autosave",STORE="projects",HEADERS="recoveryHeaders",LEGACY="latest";
const KEEP=4; // Match the desktop rolling recovery store, per document.
export type RecoverySource="browser"|"app-cache"|"native";
export type RecoveryHeader=Readonly<{projectId:string;snapshotId:string;savedAt:number;bytes:number;name:string;source:RecoverySource}>;
export type LocalAutosaveRecord=Readonly<{text:string;savedAt:number;assets?:Blob;projectId?:string;name?:string}>;
export type RecoveryInventory={items:RecoveryHeader[];issues:string[]};
export type RecoveryStorage={
  read(candidate?:RecoveryHeader):Promise<LocalAutosaveRecord|undefined>;
  write(record:LocalAutosaveRecord,signal:AbortSignal,current:()=>boolean):Promise<RecoveryHeader|void|false>;
  inventory?():Promise<RecoveryInventory>;
};
export function withinAutosaveLimit(text:string,limit=MAX_KERNEL_PROJECT_BYTES){
  return text.length>0&&text.length<=limit&&new Blob([text]).size<=limit;
}
export function recoveryError(error:unknown){
  if(error&&typeof error==="object"){
    // Chromium can return a DOMException with an empty message on an actual
    // quota/transaction failure. Preserve its real name/code, not a blank UI.
    const e=error as {message?:unknown;name?:unknown;code?:unknown};
    const detail=typeof e.message==="string"?e.message.trim():"";
    const name=typeof e.name==="string"&&e.name!=="Error"?e.name:typeof e.code==="string"?e.code:"";
    if(name||detail)return [name,detail].filter(Boolean).join(": ");
  }
  return typeof error==="string"&&error.trim()?error:"Unknown local recovery storage error.";
}
const validRecord=(value:unknown):value is LocalAutosaveRecord=>{
  const r=value as LocalAutosaveRecord|undefined;
  return !!r&&Number.isSafeInteger(r.savedAt)&&r.savedAt>=0&&typeof r.text==="string"&&withinAutosaveLimit(r.text)&&
    (r.assets===undefined||r.assets instanceof Blob);
};
const validHeader=(value:unknown):value is RecoveryHeader=>{
  const h=value as RecoveryHeader|undefined;
  return !!h&&typeof h.projectId==="string"&&!!h.projectId&&typeof h.snapshotId==="string"&&!!h.snapshotId&&typeof h.name==="string"&&
    Number.isSafeInteger(h.savedAt)&&h.savedAt>=0&&Number.isSafeInteger(h.bytes)&&h.bytes>0&&["browser","app-cache","native"].includes(h.source);
};
const byNewest=(a:RecoveryHeader,b:RecoveryHeader)=>b.savedAt-a.savedAt||b.snapshotId.localeCompare(a.snapshotId);
const bytes=(record:LocalAutosaveRecord)=>new Blob([record.text]).size+(record.assets?.size??0);

function openDatabase():Promise<IDBDatabase>{
  return new Promise((resolve,reject)=>{
    const request=indexedDB.open(DB,2);let blocked=false;
    request.onupgradeneeded=event=>{
      const db=request.result,tx=request.transaction!;
      const records=db.objectStoreNames.contains(STORE)?tx.objectStore(STORE):db.createObjectStore(STORE);
      const headers=db.createObjectStore(HEADERS,{keyPath:"snapshotId"});headers.createIndex("projectId","projectId");
      // Preserve the pre-v2 single recovery record in place; no auto-recover.
      if(event.oldVersion===1){
        const old=records.get(LEGACY);
        old.onsuccess=()=>{if(validRecord(old.result))headers.put({projectId:"legacy",snapshotId:LEGACY,savedAt:old.result.savedAt,
          bytes:bytes(old.result),name:"Previous local autosave",source:"browser"} satisfies RecoveryHeader);};
      }
    };
    request.onblocked=()=>{blocked=true;reject(Error("Local recovery storage is blocked by another app window."));};
    request.onerror=()=>reject(request.error);
    request.onsuccess=()=>{const db=request.result;if(blocked)db.close();else{db.onversionchange=()=>db.close();resolve(db);}};
  });
}
export function createBrowserRecoveryStorage(source:RecoverySource="browser"):RecoveryStorage{
  const inventory=async():Promise<RecoveryInventory>=>{
    const db=await openDatabase();
    try{return await new Promise((resolve,reject)=>{
      const tx=db.transaction(HEADERS),q=tx.objectStore(HEADERS).getAll();
      tx.oncomplete=()=>{
        const items=(q.result as unknown[]).filter(validHeader).sort(byNewest),bad=q.result.length-items.length;
        resolve({items,issues:bad?[`${bad} damaged recovery index entr${bad===1?"y":"ies"}; valid siblings remain available.`]:[]});
      };
      tx.onabort=()=>reject(tx.error??Error("Could not list local recovery snapshots."));
    });}finally{db.close();}
  };
  return {inventory,
    async read(candidate){
      const row=candidate??(await inventory()).items[0];if(!row)return;
      const db=await openDatabase();
      try{return await new Promise((resolve,reject)=>{
        const tx=db.transaction(STORE),q=tx.objectStore(STORE).get(row.snapshotId);
        tx.oncomplete=()=>{
          if(!validRecord(q.result)||bytes(q.result)!==row.bytes||q.result.savedAt!==row.savedAt||
             row.snapshotId!==LEGACY&&q.result.projectId!==row.projectId){reject(Error("Recovery snapshot is damaged, truncated or no longer present."));return;}
          resolve(q.result);
        };tx.onabort=()=>reject(tx.error??Error("Could not read local recovery snapshot."));
      });}finally{db.close();}
    },
    async write(record,signal,current){
      if(!validRecord(record)||!record.projectId)throw Error("Invalid or oversized local recovery snapshot.");
      const row:RecoveryHeader={projectId:record.projectId,snapshotId:crypto.randomUUID(),name:record.name?.trim()||"Untitled",
        savedAt:record.savedAt,bytes:bytes(record),source};
      const db=await openDatabase();
      try{
        if(!current())return false;
        return await new Promise<RecoveryHeader|false>((resolve,reject)=>{
          const tx=db.transaction([STORE,HEADERS],"readwrite"),records=tx.objectStore(STORE),headers=tx.objectStore(HEADERS);
          const list=headers.index("projectId").getAll(row.projectId);let published=false,requestError:DOMException|null=null,writeError:unknown;
          const abort=()=>{try{tx.abort();}catch{/* already settled */}};
          const cleanup=()=>signal.removeEventListener("abort",abort);signal.addEventListener("abort",abort,{once:true});
          tx.oncomplete=()=>{cleanup();resolve(published?row:false);};
          tx.onerror=event=>{
            const error=(event.target as IDBRequest|IDBTransaction|null)?.error;
            if(error&&(!requestError||requestError.name==="AbortError"&&error.name!=="AbortError"))requestError=error;
          };
          tx.onabort=()=>{cleanup();reject(writeError??requestError??tx.error??Error("Local recovery write cancelled or aborted."));};
          list.onsuccess=()=>{
            if(!current()){abort();return;}
            const previous=(list.result as unknown[]).filter(validHeader).sort(byNewest);
            if(previous[0]?.savedAt>record.savedAt)return;
            try{
              records.put(record,row.snapshotId);headers.put(row);published=true;
              for(const old of previous.slice(KEEP-1)){records.delete(old.snapshotId);headers.delete(old.snapshotId);}
            }catch(error){writeError=error;abort();}
          };
        });
      }finally{db.close();}
    }
  };
}

type NativeSnapshot={projectId:string;snapshotId:string;bytes:number};
type NativeScan={candidates:NativeSnapshot[];findings:{code:string;detail:string}[]};
type NativeInvoke=<T>(command:string,args?:Record<string,unknown>)=>Promise<T>;
const defaultInvoke:NativeInvoke=async(command,args)=>(await import("@tauri-apps/api/core")).invoke(command,args);
const NAME_KEY="tomo3d.recovery.native-names.v1";
function readNames():Record<string,string>{try{return JSON.parse(localStorage.getItem(NAME_KEY)??"{}")??{};}catch{return {};}}
function saveName(id:string,name:string){try{localStorage.setItem(NAME_KEY,JSON.stringify({...readNames(),[id]:name}));}catch{/* Name hints are not recovery authority. */}}
function nativeHeader(row:NativeSnapshot,name?:string):RecoveryHeader{
  if(!row||typeof row.projectId!=="string"||!/^[a-f0-9]{32}$/.test(row.snapshotId)||!Number.isSafeInteger(row.bytes)||row.bytes<=0)
    throw Error("Invalid desktop recovery receipt.");
  const savedAt=Number(BigInt("0x"+row.snapshotId)/1_000_000n);
  if(!Number.isSafeInteger(savedAt)||savedAt<0)throw Error("Invalid recovery generation time.");
  return {...row,savedAt,name:name??readNames()[row.projectId]??row.projectId,source:"native"};
}
/** Use the already-registered, app-data-only Rust rolling snapshot interface
 * for JSON-native projects. Complete asset-bearing packages remain atomic in
 * the app's IndexedDB cache until the native binary package bridge is added. */
export function createDesktopRecoveryStorage(invoke:NativeInvoke=defaultInvoke,cache=createBrowserRecoveryStorage("app-cache")):RecoveryStorage{
  let queue=Promise.resolve<unknown>(undefined);
  const inventory=async():Promise<RecoveryInventory>=>{
    const items:RecoveryHeader[]=[],issues:string[]=[];
    try{
      const report=await invoke<NativeScan>("project_recovery_scan");
      for(const row of report.candidates)items.push(nativeHeader(row));
      issues.push(...report.findings.map(row=>row.detail));
    }catch(error){issues.push("Desktop recovery: "+recoveryError(error));}
    try{const local=await cache.inventory?.();if(local){items.push(...local.items);issues.push(...local.issues);}}
    catch(error){issues.push("Application cache: "+recoveryError(error));}
    return {items:items.sort(byNewest),issues};
  };
  return {inventory,
    async read(candidate){
      const row=candidate??(await inventory()).items[0];if(!row)return;
      if(row.source!=="native")return cache.read(row);
      const text=await invoke<string>("project_recovery_read",{projectId:row.projectId,snapshotId:row.snapshotId});
      const record={text,savedAt:row.savedAt,projectId:row.projectId,name:row.name};
      if(!validRecord(record)||bytes(record)!==row.bytes)throw Error("Desktop recovery returned damaged or truncated content.");
      return record;
    },
    async write(record,signal,current){
      if(record.assets)return cache.write(record,signal,current);
      const task=queue.catch(()=>{}).then(async()=>{
        if(signal.aborted||!current())return false as const;
        if(!validRecord(record)||!record.projectId)throw Error("Invalid or oversized desktop recovery snapshot.");
        const result=await invoke<NativeSnapshot>("project_autosave_snapshot",{projectId:record.projectId,documentJson:record.text});
        const row=nativeHeader(result,record.name);
        if(row.projectId!==record.projectId||row.bytes!==bytes(record))throw Error("Desktop recovery receipt does not match the snapshot.");
        saveName(row.projectId,row.name);
        return row;
      });
      queue=task;return task;
    },
  };
}
