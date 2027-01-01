import type {AppLanguage} from "../i18n";
import {downloadProject,type FileNotice,type ReplacementSaveDelivery} from "./projectPersistence";
import {nativePickerV2,saveToPickedBlobV2} from "./saveExactExchangeV2";

/** A real modal, independent of the current document's edit/selection state.
 * A newer intent dismisses it and cannot accidentally authorize an old open. */
function choose<T extends string>(title:string,description:string,actions:readonly [T,string][],cancel:T,intent:()=>boolean):Promise<T>{
  if(!intent())return Promise.resolve(cancel);
  return new Promise(resolve=>{
    const dialog=document.createElement("dialog"),heading=document.createElement("h3"),message=document.createElement("p"),buttons=document.createElement("div");
    heading.textContent=title;message.textContent=description;dialog.setAttribute("aria-label",title);
    dialog.style.cssText="max-width:min(90vw,480px);padding:20px;border:1px solid #7e8794;border-radius:9px;background:#f4f5f7;color:#17202a;font:14px system-ui";
    heading.style.margin="0";buttons.style.cssText="display:flex;justify-content:flex-end;gap:8px;flex-wrap:wrap";
    dialog.append(heading,message,buttons);
    let settled=false,timer:ReturnType<typeof setInterval>|undefined;
    const finish=(value:T)=>{
      if(settled)return;settled=true;clearInterval(timer);
      if(dialog.open)dialog.close();dialog.remove();resolve(value);
    };
    let cancelButton:HTMLButtonElement|undefined;
    for(const [value,label] of actions){
      const button=document.createElement("button");button.type="button";button.textContent=label;
      button.style.cssText="padding:7px 13px;border:1px solid #8794a3;border-radius:5px;background:#fff;color:#17202a;cursor:pointer";
      button.onclick=()=>finish(intent()?value:cancel);buttons.append(button);
      if(value===cancel)cancelButton=button;
    }
    dialog.oncancel=e=>{e.preventDefault();finish(cancel);};
    dialog.onclose=()=>finish(cancel);
    dialog.addEventListener("keydown",e=>e.stopPropagation());
    document.body.append(dialog);
    try{dialog.showModal();cancelButton?.focus();}catch{finish(cancel);return;}
    timer=setInterval(()=>{if(!intent())finish(cancel);},200);
  });
}
type Deliver=(text:string,name:string)=>Promise<ReplacementSaveDelivery|false>;
type Params={lang:AppLanguage;current:()=>boolean;intent:()=>boolean;save:(deliver:Deliver)=>Promise<boolean>;blob:(text:string)=>Blob;log:FileNotice};
/** Save is completed before adoption. A browser download is not evidence of a
 * committed file; where there is no picker, require explicit acknowledgement
 * after the user verifies the download. Cancel never discards the live model. */
export async function approvePortableProjectReplacement({lang,current,intent,save,blob,log}:Params){
  const zh=lang==="zh-CN";
  const choice=await choose(zh?"替换当前工程":"Replace current project",
    zh?"新工程已完成验证。请保存或放弃当前工程再打开，取消则保持当前工程。":"The incoming project is validated. Save or discard the current project before opening it, or cancel to keep working.",
    [["save",zh?"保存并打开":"Save and open"],["discard",zh?"放弃并打开":"Discard and open"],["cancel",zh?"取消":"Cancel"]] as const,"cancel",intent);
  if(!current()||choice==="cancel")return false;
  if(choice==="discard")return true;
  const saved=await save(async(text,name)=>{
    if(!current())return false;
    const content=blob(text),mime=name.endsWith(".tomo3d")?"application/octet-stream":"application/json";
    const picker=nativePickerV2(name,mime,lang,true);
    if(picker){
      const receipt=await saveToPickedBlobV2(picker,name,content,current);
      if(!receipt.ok){log("error",receipt.message);return false;}
      return current()?{kind:"savedVerified",filename:receipt.filename}:false;
    }
    downloadProject(content,name);
    log("info",zh?"已请求下载，请确认文件已保存后再继续。":"Download requested; confirm the file has been saved before continuing.");
    const result=await choose(zh?"确认已下载工程":"Confirm project download",
      zh?"请检查下载是否成功。确认文件已保存后继续打开；取消会保留当前工程。":"Check that the download completed. Continue only after the file is saved, or cancel to keep the current project.",
      [["continue",zh?"文件已保存，继续打开":"File saved, continue"],["cancel",zh?"取消":"Cancel"]] as const,"cancel",intent);
    return result==="continue"&&current()?{kind:"downloadConfirmed",filename:name}:false;
  });
  return saved&&current();
}
