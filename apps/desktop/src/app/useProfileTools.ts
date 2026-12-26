import type { SubDCage } from "../core/geometry/subdKey";
import { formatMeasurement } from "../core/measurement";
import type { RhinoUnitSystem } from "../types/blueprint";
import { rhinoFaceEditOwner } from "./rhino/faceEditOwner";
import { editableFaceSource, type captureFacePick, type PushPullEdit } from "./rhino/pushPullEdit";
import type { DocSnapshot } from "./types";
import { useCallback, useRef, useState } from "react";
import type { CommandLogEntry, CurveData, InteractiveSessionState, PencilSurfaceRimHit,
  SubDSelectionMode, SubObjectKind, SubObjectSelection, TriMeshData } from "../types/blueprint";
import type { PhysicalEdgePick } from "../viewport/marqueeSelect";
import type { ParsedCommand } from "../rhino/commands";
import type { SketchUpTraySection } from "../components/sketchUpTray/SketchUpTray";
import type { GuardedEdgePick } from "./rhino/moveSubDGuarded";
import type { SubDChainSession } from "./subdChainSession";
import type { SubDRegionSession } from "./subdRegionSession";
import { createSuperLineAuthority, type SuperLineEdgeReceipt } from "./rhino/superLineSplit";
import type { superLineFaceSplitPreference } from "../rhino/superLineFaceSplitPreference";
import { viewportInteractionProfile } from "../rhino/interactionPreference";
import {sampleTrayObjectBrush, stageTrayMaterial, stageTrayObjectBrush, trayEditableMeshes,
  type TrayMaterialScope, type TrayMaterialEdit, type TrayObjectBrush} from "./sketchUpMaterial";

export function useProfileTools() {
  const [nativeSubDSelection, setNativeSubDSelection] = useState<SubObjectSelection[]>([]);
  // Ordinary certified edges are selection-only, never transform inputs.
  const [physicalEdgeSelection, setPhysicalEdgeSelection] = useState<readonly PhysicalEdgePick[]>([]);
  const physicalEdgeRef = useRef<readonly PhysicalEdgePick[]>([]);
  const [subDSelectionMode, setSubDSelectionMode] = useState<SubDSelectionMode>("auto");
  const [subDPostSelectKind, setSubDPostSelectKind] = useState<SubObjectKind | null>(null);
  const nativeSubDSelectionRef = useRef<SubObjectSelection[]>([]);
  const [softCreasePreview,setSoftCreasePreview] = useState<TriMeshData[] | null>(null);
  const softCreaseAbort = useRef<AbortController | null>(null);
  const chainRef = useRef<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>(null);
  const subDPostSelectRef = useRef<ParsedCommand | null>(null);
  const syncNativeSubDSelection = useCallback((items:SubObjectSelection[])=>{
    nativeSubDSelectionRef.current=items;setNativeSubDSelection(items);
    if (physicalEdgeRef.current.length) { physicalEdgeRef.current = []; setPhysicalEdgeSelection([]); }
  },[]);
  const stopSubDPostSelect = useCallback(()=>{
    chainRef.current=null;
    subDPostSelectRef.current=null;setSubDPostSelectKind(null);
  },[]);
  const pendingPushPull = useRef<object|null>(null);
  const [sketchUpTrayOpen,setSketchUpTrayOpen] = useState(true);
  const [sketchUpTrayPinned,setSketchUpTrayPinned] = useState(true);
  const [sketchUpTrayFocus,setSketchUpTrayFocus] = useState(false);
  const sketchUpTrayTrigger = useRef<HTMLButtonElement>(null);
  const [sketchUpTrayOpenSections,setSketchUpTrayOpenSections] = useState({layers:true,materials:false,environment:false,shadows:false,scenes:false});
  const [sketchUpTrayClosedSections,setSketchUpTrayClosedSections] = useState<SketchUpTraySection[]>([]);
  const [superLines]=useState(createSuperLineAuthority);
  const pencilDraft=useRef<{
    picker:InteractiveSessionState; document:object; revision:number; marker:number; layer:string;
    edges:CurveData[] | null; // Null is an over-budget or connected stroke; preserve linework.
    anchor?:SuperLineEdgeReceipt;
    rim?:PencilSurfaceRimHit;
    rimPreference?:ReturnType<typeof superLineFaceSplitPreference>;
  }>();
  const toggleSketchUpTray=(event:React.MouseEvent<HTMLButtonElement>)=>{
    setSketchUpTrayClosedSections([]);
    setSketchUpTrayFocus(event.detail===0);
    setSketchUpTrayOpen(true);
  };
  const closeSketchUpTray=()=>{
    setSketchUpTrayOpen(false);
    requestAnimationFrame(()=>sketchUpTrayTrigger.current?.focus());
  };
  const showSketchUpTraySection=(section:SketchUpTraySection)=>{
    setSketchUpTrayFocus(false);
    setSketchUpTrayClosedSections(previous=>previous.filter(value=>value!==section));
    setSketchUpTrayOpenSections(previous=>({...previous,[section]:true}));
    setSketchUpTrayOpen(true);
  };
  return { nativeSubDSelection, physicalEdgeSelection, setPhysicalEdgeSelection, physicalEdgeRef,
    subDSelectionMode, setSubDSelectionMode, subDPostSelectKind, setSubDPostSelectKind, nativeSubDSelectionRef,
    softCreasePreview, setSoftCreasePreview, softCreaseAbort, chainRef, subDPostSelectRef,
    syncNativeSubDSelection, stopSubDPostSelect,
    sketchUpTrayOpen, setSketchUpTrayOpen, sketchUpTrayPinned, setSketchUpTrayPinned, sketchUpTrayFocus,
    sketchUpTrayTrigger, sketchUpTrayOpenSections, setSketchUpTrayOpenSections, sketchUpTrayClosedSections,
    setSketchUpTrayClosedSections, toggleSketchUpTray, closeSketchUpTray, showSketchUpTraySection,
    pendingPushPull, superLines, pencilDraft };
}

