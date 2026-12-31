import { copiedArchProps } from "./copiedArchProps";
import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import { cloneCopiedGroups } from "./groupCopy";
import { useCallback,useRef } from "react";
import type {DraftingAnnotation} from "../viewport/drafting";
import {translateAnnotation} from "./auxiliaryObjectEdit";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { defaultArchProps } from "../rhino/arch";
import { transformMeshLocal } from "../api/bridge";
import { curveTransform } from "./curveAffine";
import { clone, fmtVec, uid } from "./sceneHelpers";
import { stageAffineSubDCages } from "./affineSubDCages";
import type { BlockInstance } from "./appHelpers";
import type { DocSnapshot, Pt } from "./types";
import type { GroupBlockController } from "./useGroupBlockController";
import type { SubDCage } from "../core/geometry/subd";

type Live<T> = {current: T};
type ClipboardPorts = {
  documentStore: {readonly session: object};
  isExactDocument?: () => boolean;
  groupBlock: GroupBlockController;
  annotationsRef?:Live<DraftingAnnotation[]>; selectedAnnotationIdRef?:Live<string|null>; selectAnnotation?:(id:string|null)=>void;
  exactClipboard?: {
    copy(): boolean;
    paste(delta?: Pt): boolean;
    duplicate(delta?: Pt): boolean;
  };
  sceneMeshesRef: Live<TriMeshData[]>; sceneCurvesRef: Live<CurveData[]>;
  archPropsMapRef: Live<DocSnapshot["archPropsMap"]>; activeLayerRef: Live<string>;
  hiddenMeshIdsRef: Live<string[]>; selectedMeshIdsRef: Live<string[]>; lastCreatedIdsRef: Live<string[]>;
  subdCagesRef: Live<Map<string, SubDCage>>;
  resolveSelected(): TriMeshData[]; resolveSelectedCurves(): CurveData[];
  refuseRectangleLegacyEdit(command: string, ids: readonly string[]): boolean;
  bakeTransformed(sources: TriMeshData[], transform: (mesh: TriMeshData) => TriMeshData, mode: "copy"):
    {sceneMeshes: TriMeshData[]; hiddenMeshIds: string[]; newIds: string[]};
  commit(patch: Partial<DocSnapshot>): boolean;
  uniqueCurveName(base: string): string; uniqueMeshName(base: string): string;
  log(kind: "info" | "result" | "error", text: string): void;
};

/** Capture the destination session at render, not when a deferred input callback resumes.
 * One successful scene transaction publishes both geometry and block ownership. */
