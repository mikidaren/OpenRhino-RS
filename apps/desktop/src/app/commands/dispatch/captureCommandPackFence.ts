import type { CommandLog } from "./commandContracts";
import { isGapFillPackLoaded } from "../../../rhino/lazyGapFillLoader";
import { isR610Command } from "../../../rhino/r610Names";
import type { EvaluationRuntime } from "../../../core/blueprint/evaluationRuntime";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { ObjectGroup,BlockInstance } from "../../appHelpers";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { RhinoOptionsState,TriMeshData,CurveData } from "../../../types/blueprint";
import type { LayerState } from "../../types";
import type { ParsedCommand } from "../../../rhino/commands";

interface CaptureCommandPackFencePorts {
  graphRef: EvaluationRuntime;
  referenceEpochRef: React.MutableRefObject<number>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  coldIntent: React.MutableRefObject<{ stopped: boolean; }>;
  lastNonEnterCommandRef: React.MutableRefObject<ParsedCommand | null>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  log: CommandLog;
}
export interface CaptureCommandPackFenceInput {
  parsed: ParsedCommand;
  name: string;
}

export function captureCommandPackFence(ports: CaptureCommandPackFencePorts, input: CaptureCommandPackFenceInput) {
  const {
    graphRef, referenceEpochRef, groupEditCtxRef, groupsRef, blockInstancesRef, documentStore,
    rhinoOptionsRef, sceneMeshesRef, sceneCurvesRef, hiddenMeshIdsRef, hiddenCurveIdsRef,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef,
    activeLayerRef, coldIntent, lastNonEnterCommandRef, selectedAnnotationIdRef, log,
  } = ports;
  const { parsed, name } = input;
  const capturePackValidity = () => {
    const refs = [graphRef, sceneMeshesRef, sceneCurvesRef, selectedMeshIdsRef, selectedCurveIdsRef,
      layersRef, activeLayerRef, hiddenMeshIdsRef, hiddenCurveIdsRef, lockedMeshIdsRef, lockedCurveIdsRef,
      selectedAnnotationIdRef, referenceEpochRef];
    const marker = documentStore.marker;
    const snapshot = refs.map(ref => ref.current);
    return () => documentStore.marker === marker && refs.every((ref, i) => ref.current === snapshot[i]);
  };
  // Capture before other asynchronous dispatchers run. A superseded cold
  // command must not edit a later selection or resume a stale macro.
  const captureColdR610 = (additionalCheck?:()=>boolean) => {
    const current = capturePackValidity();
    const intent = coldIntent.current;
    return () => {
      if (current() && coldIntent.current === intent && lastNonEnterCommandRef.current === parsed &&
          (!additionalCheck || additionalCheck())) return true;
      intent.stopped = true;
      return false;
    };
  };
  let validR610 = !isGapFillPackLoaded("r610") && isR610Command(name) ? captureColdR610() : undefined;
  if (name === "Rebuild") {
    const session = documentStore.session, revision = documentStore.revision;
    const selection = selectedCurveIdsRef.current;
    const id = selection.length === 1 ? selection[0] : undefined;
    const target = id ? sceneCurvesRef.current.find(curve=>curve.id===id) : undefined;
    const standalone = () => !groupEditCtxRef.current && (!id ||
      (!groupsRef.current.some(group=>group.ids.includes(id)) &&
       !blockInstancesRef.current.some(block=>block.objectIds.includes(id))));
    if (!standalone()) {
      const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
      log("error",zh ? "Rebuild：仅支持独立、可编辑的折线。几何未改动。"
        : "Rebuild: select a standalone editable polyline. No geometry was changed.");
      return;
    }
    // Even a warm R610 dispatch may yield before reaching this command.
    validR610 = captureColdR610(() => documentStore.session===session && documentStore.revision===revision &&
      selectedCurveIdsRef.current===selection && (!id || (selection.length===1 && selection[0]===id &&
      sceneCurvesRef.current.find(curve=>curve.id===id)===target)) && standalone());
  }
  return { capturePackValidity, validR610 };
}