type MaterialPorts = {
  documentStore: { readonly session: object; readonly revision: number };
  readSketchUpMaterialScope(): TrayMaterialScope;
  currentSketchUpMaterialIds(): readonly string[];
  canSketchUpObjectPaint(): boolean;
  canPick(): boolean;
  focusViewport(): void;
  groupMembers(): readonly string[];
  refuseRectangleLegacyEdit(command: string, ids: string[]): boolean;
  commit(patch: NonNullable<ReturnType<typeof stageTrayMaterial>>): void;
  lang: string;
  log(kind:CommandLogEntry["kind"],text:string): void;
};

/** Pick and paint are competing, single-use tools. A document change revokes
 * their leases even if the new document contains an identically named mesh. */
export function useProfileMaterials({documentStore, readSketchUpMaterialScope,
  currentSketchUpMaterialIds, canSketchUpObjectPaint, canPick, focusViewport, groupMembers,
  refuseRectangleLegacyEdit, commit, lang, log}: MaterialPorts) {
  const [sketchUpMaterialPicking,setSketchUpMaterialPicking] = useState(false);
  const [sketchUpPickedMaterial,setSketchUpPickedMaterial] = useState<TrayObjectBrush|null>(null);
  const [sketchUpObjectPainting,setSketchUpObjectPainting] = useState(false);
  const sketchUpObjectPaintLease=useRef<{session:object;revision:number;brush:TrayObjectBrush}|null>(null);
  const sketchUpMaterialPickLease = useRef<{session:object;revision:number}|null>(null);
  const stopSketchUpMaterialPick = useCallback(()=>{
    sketchUpMaterialPickLease.current=null;
    setSketchUpMaterialPicking(false);
  },[]);
  const stopSketchUpObjectPaint=useCallback(()=>{
    sketchUpObjectPaintLease.current=null;
    setSketchUpObjectPainting(false);
  },[]);
  const beginSketchUpObjectPaint=useCallback((brush:TrayObjectBrush)=>{
    stopSketchUpMaterialPick();
    if(!canSketchUpObjectPaint()){
      log("info",lang==="zh-CN"?"请结束当前编辑，并使用未剖切的着色或渲染视图，再给整件对象涂材质。":"Finish the current edit and use an unclipped Shaded or Rendered view to paint one whole object.");
      return;
    }
    sketchUpObjectPaintLease.current={session:documentStore.session,revision:documentStore.revision,
      brush:{...brush,...(brush.appearance?{appearance:{...brush.appearance}}:{})}};
    setSketchUpObjectPainting(true);
    // The tray owns its own keyboard events. Transfer the explicit tool's
    // focus to the real viewport so one Esc cancels even before a mouse pick.
    focusViewport();
  },[canSketchUpObjectPaint,documentStore,focusViewport,lang,log,stopSketchUpMaterialPick]);
  const paintSketchUpObject=useCallback((id:string|null)=>{
    const lease=sketchUpObjectPaintLease.current;
    stopSketchUpObjectPaint(); // every click consumes the ticket, even a miss
    if(!id || !lease || lease.session!==documentStore.session || lease.revision!==documentStore.revision || !canSketchUpObjectPaint())return;
    const read=readSketchUpMaterialScope();
    const scope={...read,blocked:new Set([...read.blocked,...groupMembers()])};
    if(!trayEditableMeshes(scope,[id]).length || refuseRectangleLegacyEdit("SetMaterial",[id]))return;
    const patch=stageTrayObjectBrush(scope,id,lease.brush);
    if(!patch)return;
    const revision=documentStore.revision;
    commit(patch);
    if(documentStore.revision!==revision)log("result",lang==="zh-CN"?"材质已应用到命中的整件对象。":"Material applied to the whole object that was clicked.");
  },[canSketchUpObjectPaint,commit,documentStore,groupMembers,lang,log,readSketchUpMaterialScope,refuseRectangleLegacyEdit,stopSketchUpObjectPaint]);
  const beginSketchUpMaterialPick = useCallback(()=>{
    stopSketchUpObjectPaint();
    if (sketchUpMaterialPickLease.current) {stopSketchUpMaterialPick();return;}
    if (!canPick()) return;
    sketchUpMaterialPickLease.current={session:documentStore.session,revision:documentStore.revision};
    setSketchUpMaterialPicking(true);
  },[canPick,documentStore,stopSketchUpMaterialPick,stopSketchUpObjectPaint]);
  const sampleSketchUpMaterial = useCallback((id:string|null)=>{
    const lease=sketchUpMaterialPickLease.current;
    stopSketchUpMaterialPick();
    if (!id || !lease || lease.session!==documentStore.session || lease.revision!==documentStore.revision ||
        viewportInteractionProfile()!=="sketchup") return;
    const scope=readSketchUpMaterialScope();
    const brush=sampleTrayObjectBrush(scope,id,lang==="zh-CN");
    if(brush)setSketchUpPickedMaterial(brush);
  },[documentStore,readSketchUpMaterialScope,stopSketchUpMaterialPick,lang]);
  const applySketchUpMaterial=useCallback((value:TrayObjectBrush)=>{
    const ids=currentSketchUpMaterialIds();
    if (!ids.length || refuseRectangleLegacyEdit("SetMaterial",[...ids])) return;
    const patch=stageTrayMaterial(readSketchUpMaterialScope(),ids,value);
    if (patch) commit(patch);
  },[commit,currentSketchUpMaterialIds,readSketchUpMaterialScope,refuseRectangleLegacyEdit]);
  const editSketchUpMaterial=useCallback((patch:TrayMaterialEdit&{meshId:string})=>{
    const ids=currentSketchUpMaterialIds();
    if (ids.length!==1 || ids[0]!==patch.meshId || refuseRectangleLegacyEdit("SetMaterial",[patch.meshId])) return;
    const result=stageTrayMaterial(readSketchUpMaterialScope(),ids,patch);
    if (result) commit(result);
  },[commit,currentSketchUpMaterialIds,readSketchUpMaterialScope,refuseRectangleLegacyEdit]);
  return { sketchUpMaterialPicking, sketchUpPickedMaterial, setSketchUpPickedMaterial, sketchUpObjectPainting,
    sketchUpObjectPaintLease, sketchUpMaterialPickLease, stopSketchUpMaterialPick, stopSketchUpObjectPaint,
    beginSketchUpObjectPaint, paintSketchUpObject, beginSketchUpMaterialPick, sampleSketchUpMaterial,
    applySketchUpMaterial, editSketchUpMaterial };
}