export function useObjectClipboard({
  documentStore, isExactDocument, groupBlock, exactClipboard, annotationsRef,selectedAnnotationIdRef,selectAnnotation,sceneMeshesRef, sceneCurvesRef, archPropsMapRef, activeLayerRef,
  hiddenMeshIdsRef, selectedMeshIdsRef, lastCreatedIdsRef, subdCagesRef, resolveSelected,
  resolveSelectedCurves, refuseRectangleLegacyEdit, bakeTransformed, commit, uniqueCurveName, uniqueMeshName, log,
}: ClipboardPorts) {
  const {clipboardRef, clipboardBlockLinksRef, clipboardGroupLinksRef, clipboardOwnerRef, blockInstancesRef, blocksRef, groupsRef, groupEditCtxRef} = groupBlock;
  const session = documentStore.session;
  const annotationClipboard=useRef<DraftingAnnotation[]>([]);
  const selectedAnnotations=()=>annotationsRef?.current.filter(a=>a.id===selectedAnnotationIdRef?.current||a.selected)??[];
  const pasteAnnotations=(source:readonly DraftingAnnotation[],delta:Pt)=>{
    if(!annotationsRef||!source.length)return false;
    const copies=source.map(a=>({...translateAnnotation(clone(a),delta),id:uid("anno"),selected:source.length>1}));
    if(commit({annotations:[...annotationsRef.current.map(a=>a.selected?{...a,selected:false}:a),...copies]})){selectAnnotation?.(copies.length===1?copies[0].id:null);log("result",`Copied ${copies.length} annotation(s).`);}
    return true;
  };
  /* Ctrl+V / Ctrl+D: duplicate the mesh+curve selection as a translated copy. */
  const offsetCopySelection = useCallback(
    (delta: Pt, label: string) => {
      if (documentStore.session !== session) return;
      if(pasteAnnotations(selectedAnnotations(),delta))return;
      if (exactClipboard?.duplicate(delta) || isExactDocument?.()) return;
      if(refuseRectangleLegacyEdit(label,selectedMeshIdsRef.current)) return;
      const meshes = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
      const curves = resolveSelectedCurves();
      if (meshes.length === 0 && curves.length === 0) {
        log("error", `${label}: nothing selected — click objects in the viewport first.`);
        return;
      }
      const baked = bakeTransformed(meshes, (m) => transformMeshLocal(m, { translate: delta }), "copy");
      const nextCurves = [...sceneCurvesRef.current];
      const newCurveIds: string[] = [];
      for (const curve of curves) {
        const transformed = curveTransform(curve, { translate: delta });
        transformed.id = uid("crv");
        transformed.name = `${curve.name || "Curve"}_Copy`;
        transformed.layer = curve.layer || activeLayerRef.current;
        nextCurves.push(transformed);
        newCurveIds.push(transformed.id as string);
      }
      const copies = new Map<string, string>();
      meshes.forEach((m, i) => { if (baked.newIds[i]) copies.set(m.id, baked.newIds[i]); });
      curves.forEach((c, i) => { if (c.id && newCurveIds[i]) copies.set(c.id, newCurveIds[i]); });
      const linkedBlocks = blockInstancesRef.current.flatMap(inst => {
        const ids = inst.objectIds.map(id => copies.get(id)).filter((id): id is string => !!id);
        return ids.length && ids.length === inst.objectIds.length
          ? [{...bindBlockInstanceSlots(inst, uid("blk"), ids),
              insertion: [inst.insertion[0] + delta[0], inst.insertion[1] + delta[1], inst.insertion[2] + delta[2]] as Pt}]
          : [];
      });
      const edit = groupEditCtxRef.current;
      const nextGroups = cloneCopiedGroups(groupsRef.current, copies, edit?.kind === "group" ? edit.name : undefined);
      if (!commit({
        ...(linkedBlocks.length ? {blockInstances: [...blockInstancesRef.current, ...linkedBlocks]} : {}),
        ...(nextGroups ? {groups: nextGroups} : {}),
        subdCages: stageAffineSubDCages(subdCagesRef.current, meshes, baked.newIds, { translate: delta }),
        archPropsMap: copiedArchProps(archPropsMapRef.current, meshes, baked.newIds),
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        sceneCurves: nextCurves,
        selectedMeshIds: baked.newIds,
        selectedCurveIds: newCurveIds,
      })) return;
      lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
      log(
        "result",
        `${label}: duplicated ${meshes.length + curves.length} object(s) ${fmtVec(delta)} away.`,
      );
    },
    [bakeTransformed, commit, log, refuseRectangleLegacyEdit, resolveSelected, resolveSelectedCurves, documentStore, session],
  );

  const copySelectionToClipboard = useCallback(() => {
    if (documentStore.session !== session) return;
    const picked=selectedAnnotations();
    if(picked.length){annotationClipboard.current=picked.map(clone);log("result",`Copied ${picked.length} annotation(s).`);return;}
    annotationClipboard.current=[];
    if (exactClipboard?.copy() || isExactDocument?.()) return;
    if(refuseRectangleLegacyEdit("Copy",selectedMeshIdsRef.current)) return;
    const meshes = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
    const curves = resolveSelectedCurves();
    if (meshes.length === 0 && curves.length === 0) {
      log("error", "Copy: nothing selected — click objects in the viewport first.");
      return;
    }
    clipboardOwnerRef.current = session;
    clipboardRef.current = { meshes: meshes.map((m) => clone(m)), curves: curves.map((c) => clone(c)) };
    /* P-3D: remember which copied objects belong to a linked BlockInstance. */
    const selected = new Set([...meshes.map(m => m.id), ...curves.map(c => c.id)]);
    clipboardBlockLinksRef.current = blockInstancesRef.current.flatMap(inst =>
      inst.objectIds.length && inst.objectIds.every(id => selected.has(id))
        ? [{instanceId: inst.id, blockName: inst.blockName, objectIds: [...inst.objectIds],
            insertion: [...inst.insertion] as Pt, scale: inst.scale, angleDeg: inst.angleDeg}]
        : []);
    clipboardGroupLinksRef.current = groupsRef.current
      .filter(g => g.ids.length > 0 && g.ids.every(id => selected.has(id)))
      .map(g => ({name: g.name, ids: [...g.ids]}));
    log(
      "result",
      `Copy: ${meshes.length} object(s) / ${curves.length} curve(s) copied — Ctrl+V pastes an offset copy.`,
    );
  }, [log, refuseRectangleLegacyEdit, resolveSelected, resolveSelectedCurves, documentStore, session]);

  const stageCutClipboard = useCallback((meshes:TriMeshData[],curves:CurveData[]) => {
    if (documentStore.session !== session) return;
    const staged = {meshes:meshes.map(clone),curves:curves.map(clone)};
    return () => {
      if (documentStore.session !== session) return;
      annotationClipboard.current=[];
      clipboardOwnerRef.current = session;
      clipboardRef.current = staged;
      clipboardBlockLinksRef.current = [];
      clipboardGroupLinksRef.current = [];
    };
  },[documentStore,session,clipboardOwnerRef,clipboardRef,clipboardBlockLinksRef]);

  const pasteClipboard = useCallback(() => {
    if (documentStore.session !== session) return;
    if(pasteAnnotations(annotationClipboard.current,[.1,0,0]))return;
    if (exactClipboard?.paste() || isExactDocument?.()) return;
    const saved = clipboardRef.current;
    const liveLinks = clipboardOwnerRef.current === session ? clipboardBlockLinksRef.current.flatMap(link => {
      const live = blockInstancesRef.current.find(inst => inst.id === link.instanceId && inst.blockName === link.blockName);
      if (!live || !blocksRef.current.some(def => def.name === live.blockName)) return [];
      const found = live.objectIds.filter(id=>sceneMeshesRef.current.some(m=>m.id===id)||sceneCurvesRef.current.some(c=>c.id===id));
      return found.length === live.objectIds.length && found.length ? [{link,live}] : [];
    }) : [];
    const replace = new Set(liveLinks.flatMap(({link})=>link.objectIds));
    const copied = new Set(liveLinks.flatMap(({live})=>live.objectIds));
    const meshes = [...saved.meshes.filter(m=>!replace.has(m.id)),...sceneMeshesRef.current.filter(m=>copied.has(m.id))];
    const curves = [...saved.curves.filter(c=>!c.id||!replace.has(c.id)),...sceneCurvesRef.current.filter(c=>!!c.id&&copied.has(c.id))];
    if (meshes.length === 0 && curves.length === 0) {
      log("info", "Paste: the clipboard is empty — select objects and press Ctrl+C first.");
      return;
    }
    const delta: Pt = [10, 0, 0];
    const nextScene = [...sceneMeshesRef.current];
    const newIds: string[] = [];
    const meshIdMap = new Map<string, string>();
    for (const source of meshes) {
      const copy = clone(source);
      copy.id = uid("mesh");
      copy.name = uniqueMeshName(`${source.name || "Object"}_Copy`);
      copy.layer = source.layer || activeLayerRef.current;
      copy.positions = copy.positions.map((p) => [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]]);
      /* `edges` is a FLAT array of points (consecutive pairs = one edge). */
      copy.edges = copy.edges.map((p) => [
        p[0] + delta[0],
        p[1] + delta[1],
        p[2] + delta[2],
      ]);
      nextScene.push(copy);
      newIds.push(copy.id);
      meshIdMap.set(source.id, copy.id);
    }
    const nextCurves = [...sceneCurvesRef.current];
    const newCurveIds: string[] = [];
    const curveIdMap = new Map<string, string>();
    for (const source of curves) {
      const moved = curveTransform(source, { translate: delta });
      moved.id = uid("crv");
      moved.name = uniqueCurveName(`${source.name || "Curve"}_Copy`);
      moved.layer = source.layer || activeLayerRef.current;
      nextCurves.push(moved);
      newCurveIds.push(moved.id as string);
      if (source.id) curveIdMap.set(source.id, moved.id as string);
    }
    /* P-3D: re-link pasted block members as new BlockInstances. */
    const linkedInstances: BlockInstance[] = [];
    for (const {live} of liveLinks) {
      const linkedIds=live.objectIds.map(id=>meshIdMap.get(id)??curveIdMap.get(id));
      if (linkedIds.some(id=>!id)) continue;
      const instance:BlockInstance={...bindBlockInstanceSlots(live,uid("blk"),linkedIds as string[]),
        insertion:[live.insertion[0]+delta[0],live.insertion[1]+delta[1],live.insertion[2]+delta[2]]};
      linkedInstances.push(instance);
    }
    const idMap = new Map<string, string>();
    for (const [k, v] of meshIdMap) idMap.set(k, v);
    for (const [k, v] of curveIdMap) idMap.set(k, v);
    const savedGroups = clipboardOwnerRef.current === session ? clipboardGroupLinksRef.current : [];
    const edit = groupEditCtxRef.current;
    const activeEditGroupName = edit?.kind === "group" ? edit.name : undefined;
    const baseGroups = groupsRef.current;
    const copiedFromLive = cloneCopiedGroups(baseGroups, idMap, activeEditGroupName);
    const missingSaved = savedGroups.filter(sg => !baseGroups.some(eg => eg.name === sg.name && eg.ids.length === sg.ids.length && eg.ids.every((id, i) => id === sg.ids[i])));
    const clonedMissing = missingSaved.length ? cloneCopiedGroups(missingSaved, idMap)?.slice(missingSaved.length) ?? [] : [];
    const nextGroups = copiedFromLive || clonedMissing.length
      ? [...(copiedFromLive ?? baseGroups), ...clonedMissing]
      : undefined;
    const nextArch = { ...archPropsMapRef.current };
    for (const id of newIds) nextArch[id] = defaultArchProps(nextScene.find((m) => m.id === id));
    if (!commit({
      ...(linkedInstances.length ? {blockInstances: [...blockInstancesRef.current, ...linkedInstances]} : {}),
      ...(nextGroups ? {groups: nextGroups} : {}),
      sceneMeshes: nextScene,
      sceneCurves: nextCurves,
      selectedMeshIds: newIds,
      selectedCurveIds: newCurveIds,
      archPropsMap: nextArch,
    })) return;
    lastCreatedIdsRef.current = [...newIds, ...newCurveIds];
    log(
      "result",
      `Paste: ${meshes.length} object(s) / ${curves.length} curve(s) pasted with a ${fmtVec(delta)} offset.`,
    );
  }, [commit, log, uniqueCurveName, uniqueMeshName, documentStore, session]);
  return { offsetCopySelection, copySelectionToClipboard, stageCutClipboard, pasteClipboard,hasAnnotationClipboard:()=>annotationClipboard.current.length>0 };
}
