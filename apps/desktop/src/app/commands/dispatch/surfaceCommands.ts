import type { LegacyCommandSnapshot } from "./commandOwnership";
import { planarExtrusionDrawing, extrudePlanarSurface } from "../../../core/geometry/extrudePlanarSurface";
import { editableFaceSource } from "../../rhino/pushPullEdit";
import { surfaceExtrusionArgs } from "../../../rhino/surfaceExtrusionArgs";
import type { InteractiveSessionState, SubObjectSelection, RhinoOptionsState, TriMeshData, SubObjectKind } from "../../../types/blueprint";
import type { Pt, LayerState } from "../../types";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { ParsedCommand, RhinoCommandSpec } from "../../../rhino/commands";
import type { DocumentStore } from "../../documentStore";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { ActivePromptState } from "../../../components/CommandBar";
import type { PendingExplicitEdit } from "./commandOwnership";
import type { SubDCage } from "../../../core/geometry/subdKey";

export interface ExtrudeSurfacePorts {
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  setActivePrompt: React.Dispatch<React.SetStateAction<(ActivePromptState & { surfaceDrawing?: { session: InteractiveSessionState; rim: Pt[]; height(point: Pt): number; current(): boolean; pick(point: Pt): void; } | undefined; }) | null>>;
  setHoverPoint: React.Dispatch<React.SetStateAction<Pt>>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  hoverPointRef: React.MutableRefObject<Pt>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  coldIntent: React.MutableRefObject<{ stopped: boolean; }>;
  pendingExplicitEdits: React.MutableRefObject<Set<PendingExplicitEdit>>;
  lastNonEnterCommandRef: React.MutableRefObject<ParsedCommand | null>;
  selectedClippingSectionIdRef: React.MutableRefObject<string | null>;
  selectedLightIdRef: React.MutableRefObject<string | null>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number] | undefined, subD?: SubDCage | undefined, selection?: "preserve-curves" | "mesh-only") => TriMeshData;
  readFaceDocument: (id: string) => { session: {}; revision: number; face: SubObjectSelection | null; selectedMeshIds: string[]; selectedCurveIds: string[]; meshes: TriMeshData[]; layers: LayerState[]; locked: string[]; hidden: string[]; deleted: string[]; linked: boolean; };
}
export interface ExtrudeSurfaceInput {
  ownsAiSession: (() => boolean) | undefined;
  parsed: ParsedCommand;
  spec: RhinoCommandSpec;
  name: string;
  clearCommandFace: () => void;
  capturePackValidity: () => () => boolean;
  pendingKind: SubObjectKind | null;
}

