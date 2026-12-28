import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import { useCallback, useMemo, useRef, useState } from "react";
import type { BlockDef, BlockInstance, ObjectGroup } from "./appHelpers";
import type { GroupEditContext } from "../rhino/groupEdit";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { DocSnapshot, Pt } from "./types";
import { propagateBlockAddition } from "../rhino/groupEdit";
import { transformMeshLocal } from "../api/bridge";
import { curveTransform } from "./curveAffine";
import { uid } from "./sceneHelpers";
import type { blockMemberIndex } from "../core/projectRelations";

type ClipboardLink = Pick<BlockInstance, "blockName" | "insertion" | "scale" | "angleDeg"> & {
  objectIds: string[];
  instanceId: string;
};

/** Authoritative live relation indexes. Document commits publish these before notifying
 * subscribers; history restores deliberately end a transient edit context. */
export function useGroupBlockController() {
  const [groups, setGroups] = useState<ObjectGroup[]>([]);
  const [blocks, setBlocks] = useState<BlockDef[]>([]);
  /* Q-22B: group/block double-click edit context (null = not editing). */
  const [groupEditCtx, setGroupEditCtx] = useState<GroupEditContext>(null);
  const groupEditCtxRef = useRef<GroupEditContext>(null);
  groupEditCtxRef.current = groupEditCtx;
  const groupsRef = useRef<ObjectGroup[]>(groups);
  groupsRef.current = groups;
  const blocksRef = useRef<BlockDef[]>(blocks);
  blocksRef.current = blocks;
  const blockInstancesRef = useRef<BlockInstance[]>([]);
  const blockObjectMapRef = useRef<Map<string, string>>(new Map());
  const historyLinksRef = useRef<Map<string, string>>(new Map());
  const clipboardRef = useRef<{ meshes: TriMeshData[]; curves: CurveData[] }>({ meshes: [], curves: [] });
  const clipboardBlockLinksRef = useRef<ClipboardLink[]>([]);
  const clipboardGroupLinksRef = useRef<ObjectGroup[]>([]);
  const clipboardOwnerRef = useRef<object | undefined>(undefined);

  const applyRelations = useCallback((patch: Partial<DocSnapshot>, owners?: ReturnType<typeof blockMemberIndex>) => {
    if (patch.historyLinks !== undefined) historyLinksRef.current = new Map(patch.historyLinks);
    if (patch.groups !== undefined) {
      groupsRef.current = patch.groups;
      setGroups(patch.groups);
    }
    if (patch.blocks !== undefined) {
      blocksRef.current = patch.blocks;
      setBlocks(patch.blocks);
    }
    if (patch.blockInstances && owners) {
      const edit = groupEditCtxRef.current;
      const previous = edit?.kind === "block" ? blockInstancesRef.current.find(i => i.id === edit.instanceId) : undefined;
      blockInstancesRef.current = patch.blockInstances;
      blockObjectMapRef.current = owners;
      const next = previous && patch.blockInstances.find(i => i.id === previous.id);
      if (edit?.kind === "block" && next && (next.objectIds.length !== edit.memberIds.length ||
          next.objectIds.some((id, i) => id !== edit.memberIds[i]))) {
        const updated = {...edit, memberIds: [...next.objectIds]};
        groupEditCtxRef.current = updated;
        setGroupEditCtx(updated);
      }
    }
  }, []);

  const restoreRelations = useCallback((snapshot: Partial<DocSnapshot>, owners: ReturnType<typeof blockMemberIndex>) => {
    applyRelations({ groups: snapshot.groups ?? [], blocks: snapshot.blocks ?? [],
      blockInstances: snapshot.blockInstances ?? [], historyLinks: snapshot.historyLinks ?? [] }, owners);
    groupEditCtxRef.current = null;
    setGroupEditCtx(null);
  }, [applyRelations]);

  /** Project new objects through the edited instance into its definition and siblings.
   * Return an immutable patch for the same transaction that admits the geometry:
   * speculative edits must not poison a rejected commit or its Undo snapshot. */
  const attachAndSyncNewBlockObjects = useCallback((meshes: TriMeshData[], curves: CurveData[]) => {
    const empty = { extraMeshes: [] as TriMeshData[], extraCurves: [] as CurveData[],
      patch: {} as Pick<DocSnapshot, "blocks" | "blockInstances"> };
    const ctx = groupEditCtxRef.current;
    if (ctx?.kind !== "block") return empty;
    const instances = blockInstancesRef.current;
    const edited = instances.find(b => b.id === ctx.instanceId);
    if (!edited) return empty;

    const sibling = propagateBlockAddition(meshes, curves, instances, ctx, uid);
    const newIds = [...meshes.map(m => m.id), ...curves.flatMap(c => c.id ? [c.id] : [])];
    const patch: Pick<DocSnapshot, "blocks" | "blockInstances"> = {
      blockInstances: instances.map(inst => {
        const added = inst === edited ? newIds : sibling.siblingNewIds[inst.id];
        return added?.length ? bindBlockInstanceSlots(inst,inst.id,[...new Set([...inst.objectIds,...added])]) : inst;
      }),
    };
    const def = blocksRef.current.find(b => b.name === edited.blockName);
    if (def) {
      const k = 1 / (edited.scale || 1), [x,y,z] = edited.insertion;
      const placement = {
        scale: [k,k,k] as Pt, rotateDeg: [0,0,-edited.angleDeg] as Pt, pivot: edited.insertion,
        translate: [def.basePoint[0]-x,def.basePoint[1]-y,def.basePoint[2]-z] as Pt,
      };
      patch.blocks = blocksRef.current.map(b => b !== def ? b : {...b,
        meshes: [...b.meshes, ...meshes.map(m => ({...transformMeshLocal(m,placement),id:uid("mesh")}))],
        curves: [...b.curves, ...curves.map(c => ({...curveTransform(c,placement),id:uid("crv")}))],
      });
    }
    return {extraMeshes: sibling.addedMeshes, extraCurves: sibling.addedCurves, patch};
  }, []);

  return useMemo(() => ({ groups, setGroups, blocks, setBlocks, groupEditCtx, setGroupEditCtx,
    groupEditCtxRef, groupsRef, blocksRef, blockInstancesRef, blockObjectMapRef, historyLinksRef,
    clipboardRef, clipboardBlockLinksRef, clipboardGroupLinksRef, clipboardOwnerRef, applyRelations, restoreRelations,
    attachAndSyncNewBlockObjects }), [groups, blocks, groupEditCtx, applyRelations, restoreRelations,
    attachAndSyncNewBlockObjects]);
}

export type GroupBlockController = ReturnType<typeof useGroupBlockController>;
