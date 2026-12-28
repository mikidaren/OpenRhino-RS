import { useCallback, useRef } from "react";
import { resolveDoubleClickTarget, type GroupEditContext } from "../rhino/groupEdit";
import type { GroupBlockController } from "./useGroupBlockController";
import { planGroupEditEntrySelection } from "./groupEditSelection";

type Scene = Parameters<typeof planGroupEditEntrySelection>[1];
type Relations = Pick<GroupBlockController, "groupEditCtxRef" | "setGroupEditCtx" | "groupsRef" |
  "blockInstancesRef" | "blockObjectMapRef">;
type EditTarget = Exclude<GroupEditContext, null>;

/** Resolve the inspector against live relations, including after Undo and Redo. */
export function groupInspectorSummary(relations: Relations, ids: readonly string[]) {
  const groups = relations.groupsRef.current, instances = relations.blockInstancesRef.current;
  const group = ids.length > 0 && !relations.groupEditCtxRef.current
    ? groups.find(g => ids.every(id => g.ids.includes(id))) : undefined;
  const owner = (id: string) => relations.blockObjectMapRef.current.get(id);
  const mapped = ids.map(owner);
  const instanceId = !relations.groupEditCtxRef.current && mapped[0] && mapped.every(id => id === mapped[0]) ? mapped[0] : undefined;
  const instance = instanceId ? instances.find(b => b.id === instanceId) : undefined;
  return {
    selectedGroupForInspector: group ? {name: group.name, memberCount: group.ids.length} : null,
    selectedBlockForInspector: instance ? {
      name: instance.blockName, instanceId: instance.id,
      instanceCount: instances.filter(b => b.blockName === instance.blockName).length,
      memberCount: instance.objectIds.length,
    } : null,
  };
}

export function useGroupEditGestures(
  {groupEditCtxRef, setGroupEditCtx, groupsRef, blockInstancesRef}: Relations,
  readScene: () => Scene,
  select: (meshIds: string[], curveIds: string[]) => void,
  clearSubObject: () => void,
  log: (kind: "result", text: string) => void,
) {
  const sketchupGroupEdit = useRef(false);
  const handleExitGroupEdit = useCallback(() => {
    const current = groupEditCtxRef.current;
    if (current?.parent) {
      const parent = current.parent;
      groupEditCtxRef.current = parent;
      setGroupEditCtx(parent);
      select([], []);
      clearSubObject();
      return;
    }
    if (current) {
      select([], []);
      clearSubObject();
    }
    sketchupGroupEdit.current = false;
    groupEditCtxRef.current = null;
    setGroupEditCtx(null);
  }, [groupEditCtxRef, setGroupEditCtx, select, clearSubObject]);

  const enter = useCallback((target: EditTarget) => {
    const scene = readScene();
    groupEditCtxRef.current = target;
    setGroupEditCtx(target);
    if (target.kind === "group") {
      const editable = planGroupEditEntrySelection(target.memberIds, scene);
      select(editable.selectedMeshIds, editable.selectedCurveIds);
    } else {
      const meshIds = new Set(scene.meshes.map(m => m.id));
      const curveIds = new Set(scene.curves.map(c => c.id));
      select(target.memberIds.filter(id => meshIds.has(id)), target.memberIds.filter(id => curveIds.has(id)));
    }
    log("result", `Editing ${target.kind === "group" ? target.name : target.blockName} - double-click empty space or press Esc to exit.`);
  }, [readScene, groupEditCtxRef, setGroupEditCtx, select, log]);

  const handleDoubleClickMesh = useCallback((hit: string | null) => {
    const next = resolveDoubleClickTarget(hit, groupsRef.current, blockInstancesRef.current, groupEditCtxRef.current);
    if (next) enter(next);
    else handleExitGroupEdit();
  }, [groupsRef, blockInstancesRef, groupEditCtxRef, enter, handleExitGroupEdit]);

  const enterInspector = useCallback((groupName?: string, instanceId?: string) => {
    const group = groupsRef.current.find(g => g.name === groupName);
    if (group) return enter({kind: "group", name: group.name, memberIds: [...group.ids]});
    const inst = blockInstancesRef.current.find(b => b.id === instanceId);
    if (inst) enter({kind: "block", instanceId: inst.id, blockName: inst.blockName, memberIds: [...inst.objectIds]});
  }, [groupsRef, blockInstancesRef, enter]);
  return {sketchupGroupEdit, handleExitGroupEdit, handleDoubleClickMesh, enterInspector};
}

type Read<T> = {readonly current:T};
type Mutable<T> = {current:T};
type AppBindings = {
  allMeshesNow:()=>Scene["meshes"]; sceneCurvesRef:Read<Scene["curves"]>;
  hiddenMeshIdsRef:Read<string[]>; lockedMeshIdsRef:Read<string[]>; deletedMeshIdsRef:Read<string[]>;
  hiddenCurveIdsRef:Read<string[]>; lockedCurveIdsRef:Read<string[]>;
  selectedMeshIdsRef:Mutable<string[]>; selectedCurveIdsRef:Mutable<string[]>;
  setSelectedMeshIds:(ids:string[])=>void; setSelectedCurveIds:(ids:string[])=>void;
};
export function useGroupEditAppBindings(relations:Relations, bindings:AppBindings,
  clear:()=>void, log:(kind:"result",text:string)=>void) {
  const {allMeshesNow,sceneCurvesRef,hiddenMeshIdsRef,lockedMeshIdsRef,deletedMeshIdsRef,hiddenCurveIdsRef,
    lockedCurveIdsRef,selectedMeshIdsRef,selectedCurveIdsRef,setSelectedMeshIds,setSelectedCurveIds}=bindings;
  const read=useCallback(()=>({meshes:allMeshesNow(),curves:sceneCurvesRef.current,
    hiddenMeshes:hiddenMeshIdsRef.current,lockedMeshes:lockedMeshIdsRef.current,deletedMeshes:deletedMeshIdsRef.current,
    hiddenCurves:hiddenCurveIdsRef.current,lockedCurves:lockedCurveIdsRef.current}),[allMeshesNow,sceneCurvesRef,
    hiddenMeshIdsRef,lockedMeshIdsRef,deletedMeshIdsRef,hiddenCurveIdsRef,lockedCurveIdsRef]);
  const select=useCallback((meshes:string[],curves:string[])=>{
    selectedMeshIdsRef.current=meshes;selectedCurveIdsRef.current=curves;
    setSelectedMeshIds(meshes);setSelectedCurveIds(curves);
  },[selectedMeshIdsRef,selectedCurveIdsRef,setSelectedMeshIds,setSelectedCurveIds]);
  return useGroupEditGestures(relations,read,select,clear,log);
}
