import {t,type AppLanguage} from "../i18n";

type Writer={write(data:Blob):Promise<void>;close():Promise<void>;abort():Promise<void>};
export type PickedExportFileV2={name:string;createWritable():Promise<Writer>;getFile():Promise<Blob>};
type NativePicker=(options:{suggestedName:string;excludeAcceptAllOption:boolean;types:{description:string;accept:Record<string,string[]>}[]})=>Promise<PickedExportFileV2>;
export type SaveReceiptV2={ok:true;filename:string;delivery:"savedVerified"|"downloadRequested"}|{ok:false;code:string;message:string};
const failure=(code:string,message:string):SaveReceiptV2=>({ok:false,code,message});
const expired=()=>failure("staleRevision","The exact document changed before the save could be committed.");
const cancelled=()=>failure("saveCancelled","Save cancelled.");

function freshClick<T>(name:string,lang:AppLanguage,pick:()=>Promise<T>):Promise<T|undefined>{
  if(navigator.userActivation?.isActive)return pick();
  // Preparing a large archive can outlive the command's original transient
  // activation. A real new click, not a synthetic click, opens the OS chooser.
  return new Promise((resolve,reject)=>{
    const dialog=document.createElement("dialog"),label=document.createElement("p");
    const save=document.createElement("button"),cancel=document.createElement("button");
    label.textContent=name;save.textContent=t(lang,"topbar.save");cancel.textContent=t(lang,"common.cancel");
    dialog.setAttribute("aria-label",save.textContent+": "+name);
    save.type=cancel.type="button";dialog.append(label,save,cancel);
    const done=()=>{dialog.close();dialog.remove();};
    cancel.onclick=()=>{done();resolve(undefined);};
    dialog.oncancel=e=>{e.preventDefault();done();resolve(undefined);};
    save.onclick=()=>{let result:Promise<T>;try{result=pick();}catch(e){done();reject(e);return;}
      done();result.then(resolve,reject);};
    document.body.append(dialog);
    try{dialog.showModal();save.focus();}catch(e){dialog.remove();reject(e);}
  });
}

/** The native Windows WebView picker grants one user-selected handle, never a
 * pathname from document data. No new Tauri filesystem permission or command. */
export function nativePickerV2(name:string,mime:string,lang:AppLanguage,allowBrowser=false):(()=>Promise<PickedExportFileV2|undefined>)|undefined{
  if(typeof window==="undefined"||(!allowBrowser&&!("__TAURI_INTERNALS__" in window))||!window.isSecureContext)return;
  const pick=(window as Window&{showSaveFilePicker?:NativePicker}).showSaveFilePicker;
  if(typeof pick!=="function")return;
  const suffix=name.slice(name.lastIndexOf(".")).toLowerCase();
  return ()=>freshClick(name,lang,()=>pick.call(window,{suggestedName:name,excludeAcceptAllOption:true,
    types:[{description:suffix.slice(1).toUpperCase(),accept:{[mime]:[suffix]}}]}));
}

export async function saveToPickedExportV2(
  choose:()=>Promise<PickedExportFileV2|undefined>,name:string,mime:string,bytes:Uint8Array,current:()=>boolean,
):Promise<SaveReceiptV2>{
  return saveToPickedBlobV2(choose,name,new Blob([new Uint8Array(bytes)],{type:mime}),current);
}

export async function saveToPickedBlobV2(
  choose:()=>Promise<PickedExportFileV2|undefined>,name:string,blob:Blob,current:()=>boolean,
):Promise<SaveReceiptV2>{
  let file:PickedExportFileV2|undefined;
  try{file=await choose();}catch(e){
    return e instanceof Error&&e.name==="AbortError"?cancelled():failure("pickerUnavailable","The Save As dialog could not be opened.");
  }
  if(!file)return cancelled();
  if(!current())return expired();
  const suffix=name.slice(name.lastIndexOf(".")).toLowerCase();
  if(!file.name.toLowerCase().endsWith(suffix))return failure("invalidExtension","The chosen filename must keep the exact export extension.");
  let writer:Writer|undefined;
  try{
    writer=await file.createWritable();
    if(!current()){await writer.abort();return expired();}
    await writer.write(blob);
    if(!current()){await writer.abort();return expired();}
    await writer.close();
  }catch{
    try{await writer?.abort();}catch{/* The handle may already have closed. */}
    return failure("saveWriteFailed","The selected file could not be written and closed.");
  }
  // close() commits the buffered file; a download request is not such a
  // receipt. Check sizes before reading, then compare small bounded chunks.
  try{
    const saved=await file.getFile();
    if(saved.size!==blob.size)throw Error("size");
    const chunk=256*1024;
    for(let offset=0;offset<blob.size;offset+=chunk){
      const end=Math.min(offset+chunk,blob.size);
      const [actual,expected]=await Promise.all([saved.slice(offset,end).arrayBuffer(),blob.slice(offset,end).arrayBuffer()]).then(rows=>rows.map(row=>new Uint8Array(row)));
      if(actual.length!==end-offset||actual.some((v,i)=>v!==expected[i]))throw Error("bytes");
    }
  }catch{return failure("saveUnverified","The write finished, but the selected file could not be verified.");}
  return {ok:true,delivery:"savedVerified",filename:file.name};
}
