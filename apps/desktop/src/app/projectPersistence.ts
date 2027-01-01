import type {KernelSessionProjectSourceV2} from "./kernelSessionProjectHostV2";
import {exactProjectInventoryV2} from "./exactProjectInventoryV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type { Tomo3DProjectState, Tomo3DProjectFile } from "../core/projectIO";
import type { ReferenceImage } from "../core/referenceImage";
import type { DocSnapshot } from "./types";
import type { DefaultKernelCommand } from "./defaultKernelRead";
import type { DocumentStore } from "./documentStore";
import type { ColdKernelOpenV2 } from "./kernelSessionProjectHostV2";
import type { OpenTicket } from "./projectOpen";
import type { ApplyProject, ConfirmedExactNewV2 } from "./projectIngress";
import { blockMemberIndex } from "../core/projectRelations";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import { cplaneForReference } from "./appHelpers";
import { retireColdKernel, type ColdKernelOpen } from "./coldKernelOpen";

export type FileNotice = (kind:"info"|"result"|"error",text:string)=>void;
type Snapshot = ReturnType<DocumentStore<unknown>["getSnapshot"]>;
type ReadProject = (snapshot:Snapshot,name:string)=>Tomo3DProjectState;
export type ReplacementSaveDelivery={kind:"savedVerified"|"downloadConfirmed";filename:string};
type SavePort = {
  store:Pick<DocumentStore<unknown>,"session"|"revision"|"getSnapshot"|"getKernelReadProjection"|"getKernelReadProjectionV2">;
  refuseSaveDuringExplicitEdit:()=>boolean; readCurrentSaveProject:ReadProject;
  getName:(requested?:string)=>string; didDownload:(projectName:string,filename:string,inventory?:string,delivery?:ReplacementSaveDelivery["kind"])=>void;
  activeV2:()=>boolean; checkpointV2:(read:()=>Tomo3DProjectState)=>Promise<string>;
  rustProjectLocked:()=>boolean; legacyKernel:()=>DefaultKernelCommand|null;
  interactive:()=>boolean; chinese:()=>boolean; log:FileNotice;
  packaged?:()=>boolean;
  download:(text:string,filename:string)=>void;
};