export function routeExtrudeSurface(ports: ExtrudeSurfacePorts, input: ExtrudeSurfaceInput): CommandRouteResult {
  const {
    nativeSubDSelectionRef, subDPostSelectRef, documentStore, rhinoOptionsRef, exactRegistry,
    setActivePrompt, setHoverPoint, selectedMeshIdsRef, selectedCurveIdsRef, layersRef, activeLayerRef,
    interactiveSessionRef, hoverPointRef, subObjectRef, coldIntent, pendingExplicitEdits,
    lastNonEnterCommandRef, selectedClippingSectionIdRef, selectedLightIdRef, selectedAnnotationIdRef,
    log, finishCreatedMesh, readFaceDocument,
  } = ports;
  const { ownsAiSession, parsed, spec, name, clearCommandFace, capturePackValidity, pendingKind } = input;
  if (name === "ExtrudeSrf") return (async () => {
    const face = subObjectRef.current;
    const ids = selectedMeshIdsRef.current;
    const id = face ? face.meshId : ids[0];
    const source = id && editableFaceSource(id, readFaceDocument(id));
    const layer = layersRef.current.find(l => l.name === activeLayerRef.current);
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (!source || !layer || layer.layerHidden || layer.layerLocked ||
        (face ? face.kind !== "face" || !!face.controlComponent || ids.length !== 0 : ids.length !== 1) ||
        selectedCurveIdsRef.current.length || nativeSubDSelectionRef.current.length ||
        selectedAnnotationIdRef.current || selectedLightIdRef.current || selectedClippingSectionIdRef.current ||
        interactiveSessionRef.current || subDPostSelectRef.current || pendingKind) {
      log("error", zh ? "ExtrudeSrf：请只选一个可编辑平面，或 Ctrl+Shift 单击一个平面子面，当前图层需可写。"
        : "ExtrudeSrf: select one editable planar surface or Ctrl+Shift click one planar face. Use a writable layer.");
      return;
    }
    const valid = capturePackValidity();
    const units = rhinoOptionsRef.current.units;
    const current = () => ownsAiSession?.() !== false && valid() &&
      subObjectRef.current === face && units === rhinoOptionsRef.current.units &&
      editableFaceSource(id, readFaceDocument(id)) === source && !interactiveSessionRef.current && !exactRegistry.current;
    const args = parsed.hasExplicitArgs ? surfaceExtrusionArgs(parsed.rawArgs, units) : null;
    if (parsed.hasExplicitArgs && !args) {
      log("error", zh ? "ExtrudeSrf：需要非零高度，如 Height=2m。仅支持实心拉伸并保留原对象。"
        : "ExtrudeSrf: enter a nonzero height, e.g. Height=2m. Only a new solid retaining the source is supported.");
      return;
    }
    const intent = coldIntent.current;
    // A prompt-only request has no authorized mutation. A valid explicit
    // height owns a pending edit until the continuation runs or Esc.
    const pendingSurface = args ? { session: documentStore.session, name, cancelled: false } : null;
    if (pendingSurface) pendingExplicitEdits.current.add(pendingSurface);
    const stillRequested = () => current() && coldIntent.current === intent && lastNonEnterCommandRef.current === parsed &&
      (!pendingSurface || (!pendingSurface.cancelled && pendingSurface.session === documentStore.session));
    try {
      // This kernel already ships with PushPull; yield before checking ownership.
      await Promise.resolve();
      if (!stillRequested()) return;
      if (!args) {
        const {rim,axis,basePoint}=planarExtrusionDrawing(source,face);
        const prompt=zh ? "ExtrudeSrf：单击选取沿法线的距离，或输入有符号高度（如 2m）；也可输入 Height=2m Direction=x,y,z。Esc 取消。"
          : "ExtrudeSrf: click a distance along the normal, or enter a signed height (e.g. 2m); optional Height=2m Direction=x,y,z. Esc cancels.";
        const session: InteractiveSessionState={commandName:name,stepIndex:0,prompt,options:{},pickedPoints:[],
          pickConstraint:{kind:"surface-distance",basePoint,axis},canFinishWithEnter:false,selectedTargetIds:[id]};
        const height=(point:Pt)=>point.reduce((sum,x,i)=>sum+(x-basePoint[i]!)*axis[i]!,0);
        let ended=false;
        const visualCurrent=()=>!ended&&current();
        const pick=(point:Pt)=>{
          if(!visualCurrent())return;
          const amount=height(point);
          if(!Number.isFinite(amount)||Math.abs(amount)<1e-7)return;
          try {
            const solid=extrudePlanarSurface(source,amount,undefined,face);
            ended=true;
            setActivePrompt(null);
            clearCommandFace();
            finishCreatedMesh(solid,name);
          } catch(error) {
            log("error", "ExtrudeSrf: "+(error instanceof Error?error.message:String(error)));
          }
        };
        hoverPointRef.current=basePoint;setHoverPoint(basePoint);
        setActivePrompt({spec:{...spec,prompt},values:{},isCurrent:current,
          surfaceDrawing:{session,rim,height,current:visualCurrent,pick}});
        log("info",prompt);
        return;
      }
      const solid = extrudePlanarSurface(source, args.height, args.direction, face);
      clearCommandFace();
      finishCreatedMesh(solid, name);
    } catch (error) {
      if (!stillRequested()) return;
      const detail = error instanceof Error ? error.message : String(error);
      log("error", !args
        ? zh
          ? "ExtrudeSrf：请选择一个无孔平面，或 Ctrl+Shift 单击一个实体的平面子面。"
          : "ExtrudeSrf: " + detail + " For a solid, Ctrl+Shift click a single planar face."
        : "ExtrudeSrf: " + detail);
    } finally {
      if (pendingSurface) pendingExplicitEdits.current.delete(pendingSurface);
    }
    return;
  })();
  return NEXT_COMMAND;
}
