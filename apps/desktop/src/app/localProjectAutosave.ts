import {unpack} from "../tomoAsset/archive";
import { useCallback,useEffect } from "react";
import { useLocalAutosave } from "./localAutosave";
import { readOpenFile, type OpenTicket } from "./projectOpen";
import type { ApplyProject } from "./projectIngress";
import type { FileNotice } from "./projectPersistence";
import type { DocumentStore } from "./documentStore";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { Tomo3DProjectState } from "../core/projectIO";

type Store=Pick<DocumentStore<unknown>,"session"|"revision"|"getSnapshot"|"getKernelReadProjection"|"getKernelReadProjectionV2">;

export function useLocalProjectAutosave({
  assets,enabled,chinese,pencilStarted,store,exactV2,readProject,rustProjectLocked,hasProjectWork,beginOpen,applyTomo3DProject,log,draftStamp,
}:{
  assets?:import("../tomoAsset/workspace").Workspace;
  enabled:boolean;chinese:boolean;pencilStarted:boolean;store:Store;
  exactV2:Pick<ReturnType<typeof createExactAppSessionV2>,"locked"|"autosaveCheckpoint">;
  readProject:(snapshot:ReturnType<Store["getSnapshot"]>)=>Tomo3DProjectState;
  rustProjectLocked:()=>boolean;hasProjectWork:()=>boolean;
  beginOpen:()=>OpenTicket;applyTomo3DProject:ApplyProject;log:FileNotice;
  draftStamp?:()=>unknown;
}) {
  const localDraft = useLocalAutosave(enabled,{
    resources:()=>assets?.resources(""),
    readStamp:()=>{
      const kernel=store.getKernelReadProjectionV2()??store.getKernelReadProjection();
      return {assetEdit:assets?.editNumber,session:store.session,revision:store.revision,kernel:kernel?.revision ? kernel : undefined,draft:draftStamp?.()};
    },
    async capture(signal,current) {
      if(!hasProjectWork())return;
      const read=()=>readProject(store.getSnapshot());
      if(exactV2.locked())return exactV2.autosaveCheckpoint(read,current,signal);
      // Old live v1 Rust files retain manual Save; never erase their native
      // history by sending them through the ordinary geometry codec.
      if(rustProjectLocked())return;
      const snapshot=store.getSnapshot();
      const codec=snapshot.sketchRectangleOwners.length
        ? await import("../core/sketchRectangleProject") : await import("../core/projectIO");
      if(!current()||rustProjectLocked())return;
      return "serializeSketchRectangleProject" in codec
        ? codec.serializeSketchRectangleProject(read(),snapshot.sketchRectangleOwners)
        : codec.serializeTomo3DProjectStrict(read());
    },
  },()=>{
    if(!hasProjectWork())log("info",chinese
      ?"有本机恢复副本。输入 RestoreAutosave 恢复最近的自动保存。"
      :"Type RestoreAutosave to recover the last local snapshot.");
  });
  // Anchors and pen-down events do not change the document revision.
  // Keep a queued snapshot behind the current gesture, including the
  // interval between pointer down and release on a busy viewport.
  useEffect(()=>{
    if(!pencilStarted)return;
    const defer=()=>localDraft.current?.defer();
    defer();
    window.addEventListener("pointerdown",defer,true);
    window.addEventListener("keydown",defer,true);
    return ()=>{
      window.removeEventListener("pointerdown",defer,true);
      window.removeEventListener("keydown",defer,true);
    };
  },[localDraft,pencilStarted]);
  useEffect(()=>assets?.subscribe(()=>localDraft.current?.observe()),[assets,localDraft]);
  return useCallback(async ()=>{
    const msg=(zh:string,en:string)=>chinese?zh:en;
    const kept=()=>log("info",msg("RestoreAutosave：请使用新的空白窗口，当前工程未修改。",
      "RestoreAutosave: use a new blank window. The current project was not changed."));
    if(!enabled){log("info",msg("RestoreAutosave 仅用于浏览器。","RestoreAutosave is available in the browser."));return;}
    if(hasProjectWork())return kept();
    const opening=beginOpen();
    const ticket={current:opening.current,unchanged:()=>opening.unchanged()&&!hasProjectWork()};
    const row=await localDraft.current?.read();
    if(!ticket.unchanged())return kept();
    if(!row){log("info",msg("RestoreAutosave：未找到本机恢复副本。","RestoreAutosave: no local recovery snapshot was found."));return;}
    const name="Local autosave.tomo3d.json";
    try {
      const {decodeKernelSessionProjectV2}=await import("./kernelSessionProjectHostV2");
      if(!ticket.unchanged())return kept();
      const resources=row.assets?await unpack(row.assets):undefined;
      if(!ticket.unchanged())return kept();
      const decoded=decodeKernelSessionProjectV2(row.text);
      let applied=false;
      if(decoded.kind==="session") {
        applied=await applyTomo3DProject(ticket,{kind:"legacy",project:decoded.archive.projectMetadata},name,false,row.text);
      } else if(decoded.kind==="legacy") {
        const result=await readOpenFile(ticket,{name,text:async()=>row.text});
        if(!ticket.unchanged())return kept();
        if(result.kind==="project")applied=await applyTomo3DProject(ticket,result.payload,name);
      }
      if(!opening.current())return;
      if(applied)assets?.restore(resources?.assets);
      if(applied)log("result",msg("RestoreAutosave：已恢复本机自动保存。","RestoreAutosave: local recovery restored."));
      else log("error",msg("RestoreAutosave：未能恢复，当前工程保持不变。",
        "RestoreAutosave: recovery was not applied. The current project was kept."));
    } catch {
      if(opening.current())log("error",msg("RestoreAutosave：无法读取恢复副本。","RestoreAutosave: could not read the recovery snapshot."));
    }
  },[applyTomo3DProject,assets,beginOpen,hasProjectWork,enabled,chinese,localDraft,log]);
}