export function downloadProject(text:string|Blob,filename:string) {
          const blob = text instanceof Blob?text:new Blob([text], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const anchor = document.createElement("a");
          anchor.href = url;
          anchor.download = filename;
          document.body.appendChild(anchor);
          anchor.click();
          anchor.remove();
          URL.revokeObjectURL(url);
}
export function createProjectSave({
  store,refuseSaveDuringExplicitEdit,readCurrentSaveProject,getName,didDownload,activeV2,
  checkpointV2,rustProjectLocked,legacyKernel,interactive,chinese,log,download,packaged,
}:SavePort) {
  return async function saveTomo3DProject(asName?:string,deliver?: (text:string,filename:string)=>Promise<ReplacementSaveDelivery|false>):Promise<boolean> {
      if (refuseSaveDuringExplicitEdit()) return false;
      const session = store.session;
      try {
        const { serializeTomo3DProjectStrict, tomo3DProjectFileName } =
          await import("../core/projectIO");
        const rectangleCodec=store.session===session && store.getSnapshot().sketchRectangleOwners.length
          ? await import("../core/sketchRectangleProject") : undefined;
        if (store.session !== session) {
          log("info", chinese()
            ? "保存：工程已切换。请在当前工程重新执行保存。"
            : "Save: the project changed. Save again from the current project.");
          return false;
        }
        if (refuseSaveDuringExplicitEdit()) return false;
        const projectName = getName(asName);
        const snapshot=store.getSnapshot();
        const project = readCurrentSaveProject(snapshot, projectName);
        if (snapshot.sketchRectangleOwners.length && !rectangleCodec)
          throw Error("Rectangle ownership changed during Save. Try Save again.");
        let text:string,inventory:string|undefined;
        if(activeV2()){
          const pinned=store.getKernelReadProjectionV2();
          text=await checkpointV2(()=>readCurrentSaveProject(store.getSnapshot(),projectName));
          inventory=exactProjectInventoryV2(pinned===store.getKernelReadProjectionV2()?pinned:undefined,chinese());
        } else if(rustProjectLocked()){
          const kernel=legacyKernel(),view=store.getKernelReadProjection(),revision=store.revision;
          if(!kernel?.checkpoint||!view)throw Error("Rust checkpoint is unavailable.");
          const current=()=>session===store.session&&revision===store.revision&&kernel===legacyKernel()&&
            view===store.getKernelReadProjection()&&kernel.ready()&&!interactive();
          const {prepareKernelSessionDownload}=await import("./kernelSessionProjectHost");
          if(!current()||refuseSaveDuringExplicitEdit())throw Error("Rust project changed before the checkpoint.");
          const prepared=await prepareKernelSessionDownload(kernel.checkpoint,
            ()=>readCurrentSaveProject(store.getSnapshot(),projectName),current);
          if(!prepared.current())throw Error("Rust project changed before the download.");
          text=prepared.text;
        } else text=snapshot.sketchRectangleOwners.length
          ? rectangleCodec!.serializeSketchRectangleProject(project,snapshot.sketchRectangleOwners)
          : serializeTomo3DProjectStrict(project);
        if (store.session !== session) {
          log("info", chinese()
            ? "保存：工程已切换。请在当前工程重新执行保存。"
            : "Save: the project changed. Save again from the current project.");
          return false;
        }
        const base = tomo3DProjectFileName(projectName);
        const filename = packaged?.()?base.replace(/\.tomo(?:3d\.json)?$/i,".tomo3d"):base;
        let delivered:ReplacementSaveDelivery|undefined;
        try {
          if(deliver){
            const result=await deliver(text,filename);
            if(!result||store.session!==session)return false;
            delivered=result;
          }else download(text,filename);
        } catch {
          log("error", `Save: browser download failed for ${filename}.`);
          return false;
        }
        if(delivered)didDownload(projectName,delivered.filename,inventory,delivered.kind);
        else if(inventory===undefined)didDownload(projectName,filename);
        else didDownload(projectName,filename,inventory);
        return true;
      } catch (e) {
        log("error", `Save: ${e instanceof Error ? e.message : String(e)}`);
        return false;
      }
  };
}

/** A refused New must not leave a visible, still-owned picker inert. When
 * the last point has already been accepted, there is no picker to return to:
 * invalidate the queued completion rather than writing after the refusal. */
export function approveStandaloneNewV2(
  refused:()=>boolean, hasWork:()=>boolean, confirmDiscard:()=>boolean,
  hasPicker:()=>boolean, cancelQueued:()=>void,
) {
  if (refused()) {
    if (!hasPicker()) cancelQueued();
    return false;
  }
  return !hasWork() || confirmDiscard();
}

type OpenPort = {
  store:Pick<DocumentStore<unknown>,"getSnapshot"|"getKernelReadProjection"|"hasHistory"|"canReplaceWithSketchRectangles">;
  legacyKernel:()=>DefaultKernelCommand|null; interactive:()=>boolean;
  currentProjectName:()=>string; readCurrentSaveProject:ReadProject;
  rustProjectLocked:()=>boolean; refuseRustReplacement:()=>boolean; hasProjectWork:()=>boolean;
  blankLayoutSheet:DocSnapshot["layoutSheet"];
  confirm:(message:string)=>boolean; lang:string; log:FileNotice; setStatus:(status:string)=>void;
  publish:(patch:Partial<DocSnapshot>,cold?:{opened:ColdKernelOpen|ColdKernelOpenV2;current:()=>boolean;managedPrior?:KernelReadProjectionV2},confirmedNew?:ConfirmedExactNewV2)=>boolean;
  adoptV2:(raw:KernelSessionProjectSourceV2,current:()=>boolean,publish:(candidate:ColdKernelOpenV2)=>boolean,
    approve?:()=>Promise<boolean>)=>Promise<boolean>;
  captureExactPrior?:()=>{view:KernelReadProjectionV2|undefined;ready:()=>boolean};
  approveFileReplacement?:(current:()=>boolean,ticket:OpenTicket)=>Promise<boolean>;
  setPendingCold:(opened:ColdKernelOpen|undefined)=>void;
  resetBeforeLegacyPublish:(p:Tomo3DProjectFile)=>void;
  afterPublish:(p:Tomo3DProjectFile,ctx:{ticket:OpenTicket;creating:boolean;example:boolean;sourceName?:string;focusImage?:ReferenceImage;standaloneBlueprint?:boolean})=>
    Promise<{ready:boolean;superseded?:boolean;visibilityOnOpen:string|null;previewDeferred?:boolean}>;
};
export function createProjectReplace({
  store,legacyKernel,interactive,currentProjectName,readCurrentSaveProject,rustProjectLocked,
  refuseRustReplacement,hasProjectWork,blankLayoutSheet,confirm,lang,log,setStatus,publish,adoptV2,
  setPendingCold,resetBeforeLegacyPublish,afterPublish,captureExactPrior,approveFileReplacement,
}:OpenPort) {
  const confirmDiscard=()=>confirm(lang==="zh-CN"
    ?"替换当前工程？任何未保存的修改都会丢失。":"Replace the current project? Any unsaved changes will be lost.");
  // A portable archive and a managed slot use the same detached exact install
  // and prior-view CAS. No path clears the existing document to make room.
  type Stage=(current:()=>boolean,install:(candidate:ColdKernelOpenV2)=>boolean,approve?:()=>Promise<boolean>)=>Promise<boolean>;
  async function fromExactStage(ticket:OpenTicket,prior:KernelReadProjectionV2|undefined,ready:()=>boolean,
      stage:Stage,approve?: (current:()=>boolean)=>Promise<boolean>) {
    const current=()=>ticket.unchanged()&&ready()&&!interactive()&&(!!prior||!hasProjectWork()&&!rustProjectLocked());
    if(!current())return;
    let restored:ColdKernelOpenV2|undefined;
    const installed=await stage(current,c=>{
      if(!current()||!c.current()||(!approve&&hasProjectWork()&&!confirmDiscard())||!current()||!c.current())return false;
      const p=c.projectMetadata;
      const patch:Partial<DocSnapshot>={exactRegistry:null,sceneMeshes:[],sceneCurves:[],graph:p.blueprint,
        modelUnits:p.options?.units??DEFAULT_RHINO_OPTIONS.units,cplane:p.cplane??WORLD_TOP_CPLANE,
        layoutSheet:p.layoutSheet??blankLayoutSheet,commentGroups:p.commentGroups??[],annotations:p.annotations??[],sceneLights:p.lights??[],
        referenceImages:p.referenceImages??[],layers:p.layers,activeLayer:p.activeLayer,selectedMeshIds:[],selectedCurveIds:[]};
      if(!publish(patch,{opened:c,current,managedPrior:prior}))return false;
      restored=c;return true;
    },approve?async()=>current()&&(!hasProjectWork()||await approve(current))&&current():undefined);
    return installed?restored:undefined;
  }
  async function fromLibrary(ticket:OpenTicket,id:string,prior:KernelReadProjectionV2|undefined,ready:()=>boolean,stage:Stage) {
    if(!ticket.unchanged()||!ready()||interactive()||!prior&&(hasProjectWork()||rustProjectLocked()))
      throw Error("Use a blank workspace or a ready exact project to open a library slot.");
    const restored=await fromExactStage(ticket,prior,ready,stage);
    if(!restored)return false;
    resetBeforeLegacyPublish(restored.projectMetadata);
    await afterPublish(restored.projectMetadata,{ticket,creating:false,example:false,sourceName:id});
    return true;
  }
  const applyTomo3DProject:ApplyProject=async function(ticket,payload,sourceName,creating=false,v2Archive,confirmedNew,installAssets) {
      if (confirmedNew && (!creating || sourceName !== undefined || v2Archive || payload.kind !== "legacy")) return false;
      let p=payload.project;
      const standaloneBlueprint=payload.kind==="legacy" && !!payload.standaloneBlueprint && !creating && sourceName !== undefined;
      const migrated=payload.kind==="legacy" && payload.migratedFromV1 && !standaloneBlueprint;
      if(payload.kind==="kernelSession"&&rustProjectLocked()){
        let matchesWarmKernelMetadata:typeof import("./kernelSessionProjectHost").matchesWarmKernelMetadata;
        try {({matchesWarmKernelMetadata}=await import("./kernelSessionProjectHost"));}
        catch(error){if(ticket.current())log("error","Rust Open: "+(error instanceof Error?error.message:String(error)));return false;}
        if (!ticket.unchanged()) return false;
        const kernel=legacyKernel(),view=store.getKernelReadProjection();
        const current=()=>ticket.unchanged()&&view===store.getKernelReadProjection()&&kernel===legacyKernel()&&
          !store.hasHistory&&!interactive()&&
          matchesWarmKernelMetadata(readCurrentSaveProject(store.getSnapshot(),currentProjectName()),payload.project);
        if(!kernel?.warmRestore||!kernel.ready()||view?.documentId!==payload.archive.kernelCheckpoint.documentId||!current()){
          log("error","Rust Open: different document, changed metadata, or busy workspace. The current project was kept.");
          return false;
        }
        const result=await kernel.warmRestore(payload.archive,current,()=>confirm(lang==="zh-CN"
          ?"恢复此 Rust 检查点？当前模型和撤销记录将被替换。"
          :"Restore this Rust checkpoint? This replaces the current model and its Undo history."));
        if(result.kind==="restored"){log("result","Restored Rust checkpoint.");return true;}
        if(result.kind==="refused")log("error","Rust Open: "+result.reason);
        else if(result.kind==="stale")log("info","Rust Open expired. The current project was kept.");
        return false;
      }
      if(v2Archive){
        const prior=captureExactPrior?.()??{view:undefined,ready:()=>true};
        const restored=await fromExactStage(ticket,prior.view,prior.ready,
          (current,install,approve)=>adoptV2(v2Archive,current,install,approve),
          current=>approveFileReplacement?approveFileReplacement(current,ticket):Promise.resolve(confirmDiscard()));
        if(!restored){
          if(ticket.current())log("info","Open cancelled or unavailable. The current project was kept.");
          return false;
        }
        p=restored.projectMetadata;
        resetBeforeLegacyPublish(p);
        installAssets?.();
        const {ready,superseded,visibilityOnOpen}=await afterPublish(p,{ticket,creating:false,example:false,sourceName});
        if(superseded||!ticket.current())return true;
        log("result",`Opened project 「${p.name}」${sourceName?` (${sourceName})`:""} — `+
          exactProjectInventoryV2(restored.projection,lang==="zh-CN")+(visibilityOnOpen?` ${visibilityOnOpen}`:""));
        if(ready)setStatus(visibilityOnOpen??`Opened project 「${p.name}」.`);
        return true;
      }
      const coldCurrent=()=>ticket.unchanged()&&!hasProjectWork()&&!rustProjectLocked();
      if(payload.kind==="kernelSession"&&!coldCurrent()){
        log("error","Open: use a new blank window for a Rust checkpoint. The current project was not changed.");
        return false;
      }
      const canReplace = () => {
        if (!ticket.current() || (confirmedNew ? !confirmedNew.current() : refuseRustReplacement())) return false;
        if (ticket.unchanged()) return true;
        log("error", "Open: document changed during loading. Reopen the file to replace it.");
        return false;
      };
      if (!canReplace()) return false;
      let restored:DocSnapshot["exactRegistry"] = null;
      if (p.exactBodies || p.canonicalBodies) {
        try {
          const { restoreExact } = await import("./rhino/prismPilot");
          if (!canReplace()) return false;
          const loaded = await restoreExact(p,()=>ticket.current() && ticket.unchanged());
          if (!canReplace()) return false;
          restored=loaded.registry;
          p={...p,meshes:loaded.meshes};
        } catch (error) {
          if (ticket.current()) log("error","Open: "+(error instanceof Error ? error.message : String(error)));
          return false;
        }
      }
      // Validate and rebuild before touching the live document. Strip file-only
      // aliases so future changes cannot be shadowed by an old memberIds array.
      const nextBlockInstances = (p.blockInstances ?? []).map(({id,blockName,insertion,scale,angleDeg,objectIds}) =>
        ({id,blockName,insertion,scale,angleDeg,objectIds}));
      try { blockMemberIndex(nextBlockInstances); }
      catch (error) {
        log("error","Open: " + (error instanceof Error ? error.message : String(error)));
        return false;
      }
      // Only a complete, still-current user file may ask to replace work.
      // Internal examples and New have their own entry-point policies.
      if (!canReplace()) return false;
      if (!creating && sourceName !== undefined && hasProjectWork() && !confirmDiscard()) return false;
      if (!canReplace()) return false;
      const example = !creating && sourceName === undefined;
      const cutaway = example ? p.layerStates?.find(s => s.name === "Cutaway") : undefined;
      const off = new Set(cutaway?.layers.filter(l => !l.visible).map(l => l.name));
      // Compute legacy reference-only alignment before publishing the new drawing.
      const focusImage = !p.meshes.length && !p.curves.length
        ? (p.referenceImages ?? []).find((ref) => ref.visible && ref.opacity > 0) : undefined;
      const patch:Partial<DocSnapshot> = {
        graph: p.blueprint,
        modelUnits: p.options?.units ?? DEFAULT_RHINO_OPTIONS.units,
        cplane: focusImage ? cplaneForReference(focusImage) : p.cplane ?? WORLD_TOP_CPLANE,
        layoutSheet: p.layoutSheet ?? blankLayoutSheet,
        historyLinks: p.historyLinks ?? [],
        commentGroups: p.commentGroups ?? [],
        annotations: p.annotations ?? [],
        sceneLights: p.lights ?? [],
        groups: (p.groups ?? []).map(({name,ids})=>({name,ids})),
        blocks: p.blocks ?? [],
        blockInstances: nextBlockInstances,
        exactRegistry:restored,
        cadLineReferences:p.cadLineReferences,
        sketchRectangleOwners:payload.kind==="rectangle" ? payload.owners : undefined,
        sceneMeshes: p.meshes,
        sceneCurves: p.curves,
        layers: p.layers,
        activeLayer: p.activeLayer,
        hiddenMeshIds: cutaway ? p.meshes.filter(m => off.has(m.layer)).map(m => m.id) : (p.hiddenMeshIds ?? []),
        lockedMeshIds: p.lockedMeshIds ?? [],
        selectedMeshIds: [],
        selectedCurveIds: [],
        hiddenCurveIds: cutaway ? p.curves.flatMap(c => c.id && off.has(c.layer ?? "") ? [c.id] : []) : (p.hiddenCurveIds ?? []),
        lockedCurveIds: p.lockedCurveIds ?? [],
        deletedMeshIds: [],
        archPropsMap: p.archPropsMap ?? {},
      };
      if (payload.kind==="rectangle" && !store.canReplaceWithSketchRectangles(patch)) {
        log("error","Open: rectangle ownership does not match its display. The current project was not changed.");
        return false;
      }
      let opened:ColdKernelOpen|undefined;
      if(payload.kind==="kernelSession"){
        try {
          const {stageColdKernel}=await import("./kernelSessionProjectHost");
          if(!coldCurrent()) return false;
          opened=await stageColdKernel(payload.archive.kernelCheckpoint);
        }
        catch(e){if(ticket.current())log("error","Rust Open: "+(e instanceof Error?e.message:String(e)));return false;}
        if(!coldCurrent()){retireColdKernel(opened);log("error","Rust Open expired. The current project was not changed.");return false;}
        setPendingCold(opened);
      }
      if (!confirmedNew) resetBeforeLegacyPublish(p);
      if (!publish(patch,opened?{opened,current:()=>ticket.unchanged()&&!rustProjectLocked()}:undefined,confirmedNew)) {
        if(opened){setPendingCold(undefined);retireColdKernel(opened);}
        return false;
      }
      if (confirmedNew) resetBeforeLegacyPublish(p);
      installAssets?.();
      const {ready,superseded,visibilityOnOpen,previewDeferred}=await afterPublish(p,{ticket,creating,example,sourceName,focusImage,standaloneBlueprint});
      if(superseded || !ticket.current())return true;
      if (creating) {
        log("result", lang === "zh-CN" ? "已新建空白工程。" : "New: started a blank project.");
        if (ready) setStatus(lang === "zh-CN" ? "空白工程已就绪。" : "Blank project ready.");
        return true;
      }
      const migratedNote = migrated ? " (migrated from v1 .blueprint.json)" : "";
      const previewNote = previewDeferred
        ? (lang === "zh-CN" ? "预览未运行；可手动编译。" : "Preview not evaluated; use Compile.") : "";
      log(
        "result",
        `Opened project “${p.name}”${sourceName ? ` (${sourceName})` : ""}${migratedNote} — ` +
          `${p.meshes.length} meshes, ${p.curves.length} curves, ${p.blueprint.nodes.length} blueprint nodes.` +
          (visibilityOnOpen ? ` ${visibilityOnOpen}` : "") + (previewNote ? ` ${previewNote}` : ""),
      );
      if (ready) setStatus([visibilityOnOpen ?? `Opened project “${p.name}”.`,previewNote].filter(Boolean).join(" "));
      return true;
  };
  return Object.assign(applyTomo3DProject,{fromLibrary});
}