type Log = (kind:CommandLogEntry["kind"],text:string)=>void;
type Current<T> = { readonly current: T };
type FacePullPorts = {
  exactRegistry: Current<Parameters<typeof rhinoFaceEditOwner>[1]>;
  pickedFace: Current<ReturnType<typeof captureFacePick>>;
  readFaceDocument(id:string): ReturnType<Parameters<typeof captureFacePick>[1]>;
  subObjectRef: Current<SubObjectSelection | null>;
  sceneMeshesRef: Current<readonly TriMeshData[]>;
  lastCreatedIdsRef: {current:string[]};
  rhinoOptionsRef: Current<{units:RhinoUnitSystem}>;
  commit(patch:Partial<DocSnapshot>): void;
  log: Log;
};
/** A picked face belongs to the live document. Neither typed entry nor the
 * viewport drag may fall back to another face with the same mesh id. */
export function useProfilePushPull({exactRegistry,pickedFace,readFaceDocument,subObjectRef,
  sceneMeshesRef,lastCreatedIdsRef,rhinoOptionsRef,commit,log}:FacePullPorts) {
  const startFaceEdit = useCallback((sub: SubObjectSelection, extrude: boolean, hit?: TriMeshData) => {
    try {
      const registry = exactRegistry.current;
      // Only the typed Rhino path is opted in here. Gumball and SU keep
      // their respective existing owner/gesture protocols.
      const ordinaryMixed = !hit && viewportInteractionProfile() === "rhino" &&
        registry?.scope === "mixed" && rhinoFaceEditOwner(sub, registry) === "ordinary";
      if (registry && !ordinaryMixed) throw Error("Legacy exact solids are read-only. Use PushPull in a v2 exact document.");
      const edit = pickedFace.current?.(sub, extrude, hit);
      if (!edit)
        throw new Error("Select one visible, unlocked independent mesh face again.");
      return edit;
    } catch (error) {
      log("error", "PushPull: " + (error instanceof Error ? error.message : String(error)));
    }
  }, [exactRegistry,pickedFace,log]);
  const commitFaceEdit = useCallback((edit: PushPullEdit, distance: number, extrude: boolean) => {
    const id = edit.source.id;
    try {
      const mesh = edit.confirm(distance, editableFaceSource(id, readFaceDocument(id)), subObjectRef.current, extrude);
      commit({ sceneMeshes: sceneMeshesRef.current.map(m => m === edit.source ? mesh : m), selectedMeshIds: [id] });
      lastCreatedIdsRef.current = [id];
      const length = formatMeasurement(distance, 1, rhinoOptionsRef.current.units);
      log("result", `PushPull ${length} (${extrude ? "Extrude" : "Extend"}) on ${mesh.name} face — done (Ctrl+Z to undo).`);
    } catch (error) {
      log("error", "PushPull: " + (error instanceof Error ? error.message : String(error)));
    }
  }, [readFaceDocument,subObjectRef,sceneMeshesRef,lastCreatedIdsRef,rhinoOptionsRef,commit,log]);

  const handleSubObjectPushPull = useCallback(
    (sub: SubObjectSelection, distance: number, extrude: boolean) => {
      const edit = startFaceEdit(sub, extrude);
      if (edit && !("release" in edit)) commitFaceEdit(edit, distance, extrude);
    },
    [startFaceEdit, commitFaceEdit],
  );
  return { startFaceEdit, commitFaceEdit, handleSubObjectPushPull };
}

