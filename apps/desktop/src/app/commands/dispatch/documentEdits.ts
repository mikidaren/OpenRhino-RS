import type { CommandLog,CommandCommit } from "./commandContracts";
import { joinOpenLines } from "../../rhino/ordinaryCurveEdits";
import { stageBlockDefinitionEdit } from "../../blockDefinitionEdit";
import { stageBlockDeletion } from "../../blockDeletion";
import { removeDeletedGroupMembers } from "../../groupDeletion";
import { stageOrdinaryDelete } from "../../ordinaryDeleteGuard";
import { formatMeasurement } from "../../../core/measurement";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { SceneLight } from "../../../viewport/lights";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { RhinoOptionsState,CurveData,TriMeshData } from "../../../types/blueprint";
import type { DraftingAnnotation } from "../../../viewport/drafting";
import type { LayerState } from "../../types";
import type { ObjectGroup,BlockDef,BlockInstance } from "../../appHelpers";

export interface DocumentEditsPorts {
  setSceneLights: React.Dispatch<React.SetStateAction<SceneLight[]>>;
  setSelectedLightId: React.Dispatch<React.SetStateAction<string | null>>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneCurvesRef: { readonly current: CurveData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  deletedMeshIdsRef: { readonly current: string[]; };
  setAnnotations: React.Dispatch<React.SetStateAction<DraftingAnnotation[]>>;
  setSelectedAnnotationId: React.Dispatch<React.SetStateAction<string | null>>;
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  annotationsRef: React.MutableRefObject<DraftingAnnotation[]>;
  sceneLightsRef: React.MutableRefObject<SceneLight[]>;
  selectedLightIdRef: React.MutableRefObject<string | null>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  blocksRef: React.MutableRefObject<BlockDef[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  historyLinksRef: React.MutableRefObject<Map<string, string>>;
  log: CommandLog;
  pushHistory: () => void;
  commit: CommandCommit;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  clipboardCut?: (meshes: TriMeshData[], curves: CurveData[]) => (() => void) | undefined;
  canCutSceneObjects?: (ids: ReadonlySet<string>) => boolean;
  doUndo: () => void;
  doRedo: () => void;
  resolveSelectedCurves: () => CurveData[];
}
export interface DocumentEditsInput {
  name: string;
}

export function routeDocumentEdits(ports: DocumentEditsPorts, input: DocumentEditsInput): CommandRouteResult {
  const {
    setSceneLights, setSelectedLightId, groupEditCtxRef, rhinoOptionsRef, sceneCurvesRef,
    hiddenMeshIdsRef, hiddenCurveIdsRef, sceneMeshesRef, deletedMeshIdsRef, setAnnotations,
    setSelectedAnnotationId, lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef,
    lockedCurveIdsRef, layersRef, annotationsRef, sceneLightsRef, selectedLightIdRef,
    selectedAnnotationIdRef, groupsRef, blocksRef, blockInstancesRef, historyLinksRef, log, pushHistory, commit,
    refuseRectangleLegacyEdit, doUndo, doRedo, resolveSelectedCurves,
  } = ports;
  const { name } = input;
  /* ---- Undo / Redo ---- */
  if (name === "Undo") {
    doUndo();
    return;
  }
  if (name === "Redo") {
    doRedo();
    return;
  }

  if (name === "Cut") {
    const meshIds = new Set(selectedMeshIdsRef.current), curveIds = new Set(selectedCurveIdsRef.current);
    const ids = new Set([...meshIds, ...curveIds]);
    if (!ids.size || refuseRectangleLegacyEdit(name,[...ids])) {
      if (!ids.size) log("info","Cut: select editable objects first.");
      return;
    }
    const meshes = sceneMeshesRef.current.filter(m=>meshIds.has(m.id));
    const curves = sceneCurvesRef.current.filter(c=>c.id && curveIds.has(c.id));
    const editable = stageOrdinaryDelete(ids, {
      hiddenMeshIds:hiddenMeshIdsRef.current, lockedMeshIds:lockedMeshIdsRef.current,
      hiddenCurveIds:hiddenCurveIdsRef.current, lockedCurveIds:lockedCurveIdsRef.current,
      layers:layersRef.current,
    });
    if (!ports.clipboardCut || !ports.canCutSceneObjects?.(ids) || !editable.ok ||
        meshes.length !== meshIds.size || curves.length !== curveIds.size || ids.size !== meshIds.size + curveIds.size ||
        meshes.some(m=>!!m.bakeSource) || groupEditCtxRef.current || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
        groupsRef.current.some(g=>g.ids.some(id=>ids.has(id))) ||
        blocksRef.current.some(b=>b.meshes.some(m=>ids.has(m.id)) || b.curves.some(c=>c.id && ids.has(c.id))) ||
        blockInstancesRef.current.some(b=>b.objectIds.some(id=>ids.has(id))) ||
        [...historyLinksRef.current].some(([a,b])=>ids.has(a)||ids.has(b))) {
      log("error","Cut: only independently editable scene objects can be cut. No geometry or clipboard changed.");
      return;
    }
    const publish = ports.clipboardCut(meshes,curves);
    if (!publish) return;
    if (!commit({
      sceneMeshes:sceneMeshesRef.current.filter(m=>!meshIds.has(m.id)),
      sceneCurves:sceneCurvesRef.current.filter(c=>!c.id||!curveIds.has(c.id)),
      deletedMeshIds:[...new Set([...deletedMeshIdsRef.current,...meshIds])],
      selectedMeshIds:[],selectedCurveIds:[],
    })) return;
    publish();
    log("result",`Cut: ${ids.size} object(s) moved to the model clipboard. Undo restores the originals.`);
    return;
  }

  /* ---- Join ---- */
  if (name === "Join") {
    const ids = selectedCurveIdsRef.current;
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (ids.length && selectedMeshIdsRef.current.length) {
      log("error", zh ? "Join：请勿混选曲线和网格。" : "Join: do not mix curves and meshes.");
      return;
    }
    if (selectedMeshIdsRef.current.length) {
      log("info", zh ? "Join 仅连接曲线。实体合并请对精确实体使用 BooleanUnion。普通网格未修改。"
        : "Join connects curves only. Use BooleanUnion for exact solids. Meshes were not changed.");
      return;
    }
    const curves = resolveSelectedCurves();
    const blocked = ids.length !== 2 || groupEditCtxRef.current ||
      groupsRef.current.some(g => g.ids.some(id => ids.includes(id))) ||
      blockInstancesRef.current.some(b => b.objectIds.some(id => ids.includes(id))) ||
      [...historyLinksRef.current].some(([a,b]) => ids.includes(a) || ids.includes(b)) ||
      curves.some(c => layersRef.current.some(l => l.name === c.layer && (l.layerLocked || l.layerHidden)));
    const result = blocked ? null : joinOpenLines(sceneCurvesRef.current, curves, ids);
    if (result?.status === "ok") {
      if (!commit({ sceneCurves: result.curves, selectedCurveIds: [result.id] })) return;
      log("result", zh ? "Join：已连接两条曲线。" : "Join: joined two curves.");
    } else if (result?.status === "gap") {
      const distance = formatMeasurement(result.distance, 1, rhinoOptionsRef.current.units);
      log("error", zh ? `Join：端点间距 ${distance}，请先捕捉到同一点。` :
        `Join: endpoint gap ${distance}. Snap endpoints together first.`);
    } else {
      log("error", zh ? "Join：请选择两条仅有一个公共端点的独立开放直线或折线。" :
        "Join: select two independent open lines or polylines sharing one endpoint.");
    }
    return;
  }

  /* ---- Delete ---- */
  if (name === "Delete") {
    const selected = selectedMeshIdsRef.current;
    if (refuseRectangleLegacyEdit(name,selected)) return;
    const selectedCurves = selectedCurveIdsRef.current;
    const selectedIds = new Set([...selected,...selectedCurves]);
    const availability = stageOrdinaryDelete(selectedIds,{
      hiddenMeshIds:hiddenMeshIdsRef.current, lockedMeshIds:lockedMeshIdsRef.current,
      hiddenCurveIds:hiddenCurveIdsRef.current, lockedCurveIds:lockedCurveIdsRef.current,
      layers:layersRef.current,
    });
    if (!availability.ok) {
      log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
        ? "Delete：选区中有隐藏或锁定对象。未删除任何对象，请重新选择可编辑对象。"
        : "Delete: selection contains hidden or locked objects. Nothing was deleted. Reselect editable objects.");
      return;
    }
    const edit = groupEditCtxRef.current;
    if (edit?.kind === "block" && selectedIds.size) {
      if (![...selectedIds].every(id=>edit.memberIds.includes(id))) return;
      const scene = {sceneMeshes:sceneMeshesRef.current,sceneCurves:sceneCurvesRef.current,
        blocks:blocksRef.current,blockInstances:blockInstancesRef.current};
      const draft = stageBlockDefinitionEdit(scene,edit.instanceId,{
        sceneMeshes:scene.sceneMeshes.filter(m=>!selectedIds.has(m.id)),
        sceneCurves:scene.sceneCurves.filter(c=>!c.id||!selectedIds.has(c.id)),
      },availability.unavailable);
      if (!draft) {log("error","BlockEdit: remove only editable members and leave at least one in the definition.");return;}
      if (commit({...draft.patch,groups:removeDeletedGroupMembers(groupsRef.current,draft.deleted),
        selectedMeshIds:[],selectedCurveIds:[]})) log("result","BlockEdit: removed the selected members from every instance.");
      return;
    }
    const blocksBefore = blockInstancesRef.current;
    const deletion = stageBlockDeletion(blocksBefore, selectedIds, availability.unavailable);
    if (!deletion.ok) {
      log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
        ? "Delete：请选中完整且未锁定、未隐藏的图块。未删除任何对象。"
        : "Delete: select a complete, unlocked and visible block. Nothing was deleted.");
      return;
    }
    const selectedLight = selectedLightIdRef.current;
    const selectedAnnotation = selectedAnnotationIdRef.current;
    if (selectedLight) {
      const light=sceneLightsRef.current.find(l=>l.id===selectedLight);
      if(!light||light.hidden||light.locked||layersRef.current.some(l=>l.name===(light.layer??"Default")&&(l.layerHidden||l.layerLocked)))return;
      if(commit({sceneLights:sceneLightsRef.current.filter(l=>l.id!==selectedLight)})){
        selectedLightIdRef.current=null;setSelectedLightId(null);
        log("result","Delete: removed light. Undo (Ctrl+Z) restores it.");
      }
      return; // Never combine an auxiliary light ID with the geometric Delete route.
    }
    if (selectedAnnotation) {
      pushHistory();
      const nextAnnotations = annotationsRef.current.filter((a) => a.id !== selectedAnnotation);
      annotationsRef.current = nextAnnotations;
      setAnnotations(nextAnnotations);
      selectedAnnotationIdRef.current = null;
      setSelectedAnnotationId(null);
      log("result", "Delete: removed annotation. Undo (Ctrl+Z) restores it.");
    }
    if (selected.length === 0 && selectedCurves.length === 0) {
      if (!selectedLight && !selectedAnnotation) log("error", "Delete: nothing selected.");
      return;
    }
    const selSet = new Set(selected);
    const curveSet = new Set(selectedCurves);
    const nextScene = sceneMeshesRef.current.filter((m) => !selSet.has(m.id));
    const nextDeleted = Array.from(new Set([...deletedMeshIdsRef.current, ...selected]));
    const beforeGroups = groupsRef.current;
    const nextGroups = removeDeletedGroupMembers(beforeGroups, new Set([...selSet,...curveSet]));
    if (!commit({
      sceneMeshes: nextScene,
      sceneCurves: sceneCurvesRef.current.filter((c) => !curveSet.has(c.id ?? "")),
      deletedMeshIds: nextDeleted,
      ...(deletion.instances !== blocksBefore ? {blockInstances:deletion.instances} : {}),
      ...(nextGroups !== beforeGroups ? {groups:nextGroups} : {}),
      selectedMeshIds: [],
      selectedCurveIds: [],
    })) return;
    log("result", `Delete: removed ${selected.length + selectedCurves.length} object(s). Undo (Ctrl+Z) restores them.`);
    return;
  }
  return NEXT_COMMAND;
}
