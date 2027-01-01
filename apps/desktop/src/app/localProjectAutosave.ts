import {unpack,validatePackagedResources} from "../tomoAsset/archive";
import {useCallback,useEffect,useRef,useState} from "react";
import {useLocalAutosave,type RecoveryStatus} from "./localAutosave";
import {selectRecoverySnapshot} from "./recoveryPicker";
import {recoveryError} from "./localRecoveryStorage";
import {readOpenFile,type OpenTicket} from "./projectOpen";
import type {ApplyProject} from "./projectIngress";
import type {FileNotice} from "./projectPersistence";
import type {DocumentStore} from "./documentStore";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {Tomo3DProjectState} from "../core/projectIO";

type Store=Pick<DocumentStore<unknown>,"session"|"revision"|"getSnapshot"|"getKernelReadProjection"|"getKernelReadProjectionV2">;
export function useLocalProjectAutosave({
  assets,enabled,desktop,chinese,pencilStarted,store,exactV2,readProject,readName,busy,rustProjectLocked,hasProjectWork,beginOpen,applyTomo3DProject,log,draftStamp,
}:{
  assets?:import("../tomoAsset/workspace").Workspace;
  enabled:boolean;desktop:boolean;chinese:boolean;pencilStarted:boolean;store:Store;
  exactV2:Pick<ReturnType<typeof createExactAppSessionV2>,"active"|"locked"|"autosaveCheckpoint">;
  readProject:(snapshot:ReturnType<Store["getSnapshot"]>)=>Tomo3DProjectState;
  readName:()=>string;busy:()=>boolean;
  rustProjectLocked:()=>boolean;hasProjectWork:()=>boolean;
  beginOpen:()=>OpenTicket;applyTomo3DProject:ApplyProject;log:FileNotice;
  draftStamp?:()=>unknown;
}){
  const [status,setStatus]=useState<RecoveryStatus>({kind:"idle"}),reportedFailure=useRef<string>();
  const localDraft=useLocalAutosave(enabled,{
    resources:()=>assets?.resources(""),
    onStatus:next=>{
      setStatus(previous=>next.kind==="idle"||next.kind==="saved"?next:{...previous,...next,message:next.message});
      if(next.kind==="failed"&&next.message&&reportedFailure.current!==next.message){reportedFailure.current=next.message;log("error","Autosave: "+next.message);}
      else if(next.kind==="saved"||next.kind==="idle")reportedFailure.current=undefined;
    },
    readStamp:()=>{
      const kernel=store.getKernelReadProjectionV2()??store.getKernelReadProjection(),draft=draftStamp?.();
      return {assetEdit:assets?.editNumber,session:store.session,revision:store.revision,kernel,projectId:kernel?.documentId,name:readName(),draft:[busy(),...(Array.isArray(draft)?draft:[draft])]};
    },
    async capture(signal,current){
      if(!hasProjectWork())return;
      if(busy())return false;
      const read=()=>readProject(store.getSnapshot());
      // Revision zero can already own persistent host metadata (lights,
      // annotations). Never serialize such a document through a legacy codec.
      if(exactV2.active()){
        const text=await exactV2.autosaveCheckpoint(read,current,signal);
        if(text===undefined&&current())throw Error("Native recovery checkpoint is unavailable. Manual Save remains available.");
        return text;
      }
      if(rustProjectLocked())throw Error("This legacy native document requires manual Save.");
      const snapshot=store.getSnapshot();
      const codec=snapshot.sketchRectangleOwners.length
        ?await import("../core/sketchRectangleProject"):await import("../core/projectIO");
      if(!current()||rustProjectLocked())return;
      return "serializeSketchRectangleProject" in codec
        ?codec.serializeSketchRectangleProject(read(),snapshot.sketchRectangleOwners)
        :codec.serializeTomo3DProjectStrict(read());
    },
  },inventory=>{
    if(!hasProjectWork()&&inventory.items.length)log("info",chinese?"发现本地恢复快照，点击自动保存状态或输入 RestoreAutosave 选择工程。":
      "Local recovery snapshots are available. Click Autosave or type RestoreAutosave to choose a project.");
    if(inventory.issues.length)log("info",inventory.issues.join("; "));
  },desktop);
  // Do not compete with a user actively drawing; defer a queued capture, not
  // the currently visible exact state. Leaving a command is part of the stamp.
  useEffect(()=>{
    if(!enabled)return;
    const defer=()=>localDraft.current?.defer();
    if(pencilStarted)defer();
    window.addEventListener("pointerdown",defer,true);window.addEventListener("keydown",defer,true);
    return()=>{window.removeEventListener("pointerdown",defer,true);window.removeEventListener("keydown",defer,true);};
  },[enabled,localDraft,pencilStarted]);
  useEffect(()=>assets?.subscribe(()=>localDraft.current?.observe()),[assets,localDraft]);
  const restore=useCallback(async()=>{
    const msg=(zh:string,en:string)=>chinese?zh:en;
    if(!enabled){log("info",msg("本地工程恢复不可用。","Local recovery is unavailable."));return;}
    const ticket=beginOpen(),inventory=await localDraft.current?.inventory();
    if(!ticket.unchanged())return;
    if(!inventory?.items.length){
      log(inventory?.issues.length?"error":"info",inventory?.issues.join("; ")||msg("未找到本地恢复快照。","No local recovery snapshot was found."));return;
    }
    const selected=await selectRecoverySnapshot(inventory,chinese,ticket.current);
    if(!selected||!ticket.unchanged())return;
    const row=await localDraft.current?.read(selected);
    if(!ticket.unchanged())return;
    if(!row){log("error",msg("无法读取选定快照，可选择之前的快照。","The selected snapshot could not be read. Try an earlier snapshot."));return;}
    const name="Local recovery.tomo3d.json";
    try{
      const {decodeKernelSessionProjectV2}=await import("./kernelSessionProjectHostV2");
      const resources=row.assets?await unpack(row.assets):undefined;
      if(resources)await validatePackagedResources(resources.assets,ticket.unchanged);
      if(!ticket.unchanged())return;
      const installAssets=resources?()=>assets?.restore(resources.assets):undefined;
      const decoded=decodeKernelSessionProjectV2(row.text);
      let applied=false;
      if(decoded.kind==="session"){
        applied=await applyTomo3DProject(ticket,{kind:"legacy",project:decoded.archive.projectMetadata},name,false,decoded,undefined,installAssets);
      }else if(decoded.kind==="legacy"){
        const result=await readOpenFile(ticket,{name,text:async()=>row.text});
        if(!ticket.unchanged())return;
        if(result.kind==="project")applied=await applyTomo3DProject(ticket,result.payload,name,false,undefined,undefined,installAssets);
      }
      if(!ticket.current())return;
      if(applied)log("result",msg("已恢复本地工程。","Local recovery restored."));
      else log("info",msg("未恢复选定快照；当前工程保留。","The snapshot was not applied. The current project was kept."));
    }catch(error){
      if(ticket.current())log("error",msg("无法验证恢复快照：","Could not validate the recovery snapshot: ")+recoveryError(error));
    }
  },[applyTomo3DProject,assets,beginOpen,enabled,chinese,localDraft,log]);
  return {restore,status};
}
