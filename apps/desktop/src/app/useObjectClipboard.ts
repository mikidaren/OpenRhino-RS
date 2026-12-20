import { useCallback } from "react";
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
  groupBlock: GroupBlockController;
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
  documentStore, groupBlock, sceneMeshesRef, sceneCurvesRef, archPropsMapRef, activeLayerRef,
  hiddenMeshIdsRef, selectedMeshIdsRef, lastCreatedIdsRef, subdCagesRef, resolveSelected,
  resolveSelectedCurves, refuseRectangleLegacyEdit, bakeTransformed, commit, uniqueCurveName, uniqueMeshName, log,
}: ClipboardPorts) {
  const {clipboardRef, clipboardBlockLinksRef, clipboardOwnerRef, blockInstancesRef, blockObjectMapRef} = groupBlock;
  const session = documentStore.session;
  /* Ctrl+V / Ctrl+D: duplicate the mesh+curve selection as a translated copy. */
  const offsetCopySelection = useCallback(
    (delta: Pt, label: string) => {
      if (documentStore.session !== session) return;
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
      if (!commit({
        subdCages: stageAffineSubDCages(subdCagesRef.current, meshes, baked.newIds, { translate: delta }),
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
    if(refuseRectangleLegacyEdit("Copy",selectedMeshIdsRef.current)) return;
    const meshes = resolveSelected();
    const curves = resolveSelectedCurves();
    if (meshes.length === 0 && curves.length === 0) {
      log("error", "Copy: nothing selected — click objects in the viewport first.");
      return;
    }
    clipboardOwnerRef.current = session;
    clipboardRef.current = { meshes: meshes.map((m) => clone(m)), curves: curves.map((c) => clone(c)) };
    /* P-3D: remember which copied objects belong to a linked BlockInstance. */
    const links = new Map<string, (typeof clipboardBlockLinksRef.current)[number]>();
    const noteBlockLink = (id: string, kind: "mesh" | "curve"): void => {
      const instanceId = blockObjectMapRef.current.get(id);
      if (!instanceId) return;
      const inst = blockInstancesRef.current.find((b) => b.id === instanceId);
      if (!inst) return;
      const entry = links.get(inst.id) ?? {
        blockName: inst.blockName,
        insertion: [...inst.insertion] as Pt,
        scale: inst.scale,
        angleDeg: inst.angleDeg,
        meshIds: [],
        curveIds: [],
      };
      if (kind === "mesh") entry.meshIds.push(id);
      else entry.curveIds.push(id);
      links.set(inst.id, entry);
    };
    for (const m of meshes) noteBlockLink(m.id, "mesh");
    for (const c of curves) if (c.id) noteBlockLink(c.id, "curve");
    clipboardBlockLinksRef.current = [...links.values()];
    log(
      "result",
      `Copy: ${meshes.length} object(s) / ${curves.length} curve(s) copied — Ctrl+V pastes an offset copy.`,
    );
  }, [log, refuseRectangleLegacyEdit, resolveSelected, resolveSelectedCurves, documentStore, session]);

  const pasteClipboard = useCallback(() => {
    if (documentStore.session !== session) return;
    const { meshes, curves } = clipboardRef.current;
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
    // A new drawing may have a different definition under the same name.
    // Geometry travels between drawings; instance identity may not.
    if (clipboardOwnerRef.current === session && clipboardBlockLinksRef.current.length) {
      for (const link of clipboardBlockLinksRef.current) {
        const linkedIds = [
          ...link.meshIds.map((id) => meshIdMap.get(id)).filter((id): id is string => Boolean(id)),
          ...link.curveIds.map((id) => curveIdMap.get(id)).filter((id): id is string => Boolean(id)),
        ];
        if (linkedIds.length === 0) continue;
        const instance: BlockInstance = {
          id: uid("blk"),
          blockName: link.blockName,
          insertion: [
            link.insertion[0] + delta[0],
            link.insertion[1] + delta[1],
            link.insertion[2] + delta[2],
          ],
          scale: link.scale,
          angleDeg: link.angleDeg,
          objectIds: linkedIds,
        };
        linkedInstances.push(instance);
      }
    }
    const nextArch = { ...archPropsMapRef.current };
    for (const id of newIds) nextArch[id] = defaultArchProps(nextScene.find((m) => m.id === id));
    if (!commit({
      ...(linkedInstances.length ? {blockInstances: [...blockInstancesRef.current, ...linkedInstances]} : {}),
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
  return { offsetCopySelection, copySelectionToClipboard, pasteClipboard };
}