type SubDPickPorts = Pick<ReturnType<typeof useProfileTools>,
  "chainRef"|"subDPostSelectRef"|"nativeSubDSelectionRef"|"syncNativeSubDSelection"|"setSubDPostSelectKind"> & {
  liveChainCage(id:string): SubDCage | undefined;
  selectComponents(items:SubObjectSelection[]): void;
  lang:string;
  log:Log;
};
/** Returns false only if the active SubD command has no claim on the pick. */
export function useProfileSubDPicking({chainRef,subDPostSelectRef,nativeSubDSelectionRef,syncNativeSubDSelection,
  setSubDPostSelectKind,liveChainCage,selectComponents,lang,log}:SubDPickPorts) {
  const finishChain = useCallback((stage:"accept"|"cancel") => {
    const session = chainRef.current;
    if (!session) return false;
    if ("accept" in session) {
      const intact=nativeSubDSelectionRef.current===session.items;
      chainRef.current=null;
      setSubDPostSelectKind(null);
      syncNativeSubDSelection([]);
      if(stage==="cancel" || !intact) log("info",lang==="zh-CN"?"保护移边已取消。":"Guarded move cancelled.");
      else try { session.accept(); }
      catch(error) { log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error))); }
      return true;
    }
    const items = session.selection(stage,liveChainCage);
    chainRef.current=null;
    syncNativeSubDSelection(items);
    setSubDPostSelectKind(subDPostSelectRef.current ? session.kind : null);
    const label = session.kind==="face" ? "Face" : "Edge";
    log("info",stage==="cancel" ? label+" selection cancelled." :
      subDPostSelectRef.current ? "Selection accepted. Enter to continue the "+session.kind+" command." :
      "Selected SubD "+session.kind+"s: " + items.filter(p=>p.kind===session.kind).length);
    return true;
  },[lang,liveChainCage,log,syncNativeSubDSelection,chainRef,subDPostSelectRef,nativeSubDSelectionRef,setSubDPostSelectKind]);
  const handleProfilePick=useCallback((sub:SubObjectSelection|null,subtract:boolean,ctrl:boolean)=>{
      const chain = chainRef.current;
      if (chain && "accept" in chain) {
        if(chain.cage!==liveChainCage(chain.id) || chain.items!==nativeSubDSelectionRef.current) {
          finishChain("cancel"); return true;
        }
        try {
          if(subtract && sub?.meshId===chain.id) chain.back(); else chain.pick(sub);
          syncNativeSubDSelection(chain.items);
          log("info",chain.prompt);
        } catch(error) {
          finishChain("cancel");
          log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error)));
        }
        return true;
      }
      if (chain && "sessionTag" in chain && chain.sessionTag === "region") {
        if (sub?.controlComponent?.kind!=="face") return true;
        const error = chain.pick(sub,liveChainCage);
        if (error) { log("info",error); return true; }
        syncNativeSubDSelection(chain.selection("preview",liveChainCage));
        return true;
      }
      if (chain) {
        if (sub?.controlComponent?.kind!=="edge") return true;
        const error = chain.pick(sub.meshId,sub.controlComponent.vertices,subtract || ctrl,liveChainCage);
        if (error) { log("info",error); return true; }
        syncNativeSubDSelection(chain.selection("preview",liveChainCage));
        return true;
      }
      if (sub?.controlComponent) {
        const k = (v:SubObjectSelection) => JSON.stringify([v.meshId,v.controlComponent]);
        const entries=nativeSubDSelectionRef.current;
        const next = subtract ? entries.filter(v=>k(v)!==k(sub)) : entries.some(v=>k(v)===k(sub)) ? entries : [...entries,sub];
        if (subtract) syncNativeSubDSelection(next);
        else selectComponents(next);
        return true;
      }
      if (subDPostSelectRef.current || (subtract && !sub)) return true;
      return false;
  },[chainRef,subDPostSelectRef,nativeSubDSelectionRef,liveChainCage,finishChain,syncNativeSubDSelection,selectComponents,log]);
  return {finishChain,handleProfilePick};
}
