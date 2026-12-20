import type { EvaluationResult,SubObjectSelection,TriMeshData,InteractiveSessionState,ArchObjectProps } from "../../../types/blueprint";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { ObjectGroup,BlockInstance } from "../../appHelpers";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot,PendingExplicitEdit } from "./commandOwnership";
import type { LayerState } from "../../types";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { captureFacePick } from "../../rhino/pushPullEdit";

interface CaptureCommandMeshScopePorts {
  coldIntent: { readonly current: { stopped: boolean } };
  resultRef: React.MutableRefObject<EvaluationResult | null>;
  setSubObjectSelection: React.Dispatch<React.SetStateAction<SubObjectSelection | null>>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  historyLinksRef: React.MutableRefObject<Map<string, string>>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  deletedMeshIdsRef: { readonly current: string[]; };
  setSelectedMeshIds: React.Dispatch<React.SetStateAction<string[]>>;
  setSelectedCurveIds: React.Dispatch<React.SetStateAction<string[]>>;
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  archPropsMapRef: React.MutableRefObject<Record<string, ArchObjectProps>>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  selectedClippingSectionIdRef: React.MutableRefObject<string | null>;
  selectedLightIdRef: React.MutableRefObject<string | null>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  pickedFace: React.MutableRefObject<ReturnType<typeof captureFacePick>>;
}
export interface CaptureCommandMeshScopeInput {
  inMacro: boolean;
  pending: PendingExplicitEdit | undefined;
  name: string;
}

export function captureCommandMeshScope(ports: CaptureCommandMeshScopePorts, input: CaptureCommandMeshScopeInput) {
  const {
    resultRef, setSubObjectSelection, nativeSubDSelectionRef, groupEditCtxRef, groupsRef,
    blockInstancesRef, historyLinksRef, documentStore, sceneMeshesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, setSelectedMeshIds, setSelectedCurveIds, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, layersRef, activeLayerRef, interactiveSessionRef, archPropsMapRef,
    subObjectRef, subdCagesRef, selectedClippingSectionIdRef, selectedLightIdRef,
    selectedAnnotationIdRef, pickedFace,
  } = ports;
  const { pending, name } = input;
  const document = documentStore.session, intent = ports.coldIntent.current;
  const pendingEditCurrent = () => document === documentStore.session &&
    (!input.inMacro || (ports.coldIntent.current === intent && !intent.stopped)) &&
    (!pending || (!pending.cancelled && pending.session === document));
  // Read live document references only for commands that replace mesh inputs.
  // Selection-only compatibility commands bypass commit (no Undo).
  // Invalidate the component owner synchronously, even on empty selection.
  const clearCommandFace = () => {
    if (!subObjectRef.current) return;
    subObjectRef.current = null;
    setSubObjectSelection(null);
    pickedFace.current = undefined;
  };
  const selectCommandMeshes = (ids: string[]) => {
    clearCommandFace();
    selectedMeshIdsRef.current = ids;
    setSelectedMeshIds(ids);
  };
  const selectCommandCurves = (ids: string[]) => {
    clearCommandFace();
    selectedCurveIdsRef.current = ids;
    setSelectedCurveIds(ids);
  };
  const readMeshScope = () => ({
    session:documentStore.session, revision:documentStore.revision,
    selectedMeshIds:selectedMeshIdsRef.current, sceneMeshes:sceneMeshesRef.current,
    layers:layersRef.current, activeLayer:activeLayerRef.current, archPropsMap:archPropsMapRef.current,
    mixed:Boolean(groupEditCtxRef.current || selectedCurveIdsRef.current.length || subObjectRef.current ||
      nativeSubDSelectionRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
      selectedClippingSectionIdRef.current || interactiveSessionRef.current),
    blocked:new Set([...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current,...lockedMeshIdsRef.current,
      ...(name==="MoveSubDGuarded" || name==="CheckSubDCurtain" ? [] : subdCagesRef.current.keys())]),
    groups:groupsRef.current, instances:blockInstancesRef.current,
    history:historyLinksRef.current, previews:resultRef.current?.meshes ?? [],
  });
  return { pendingEditCurrent, clearCommandFace, selectCommandMeshes, selectCommandCurves, readMeshScope };
}
