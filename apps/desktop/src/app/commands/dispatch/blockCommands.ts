import type { CommandLog,CommandCommit } from "./commandContracts";
import { cloneCopiedGroups } from "../../groupCopy";
import { type BlockDef,type BlockInstance,type ObjectGroup } from "../../appHelpers";
import { stageSeparateInsert } from "../../memberInsert";
import { transformMeshLocal } from "../../../api/bridge";
import type { CurveData,TriMeshData } from "../../../types/blueprint";
import type { CurveTransformOptions,Pt } from "../../types";
import { clone,findOptString,fmtVec,uid } from "../../sceneHelpers";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { GroupEditContext } from "../../../rhino/groupEdit";

export interface BlockInstancesPorts {
  enterBlockEdit: (instanceId: string) => void;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  hiddenMeshIdsRef?: { readonly current: string[]; };
  hiddenCurveIdsRef?: { readonly current: string[]; };
  lockedMeshIdsRef?: { readonly current: string[]; };
  lockedCurveIdsRef?: { readonly current: string[]; };
  layersRef?: { readonly current: { layerHidden?: { meshIds?: readonly string[]; curveIds?: readonly string[] }; layerLocked?: { meshIds?: readonly string[]; curveIds?: readonly string[] } }[]; };
  activeLayerRef: React.MutableRefObject<string>;
  blocksRef: React.MutableRefObject<BlockDef[]>;
  groupsRef?: React.MutableRefObject<ObjectGroup[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  blockObjectMapRef: React.MutableRefObject<Map<string, string>>;
  log: CommandLog;
  pushHistory: () => void;
  commit: CommandCommit;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurves: () => CurveData[];
  curveTransform: (c: CurveData, opts: CurveTransformOptions) => CurveData;
  uniqueMeshName: (base: string) => string;
}
export interface BlockInstancesInput {
  name: string;
  targetIds?: readonly string[];
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  applySelection: (meshIds: string[], curveIds: string[], label: string) => void;
}

export function routeBlockInstances(ports: BlockInstancesPorts, input: BlockInstancesInput): CommandRouteResult {
  const {
    enterBlockEdit, groupEditCtxRef, sceneMeshesRef, sceneCurvesRef, selectedMeshIdsRef,
    selectedCurveIdsRef, activeLayerRef, blocksRef, blockInstancesRef, blockObjectMapRef, log,
    pushHistory, commit, refuseRectangleLegacyEdit, allMeshesNow, resolveSelected,
    resolveSelectedCurves, curveTransform, uniqueMeshName,
  } = ports;
  const { name, options, num, vec, applySelection } = input;
  /* ---- Rhino 6 block instances ---- */
  const blockGeometry = (
    def: BlockDef,
    insertion: Pt,
    scale: number,
    angleDeg: number,
  ): { meshes: TriMeshData[]; curves: CurveData[] } => {
    const offset: Pt = [
      insertion[0] - def.basePoint[0],
      insertion[1] - def.basePoint[1],
      insertion[2] - def.basePoint[2],
    ];
    const xformOpts: CurveTransformOptions = {
      translate: offset,
      scale: [scale, scale, scale],
      rotateDeg: [0, 0, angleDeg],
      pivot: def.basePoint,
    };
    return {
      meshes: def.meshes.map((m) => transformMeshLocal(clone(m), xformOpts)),
      curves: def.curves.map((c) => curveTransform(c, xformOpts)),
    };
  };
  if (name === "BlockEdit") {
    const requested = (findOptString(options, ["Name", "Block"]) ?? "").trim().toLowerCase();
    const selected = [...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current];
    const owners = new Set(selected.map(id => blockObjectMapRef.current.get(id)));
    const matchingByName = requested
      ? blockInstancesRef.current.filter(inst => inst.blockName.toLowerCase() === requested)
      : [];
    const chosen = matchingByName.length && requested
      ? [matchingByName.find(inst => owners.has(inst.id)) ?? matchingByName[0]!]
      : blockInstancesRef.current.filter(inst =>
          selected.length ? owners.size === 1 && owners.has(inst.id) : false);
    if (chosen.length !== 1) {
      log("error", "BlockEdit: select one live block instance, then run BlockEdit.");
      return;
    }
    enterBlockEdit(chosen[0]!.id);
    return;
  }
  const insertBlockInstance = (def: BlockDef, insertion: Pt, scale: number, angleDeg: number) => {
    if (!Number.isFinite(scale) || scale <= 0 || !Number.isFinite(angleDeg) || !insertion.every(Number.isFinite)) {
      log("error", "Insert: specify a finite point, positive scale, and finite rotation.");
      return 0;
    }
    const geo = blockGeometry(def, insertion, scale, angleDeg);
    const meshes = geo.meshes.map(m => ({...m, id: uid("mesh")}));
    const curves = geo.curves.map(c => ({...c, id: uid("crv")}));
    const meshIds = meshes.map(m => m.id), curveIds = curves.map(c => c.id);
    const instance: BlockInstance = {
      id:uid("blk"),blockName:def.name,insertion,scale,angleDeg,objectIds:[...meshIds,...curveIds],
    };
    if (!instance.objectIds.length) return 0;
    const idMap = new Map<string, string>();
    def.meshes.forEach((m, i) => { if (meshIds[i]) idMap.set(m.id, meshIds[i]!); });
    def.curves.forEach((c, i) => { if (c.id && curveIds[i]) idMap.set(c.id, curveIds[i]!); });
    const activeName = groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined;
    const nextGroups = ports.groupsRef ? cloneCopiedGroups([...ports.groupsRef.current, ...(def.groups ?? [])], idMap, activeName) : undefined;
    return commit({
      sceneMeshes: [...sceneMeshesRef.current, ...meshes], sceneCurves: [...sceneCurvesRef.current, ...curves],
      blockInstances:[...blockInstancesRef.current,instance], selectedMeshIds:meshIds,selectedCurveIds:curveIds,
      ...(nextGroups ? { groups: nextGroups } : {}),
    }) ? instance.objectIds.length : 0;
  };
  if (name === "Block") {
    const target = input.targetIds && new Set(input.targetIds);
    const sceneSource = resolveSelected().filter(m=>!target||target.has(m.id)).filter((m) =>
      sceneMeshesRef.current.some((s) => s.id === m.id),
    );
    const curveSource = resolveSelectedCurves().filter(c=>!target||!!c.id&&target.has(c.id));
    if (refuseRectangleLegacyEdit(name,sceneSource.map(mesh=>mesh.id))) return;
    if (!sceneSource.length && !curveSource.length) {
      log("error", "Block: select scene mesh/curve objects first (blueprint result objects cannot be blocked).");
      return;
    }
    const basePoint = vec(["BasePoint", "Point", "Base", "Origin"], [0, 0, 0]);
    const requested = (findOptString(options, ["Name"]) ?? "").trim();
    if (groupEditCtxRef.current?.kind === "block" || [...sceneSource, ...curveSource].some(source =>
      !source.id)) {
      log("error", "Block: select valid objects outside block edit mode.");
      return;
    }
    const memberIds = new Set([...sceneSource.map(m => m.id), ...curveSource.map(c => c.id!)]);
    const nestedGroups = (ports.groupsRef?.current ?? [])
      .filter(g => g.ids.length > 0 && g.ids.every(id => memberIds.has(id)))
      .map(g => ({ name: g.name, ids: [...g.ids] }));
    const definitions = blocksRef.current;
    let n = definitions.length + 1;
    const autoName = () => "Block " + String(n).padStart(2, "0");
    while (definitions.some(def => def.name.toLowerCase() === autoName().toLowerCase())) ++n;
    const bname = requested || autoName();
    if (definitions.some(def => def.name.toLowerCase() === bname.toLowerCase())) {
      log("error", "Block: name is already defined. Use BlockEdit to change it.");
      return;
    }
    const def: BlockDef = {name:bname,basePoint,meshes:sceneSource.map(clone),curves:curveSource.map(clone),...(nestedGroups.length?{groups:nestedGroups}:{})};
    const meshIds = sceneSource.map(m => m.id), curveIds = curveSource.map(c => c.id!);
    const instance: BlockInstance = {
      id:uid("blk"),blockName:bname,insertion:[...basePoint],scale:1,angleDeg:0,objectIds:[...meshIds,...curveIds],
    };
    if (!commit({blocks:[...definitions,def],blockInstances:[...blockInstancesRef.current,instance],
      selectedMeshIds:meshIds,selectedCurveIds:curveIds})) return;
    log("result", "Block: defined " + bname + " with " + instance.objectIds.length + " separate members.");
    return;
  }
  if (name === "Insert") {
    const requested = (findOptString(options, ["Name", "Block"]) ?? "").trim();
    const def = requested
      ? blocksRef.current.find((b) => b.name.toLowerCase() === requested.toLowerCase())
      : blocksRef.current[blocksRef.current.length - 1];
    if (!def) {
      log(
        "error",
        `Insert: block not found${requested ? ` “${requested}”` : " (no blocks defined)"} — run Block first or BlockManager to list.`,
      );
      return;
    }
    const point = vec(["Point", "Insertion", "Center", "Origin"], [0, 0, 0]);
    const mode = (findOptString(options, ["Members"]) ?? "Separate").trim().toLowerCase();
    if (mode !== "merged" && mode !== "separate") {
      log("error","Insert: use Members=Merged or Members=Separate."); return;
    }
    if (mode === "separate" && !def.curves.length && def.meshes.length > 1) {
      if (groupEditCtxRef.current?.kind === "block" || blocksRef.current.filter(b=>b.name.toLowerCase()===def.name.toLowerCase()).length !== 1) {
        log("error","Insert: exit block edit mode and select one unambiguous definition."); return;
      }
      const scale = num(["Scale","Factor"],1), angleDeg = num(["Angle","Rotation"],0);
      const world = blockGeometry(def,point,scale,angleDeg).meshes;
      const owner: BlockInstance = {id:uid("blk"),blockName:def.name,insertion:point,
        scale,angleDeg,objectIds:world.map(()=>uid("mesh"))};
      const occupied = new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
        .flatMap(o=>o.id ? [o.id] : []));
      const draft = stageSeparateInsert(def,world,owner,occupied,activeLayerRef.current);
      if (!draft.ok) { log("error","Insert: "+draft.error); return; }
      const idMap = new Map<string, string>();
      def.meshes.forEach((m, i) => { if (draft.owner.objectIds[i]) idMap.set(m.id, draft.owner.objectIds[i]!); });
      const activeName = groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined;
      const nextGroups = ports.groupsRef ? cloneCopiedGroups([...ports.groupsRef.current, ...(def.groups ?? [])], idMap, activeName) : undefined;
      commit({sceneMeshes:[...sceneMeshesRef.current,...draft.meshes],
        blockInstances:[...blockInstancesRef.current,draft.owner],
        selectedMeshIds:draft.owner.objectIds,selectedCurveIds:[],
        ...(nextGroups ? { groups: nextGroups } : {})});
      log("result", "Insert: "+def.name+" ("+draft.meshes.length+" separate mesh members).");
      return;
    }
    if (groupEditCtxRef.current?.kind === "block") { log("error","Insert: exit block edit mode first."); return; }
    const inserted = insertBlockInstance(def, point, num(["Scale", "Factor"], 1), num(["Angle", "Rotation"], 0));
    if (inserted) log("result", `Insert: “${def.name}” at ${fmtVec(point)} (${inserted} object(s)).`);
    return;
  }
  if (name === "ExplodeBlock") {
    const selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
    const instanceIds = new Set(
      [...selected]
        .map((id) => blockObjectMapRef.current.get(id))
        .filter((v): v is string => !!v),
    );
    if (instanceIds.size === 0) {
      log("info", "ExplodeBlock: select block instance objects first (SelBlockInstance).");
      return;
    }
    const removed = new Set<string>();
    const explodedMeshes: TriMeshData[] = [];
    const explodedCurves: CurveData[] = [];
    const explodedByInstance = new Map<string, string[]>();
    const extraGroups: ObjectGroup[] = [];
    const idMap = new Map<string, string>();
    for (const iid of instanceIds) {
      const instance = blockInstancesRef.current.find((i) => i.id === iid);
      if (!instance) continue;
      const def = blocksRef.current.find((b) => b.name === instance.blockName);
      if (!def) {
        // Keep live scene geometry intact when a definition is missing; only detach block ownership.
        log("info", `ExplodeBlock: definition “${instance.blockName}” missing; detached ${instance.objectIds.length} live member(s) without deleting them.`);
        continue;
      }
      for (const oid of instance.objectIds) removed.add(oid);
      const geo = blockGeometry(def, instance.insertion, instance.scale, instance.angleDeg);
      const instIds: string[] = [];
      geo.meshes.forEach((m, i) => {
        m.id = uid("mesh");
        m.name = uniqueMeshName(`${def.name} Exploded`);
        m.layer = activeLayerRef.current;
        explodedMeshes.push(m);
        instIds.push(m.id);
        const src = def.meshes[i];
        if (src) idMap.set(src.id, m.id);
      });
      geo.curves.forEach((c, i) => {
        c.id = uid("crv");
        c.name = `${def.name} Exploded`;
        c.layer = activeLayerRef.current;
        explodedCurves.push(c);
        instIds.push(c.id);
        const src = def.curves[i];
        if (src?.id) idMap.set(src.id, c.id);
      });
      explodedByInstance.set(iid, instIds);
      if (def.groups?.length) extraGroups.push(...def.groups);
    }
    let nextGroups: ObjectGroup[] | undefined;
    if (ports.groupsRef) {
      const replaced = ports.groupsRef.current.map((g) => {
        if (!g.ids.some((id) => removed.has(id))) return g;
        const out = new Set<string>();
        for (const id of g.ids) {
          if (!removed.has(id)) { out.add(id); continue; }
          const owner = blockObjectMapRef.current.get(id);
          const replacements = owner ? explodedByInstance.get(owner) : undefined;
          if (replacements) for (const rid of replacements) out.add(rid);
        }
        return { ...g, ids: [...out] };
      });
      nextGroups = extraGroups.length
        ? cloneCopiedGroups([...replaced, ...extraGroups], idMap) ?? replaced
        : replaced;
    }
    pushHistory();
    blockInstancesRef.current = blockInstancesRef.current.filter((i) => !instanceIds.has(i.id));
    for (const oid of removed) blockObjectMapRef.current.delete(oid);
    commit({
      sceneMeshes: [...sceneMeshesRef.current.filter((m) => !removed.has(m.id)), ...explodedMeshes],
      sceneCurves: [...sceneCurvesRef.current.filter((c) => !removed.has(c.id ?? "")), ...explodedCurves],
      selectedMeshIds: explodedMeshes.map((m) => m.id),
      selectedCurveIds: explodedCurves.map((c) => c.id as string),
      ...(nextGroups ? { groups: nextGroups } : {}),
    },false);
    log(
      "result",
      `ExplodeBlock: ${instanceIds.size} instance(s) exploded into ${explodedMeshes.length} mesh(es) + ${explodedCurves.length} curve(s).`,
    );
    return;
  }
  if (name === "BlockManager") {
    const requested = (findOptString(options, ["Name"]) ?? "").trim();
    const instances = blockInstancesRef.current;
    if (requested) {
      const ids = new Set(
        instances
          .filter((i) => i.blockName.toLowerCase() === requested.toLowerCase())
          .flatMap((i) => i.objectIds),
      );
      if (ids.size === 0) {
        log("info", `BlockManager: no instances of “${requested}”.`);
        return;
      }
      applySelection(
        [...ids].filter((id) => allMeshesNow().some((m) => m.id === id)),
        [...ids].filter((id) => sceneCurvesRef.current.some((c) => c.id === id)),
        `BlockManager ${requested}`,
      );
      return;
    }
    if (blocksRef.current.length === 0) {
      log("info", "BlockManager: no block definitions yet — select objects and run Block.");
      return;
    }
    for (const def of blocksRef.current) {
      const count = instances.filter((i) => i.blockName === def.name).length;
      log(
        "info",
        `Block “${def.name}”: ${def.meshes.length} mesh(es), ${def.curves.length} curve(s), base ${fmtVec(def.basePoint)}, ${count} instance(s).`,
      );
    }
    log(
      "info",
      `BlockManager: ${instances.length} instance(s) total — run BlockManager Name=BlockName to select them, ExplodeBlock to explode.`,
    );
    return;
  }
  if (name === "SelBlockInstance") {
    const ids = blockInstancesRef.current.flatMap((i) => i.objectIds);
    if (ids.length === 0) {
      log("info", "SelBlockInstance: no block instances in the scene.");
      return;
    }
    const blockedMeshes = new Set([...(ports.hiddenMeshIdsRef?.current ?? []), ...(ports.lockedMeshIdsRef?.current ?? [])]);
    const blockedCurves = new Set([...(ports.hiddenCurveIdsRef?.current ?? []), ...(ports.lockedCurveIdsRef?.current ?? [])]);
    for (const l of ports.layersRef?.current ?? []) {
      for (const id of l.layerHidden?.meshIds ?? []) blockedMeshes.add(id);
      for (const id of l.layerLocked?.meshIds ?? []) blockedMeshes.add(id);
      for (const id of l.layerHidden?.curveIds ?? []) blockedCurves.add(id);
      for (const id of l.layerLocked?.curveIds ?? []) blockedCurves.add(id);
    }
    applySelection(
      ids.filter((id) => !blockedMeshes.has(id) && allMeshesNow().some((m) => m.id === id)),
      ids.filter((id) => !blockedCurves.has(id) && sceneCurvesRef.current.some((c) => c.id === id)),
      "SelBlockInstance",
    );
    return;
  }
  return NEXT_COMMAND;
}
