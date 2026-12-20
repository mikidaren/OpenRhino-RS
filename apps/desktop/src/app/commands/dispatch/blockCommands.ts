import { mergeMeshList, type BlockDef, type BlockInstance } from "../../appHelpers";
import { stageSeparateInsert } from "../../memberInsert";
import { transformMeshLocal } from "../../../api/bridge";
import type { CurveData, TriMeshData } from "../../../types/blueprint";
import type { CurveTransformOptions, Pt, DocSnapshot } from "../../types";
import { clone, findOptString, fmtVec, uid } from "../../sceneHelpers";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { GroupEditContext } from "../../../rhino/groupEdit";

export interface BlockInstancesPorts {
  setBlocks: React.Dispatch<React.SetStateAction<BlockDef[]>>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  activeLayerRef: React.MutableRefObject<string>;
  blocksRef: React.MutableRefObject<BlockDef[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  blockObjectMapRef: React.MutableRefObject<Map<string, string>>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  pushHistory: () => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurves: () => CurveData[];
  curveTransform: (c: CurveData, opts: CurveTransformOptions) => CurveData;
  uniqueMeshName: (base: string) => string;
}
export interface BlockInstancesInput {
  name: string;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  applySelection: (meshIds: string[], curveIds: string[], label: string) => void;
}

export function routeBlockInstances(ports: BlockInstancesPorts, input: BlockInstancesInput): CommandRouteResult {
  const {
    setBlocks, groupEditCtxRef, sceneMeshesRef, sceneCurvesRef, selectedMeshIdsRef,
    selectedCurveIdsRef, activeLayerRef, blocksRef, blockInstancesRef, blockObjectMapRef, log,
    pushHistory, commit, refuseRectangleLegacyEdit, allMeshesNow, resolveSelected,
    resolveSelectedCurves, curveTransform, uniqueMeshName,
  } = ports;
  const { name, options, num, vec, applySelection } = input;
  /* ---- Rhino 6 block instances ---- */
  const setBlocksLive = (next: BlockDef[]) => {
    blocksRef.current = next;
    setBlocks(next);
  };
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
  const insertBlockInstance = (def: BlockDef, insertion: Pt, scale: number, angleDeg: number): number => {
    const geo = blockGeometry(def, insertion, scale, angleDeg);
    const merged = mergeMeshList(geo.meshes, `${def.name} <Block>`);
    const curves = geo.curves.map((c) => {
      const out = clone(c);
      out.id = uid("crv");
      out.name = `${def.name} <Block>`;
      out.layer = activeLayerRef.current;
      return out;
    });
    const objectIds: string[] = [];
    if (merged) {
      merged.id = uid("mesh");
      merged.name = uniqueMeshName(`${def.name} <Block>`);
      merged.layer = activeLayerRef.current;
      objectIds.push(merged.id);
    }
    for (const c of curves) objectIds.push(c.id as string);
    const instance: BlockInstance = {
      id: uid("blk"),
      blockName: def.name,
      insertion,
      scale,
      angleDeg,
      objectIds,
    };
    blockInstancesRef.current = [...blockInstancesRef.current, instance];
    for (const oid of objectIds) blockObjectMapRef.current.set(oid, instance.id);
    commit({
      sceneMeshes: merged ? [...sceneMeshesRef.current, merged] : sceneMeshesRef.current,
      sceneCurves: curves.length ? [...sceneCurvesRef.current, ...curves] : sceneCurvesRef.current,
      selectedMeshIds: merged ? [merged.id] : [],
      selectedCurveIds: curves.map((c) => c.id as string),
    },false);
    return objectIds.length;
  };
  if (name === "Block") {
    const sceneSource = resolveSelected().filter((m) =>
      sceneMeshesRef.current.some((s) => s.id === m.id),
    );
    const curveSource = resolveSelectedCurves();
    if (refuseRectangleLegacyEdit(name,sceneSource.map(mesh=>mesh.id))) return;
    if (sceneSource.length === 0 && curveSource.length === 0) {
      log("error", "Block: select scene mesh/curve objects first (blueprint result objects cannot be blocked).");
      return;
    }
    const basePoint = vec(["BasePoint", "Point", "Base", "Origin"], [0, 0, 0]);
    const requested = (findOptString(options, ["Name"]) ?? "").trim();
    const bname = requested || `Block ${String(blocksRef.current.length + 1).padStart(2, "0")}`;
    const def: BlockDef = {
      name: bname,
      basePoint,
      meshes: sceneSource.map((m) => clone(m)),
      curves: curveSource.map((c) => clone(c)),
    };
    pushHistory();
    setBlocksLive([
      ...blocksRef.current.filter((b) => b.name.toLowerCase() !== bname.toLowerCase()),
      def,
    ]);
    const meshIds = new Set(sceneSource.map((m) => m.id));
    const curveIds = new Set(curveSource.map((c) => c.id ?? ""));
    commit({
      sceneMeshes: sceneMeshesRef.current.filter((m) => !meshIds.has(m.id)),
      sceneCurves: sceneCurvesRef.current.filter((c) => !curveIds.has(c.id ?? "")),
      selectedMeshIds: [],
      selectedCurveIds: [],
    },false);
    const inserted = insertBlockInstance(def, basePoint, 1, 0);
    log(
      "result",
      `Block: defined “${bname}” from ${sceneSource.length + curveSource.length} object(s) and inserted ${inserted} instance object(s).`,
    );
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
    const mode = (findOptString(options, ["Members"]) ?? "Merged").trim().toLowerCase();
    if (mode !== "merged" && mode !== "separate") {
      log("error","Insert: use Members=Merged or Members=Separate."); return;
    }
    if (mode === "separate") {
      if (groupEditCtxRef.current || blocksRef.current.filter(b=>b.name.toLowerCase()===def.name.toLowerCase()).length !== 1) {
        log("error","Insert: exit edit mode and select one unambiguous definition."); return;
      }
      const scale = num(["Scale","Factor"],1), angleDeg = num(["Angle","Rotation"],0);
      const world = blockGeometry(def,point,scale,angleDeg).meshes;
      const owner: BlockInstance = {id:uid("blk"),blockName:def.name,insertion:point,
        scale,angleDeg,objectIds:world.map(()=>uid("mesh"))};
      const occupied = new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
        .flatMap(o=>o.id ? [o.id] : []));
      const draft = stageSeparateInsert(def,world,owner,occupied,activeLayerRef.current);
      if (!draft.ok) { log("error","Insert: "+draft.error); return; }
      commit({sceneMeshes:[...sceneMeshesRef.current,...draft.meshes],
        blockInstances:[...blockInstancesRef.current,draft.owner],
        selectedMeshIds:draft.owner.objectIds,selectedCurveIds:[]});
      log("result", "Insert: "+def.name+" ("+draft.meshes.length+" separate mesh members).");
      return;
    }
    pushHistory();
    const inserted = insertBlockInstance(def, point, num(["Scale", "Factor"], 1), num(["Angle", "Rotation"], 0));
    log("result", `Insert: “${def.name}” at ${fmtVec(point)} (${inserted} object(s)).`);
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
    for (const iid of instanceIds) {
      const instance = blockInstancesRef.current.find((i) => i.id === iid);
      if (!instance) continue;
      for (const oid of instance.objectIds) removed.add(oid);
      const def = blocksRef.current.find((b) => b.name === instance.blockName);
      if (!def) continue;
      const geo = blockGeometry(def, instance.insertion, instance.scale, instance.angleDeg);
      for (const m of geo.meshes) {
        m.id = uid("mesh");
        m.name = uniqueMeshName(`${def.name} Exploded`);
        m.layer = activeLayerRef.current;
        explodedMeshes.push(m);
      }
      for (const c of geo.curves) {
        c.id = uid("crv");
        c.name = `${def.name} Exploded`;
        c.layer = activeLayerRef.current;
        explodedCurves.push(c);
      }
    }
    pushHistory();
    blockInstancesRef.current = blockInstancesRef.current.filter((i) => !instanceIds.has(i.id));
    for (const oid of removed) blockObjectMapRef.current.delete(oid);
    commit({
      sceneMeshes: [...sceneMeshesRef.current.filter((m) => !removed.has(m.id)), ...explodedMeshes],
      sceneCurves: [...sceneCurvesRef.current.filter((c) => !removed.has(c.id ?? "")), ...explodedCurves],
      selectedMeshIds: explodedMeshes.map((m) => m.id),
      selectedCurveIds: explodedCurves.map((c) => c.id as string),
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
    applySelection(
      ids.filter((id) => allMeshesNow().some((m) => m.id === id)),
      ids.filter((id) => sceneCurvesRef.current.some((c) => c.id === id)),
      "SelBlockInstance",
    );
    return;
  }
  return NEXT_COMMAND;
}
