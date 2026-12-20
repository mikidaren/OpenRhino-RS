import { defaultArchProps } from "../../../rhino/arch";
import type { SubObjectKind, EvaluationResult, SubDSelectionMode, SubObjectSelection, TriMeshData, RhinoOptionsState, ArchObjectProps, CurveData, ComponentDelta, InteractiveSessionState } from "../../../types/blueprint";
import { uid } from "../../sceneHelpers";
import { isNativeSubDEdit, hasNativeFillOptions, isSoftCreaseEdit, stageNativeSubDEdit } from "../../nativeSubDEdit";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { ParsedCommand } from "../../../rhino/commands";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { ObjectGroup, BlockInstance } from "../../appHelpers";
import type { DocSnapshot } from "../../types";
import type { Pt } from "../../../core/geometry/math";
import type { SnapCandidate } from "../../../viewport/osnap";

export interface NativeSubdEditsPorts {
  resultRef: React.MutableRefObject<EvaluationResult | null>;
  subDSelectionMode: SubDSelectionMode;
  setSubDSelectionMode: React.Dispatch<React.SetStateAction<SubDSelectionMode>>;
  setSubDPostSelectKind: React.Dispatch<React.SetStateAction<SubObjectKind | null>>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  setSoftCreasePreview: React.Dispatch<React.SetStateAction<TriMeshData[] | null>>;
  softCreaseAbort: React.MutableRefObject<AbortController | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  syncNativeSubDSelection: (items: SubObjectSelection[]) => void;
  stopSubDPostSelect: () => void;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  deletedMeshIdsRef: { readonly current: string[]; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  archPropsMapRef: React.MutableRefObject<Record<string, ArchObjectProps>>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  historyLinksRef: React.MutableRefObject<Map<string, string>>;
  lastInteractiveCommitAtRef: React.MutableRefObject<number>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  pushHistory: () => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  uniqueMeshName: (base: string) => string;
  liveChainCage: (id: string) => SubDCage | undefined;
  beginInteractiveSession: (commandName: string, options: Record<string, string>, targetIds: string[], sourceCurve?: CurveData | null | undefined, componentTransform?: { preview: (delta: ComponentDelta) => TriMeshData[]; finish: (delta: ComponentDelta) => void; } | undefined, facePlane?: { source: TriMeshData; face: SubObjectSelection; current: () => boolean; contains: (p: Pt) => boolean; intersect: (origin: Pt, direction: Pt, orthoFrom?: Pt | undefined) => Pt | undefined; snaps: SnapCandidate[]; fourthCorner: (picked: Pt[]) => SnapCandidate | undefined; eps: number; } | undefined, allowSketchCircleFace?: boolean, useRhinoRectanglePlaneDefault?: boolean, ownsExactPrimitive?: (() => boolean) | undefined) => InteractiveSessionState;
}
export interface NativeSubdEditsInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  subdCageToMesh: (cage: SubDCage, id: string) => TriMeshData;
}

export function routeNativeSubdEdits(ports: NativeSubdEditsPorts, input: NativeSubdEditsInput): CommandRouteResult {
  const {
    resultRef, subDSelectionMode, setSubDSelectionMode, setSubDPostSelectKind, nativeSubDSelectionRef,
    setSoftCreasePreview, softCreaseAbort, subDPostSelectRef, syncNativeSubDSelection,
    stopSubDPostSelect, groupEditCtxRef, rhinoOptionsRef, sceneMeshesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, archPropsMapRef,
    subObjectRef, lastCreatedIdsRef, subdCagesRef, groupsRef, blockInstancesRef, historyLinksRef,
    lastInteractiveCommitAtRef, log, pushHistory, commit, allMeshesNow, resolveSelected,
    uniqueMeshName, liveChainCage, beginInteractiveSession,
  } = ports;
  const { parsed, name, options, subdCageToMesh } = input;
  // Route native SubD operations before generic mesh compatibility packs.
  if (name === "ToggleSubDFaceEdgeVertex") {
    const old = subDSelectionMode;
    const next = old === "face" ? "edge" : old === "edge" ? "vertex" : "face";
    setSubDSelectionMode(next);
    log("result", `SubD component filter: ${next}.`);
    return;
  }
  if (name === "ToggleSubDDisplay" || name === "SubDDisplayToggle" || name === "SubDTab") {
    const entries = [...subdCagesRef.current.entries()];
    if (!entries.length) return;
    const smooth = entries.every(([, cage]) => !cage.smooth);
    const map = new Map(entries.map(([id,cage])=>[id,{...cage,smooth}]));
    const next = sceneMeshesRef.current.map(m=>{
      const cage = map.get(m.id);
      return cage ? {...m,...subdCageToMesh(cage,m.id)} : m;
    });
    subdCagesRef.current=map;
    syncNativeSubDSelection([]);
    commit({sceneMeshes:next}, false);
    log("result", `SubD display: ${smooth?"Smooth":"Box"}.`);
    return;
  }
  if (name === "ExtractControlPolygon" || name === "ExtractRenderMesh") {
    const inputs = selectedMeshIdsRef.current.flatMap(id=>{
      const cage=subdCagesRef.current.get(id);
      return cage ? [{id,cage}] : [];
    });
    if (inputs.length || name === "ExtractControlPolygon") return (async () => {
      if(!inputs.length){log("info",`${name}: select one or more SubD objects.`);return;}
      const { extractSubDControlPolygon, extractSubDRenderMesh } = await import("../../../core/geometry/subdExtract");
      const faces=inputs.map(({id,cage})=>{
        const source=sceneMeshesRef.current.find(x=>x.id===id);
        const f=name==="ExtractControlPolygon"?extractSubDControlPolygon:extractSubDRenderMesh;
        const extracted=f(cage,uid("subd-mesh"));
        if(name==="ExtractRenderMesh"&&source) return {...extracted,opacity:source.opacity,roughness:source.roughness,metalness:source.metalness};
        return extracted;
      });
      commit({sceneMeshes:[...sceneMeshesRef.current,...faces],selectedMeshIds:faces.map(x=>x.id)});
      log("result", `${name}: ${faces.length} mesh(es); original SubD kept.`);
      return;
    })();
  }
  if (name === "Scale1D" && nativeSubDSelectionRef.current.length &&
      (parsed.hasExplicitArgs || /^(yes|true|1)$/i.test(options.Copy ?? ""))) {
    log("info", "Scale1D: use three points without Copy for selected SubD components.");
    return;
  }
  if ((name === "Move" || name === "Scale1D") && !parsed.hasExplicitArgs && nativeSubDSelectionRef.current.length) return (async () => {
    const inputs = () => {
      const scene = sceneMeshesRef.current;
      const blocked = new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current]);
      return { scene, cages: subdCagesRef.current, picks: nativeSubDSelectionRef.current,
        eligible: new Set(scene.map(m => m.id).filter(id => !blocked.has(id))) };
    };
    const start = inputs();
    const { prepareComponentMove } = await import("../../subdComponentMove");
    if (start.picks !== nativeSubDSelectionRef.current || start.cages !== subdCagesRef.current) return;
    const plan = prepareComponentMove(start, inputs, (sceneMeshes, cages, count) => {
      commit({ sceneMeshes, subdCages: [...cages] });
      syncNativeSubDSelection([]);
      lastInteractiveCommitAtRef.current = performance.now();
      log("result", `${name}: ${name === "Move" ? "moved" : "scaled"} ${count} SubD control vertices.`);
    }, message => log("info", name + ": " + message));
    if (!plan.ok) { log("info", name + ": " + plan.message); return; }
    beginInteractiveSession(name, { ...options }, plan.ids, null, plan.move);
    return;
  })();
  const hasNativeSelection=nativeSubDSelectionRef.current.length>0;
  const selectedAnyCage=selectedMeshIdsRef.current.some(id=>subdCagesRef.current.has(id));
  if (name === "ToNURBS") {
    log("info", `${name}: the native SubD workflow is not implemented yet; geometry was not changed.`);
    return;
  }
  if (hasNativeSelection && ["Move","Copy","Rotate","Scale","Mirror","PushPull","Inset","ExtrudeSubD"].includes(name)) {
    log("info", `${name}: this SubD component workflow is not wired yet. No geometry changed.`);
    return;
  }
  if (name==="Stitch" && /(?:^|\s)(?:Mode\s*=|ExactLoop\b|Seam[AB]\s*=)/i.test(parsed.rawArgs)) return (async () => {
    const ids=[...selectedMeshIdsRef.current], [body,cap]=ids;
    const source=sceneMeshesRef.current, cages=subdCagesRef.current, props=archPropsMapRef.current;
    const picked=ids.map(liveChainCage);
    const help="Stitch Mode=ExactLoop SeamA=i:j SeamB=k:l — select the shell then its single planar cap. Zero-based vertex IDs; replaces the two inputs.";
    try {
      const [{stitchExactCap},{nativeSubDSources}]=await Promise.all([
        import("../../stitchExactCap"), import("../../rhino/refreshSubD"),
      ]);
      if (!body || !cap || body===cap || ids.length!==2 || selectedCurveIdsRef.current.length ||
          nativeSubDSelectionRef.current.length || subObjectRef.current || selectedMeshIdsRef.current.length!==2 ||
          ids.some((id,i)=>id!==selectedMeshIdsRef.current[i] || !picked[i] || picked[i]!==liveChainCage(id)) ||
          source!==sceneMeshesRef.current || cages!==subdCagesRef.current || props!==archPropsMapRef.current)
        throw Error(help);
      if (groupEditCtxRef.current || groupsRef.current.some(g=>g.ids.some(id=>ids.includes(id))) ||
          blockInstancesRef.current.some(g=>g.objectIds.some(id=>ids.includes(id))) ||
          [...historyLinksRef.current].some(([x,y])=>ids.includes(x)||ids.includes(y)))
        throw Error("Use standalone objects without group, block or history links.");
      const meshes=nativeSubDSources(ids,source,resultRef.current?.meshes ?? []);
      const side=(id:string)=>({cage:cages.get(id)!,mesh:meshes.get(id)!});
      const pa=props[body] ?? defaultArchProps(meshes.get(body));
      const pb=props[cap] ?? defaultArchProps(meshes.get(cap));
      if ((["materialId","customColor","customOpacity","customRoughness","customMetalness","level","category","phase"] as const)
          .some(k=>pa[k]!==pb[k]) || pb.mark || pb.comments)
        throw Error("Use matching finishes and an unannotated cap.");
      const joined=stitchExactCap(parsed.rawArgs,side(body),side(cap));
      const next=new Map(cages);
      next.set(body,joined.cage);
      next.delete(cap);
      const archPropsMap={...props};
      delete archPropsMap[cap];
      commit({subdCages:[...next],archPropsMap,sceneMeshes:source.filter(m=>m.id!==cap)
        .map(m=>m.id===body?joined.mesh:m),selectedMeshIds:[body],selectedCurveIds:[]});
      log("result",`Stitch ExactLoop: ${joined.count} control edges joined. Cap consumed; smooth shape may change. Existing seams are snapshots.`);
    } catch (e) {
      log("error","Stitch: "+(e instanceof Error?e.message:String(e)));
    }
    return;
  })();
  if (isNativeSubDEdit(name) &&
      (name !== "Delete" || hasNativeSelection) &&
      ((name !== "DeleteFaces" && name !== "Fill") || (name === "Fill" && hasNativeFillOptions(parsed)) ||
        hasNativeSelection || selectedAnyCage || !resolveSelected().length)) return (async () => {
    const deleting=name==="DeleteFaces" || name==="Delete";
    const need: SubObjectKind = deleting?"face":"edge";
    const live=new Set(sceneMeshesRef.current.map(m=>m.id));
    const forbidden=new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current]);
    const entries=nativeSubDSelectionRef.current.filter(p=>p.controlComponent?.kind===need &&
      live.has(p.meshId) && !forbidden.has(p.meshId) && subdCagesRef.current.has(p.meshId));
    if ((name==="Slide" || name==="InsertEdge" || name==="Stitch") && (entries.length!==nativeSubDSelectionRef.current.length || subObjectRef.current)) {
      log("info",name+": only visible, unlocked authored SubD control edges are supported."); return;
    }
    if(!entries.length) {
      if(name==="Delete") {log("info","Delete: select SubD faces. Edge/vertex deletion is not implemented.");return;}
      subDPostSelectRef.current=parsed;setSubDPostSelectKind(need);
      log("info", `${name}: select SubD ${need==="face"?"faces":"edges"}, then press Enter. Esc cancels.`);
      return;
    }
    stopSubDPostSelect();
    try {
      const source = subdCagesRef.current;
      const snapshot = sceneMeshesRef.current;
      const picks = nativeSubDSelectionRef.current;
      const original = isSoftCreaseEdit(name) ? new Map(source) : source;
      const archSnapshot = archPropsMapRef.current;
      const controller = isSoftCreaseEdit(name) ? new AbortController() : null;
      const edit = controller
        ? await (async () => {
          softCreaseAbort.current = controller;
          try {
            return await (await import("../../softCreaseDialog")).promptSoftCrease(
            options, entries, original, snapshot, setSoftCreasePreview, controller.signal,
            rhinoOptionsRef.current.appearance.language === "zh-CN",
            );
          } finally {
            if (softCreaseAbort.current === controller) softCreaseAbort.current = null;
          }
        })()
        : await stageNativeSubDEdit(name, options, entries, source, snapshot, rhinoOptionsRef.current.units, archSnapshot);
      if (!edit || controller?.signal.aborted) return;
      if (controller && (snapshot !== sceneMeshesRef.current || source.size !== original.size ||
          [...original].some(([id,cage]) => source.get(id) !== cage) ||
          picks !== nativeSubDSelectionRef.current || entries.some(p =>
            hiddenMeshIdsRef.current.includes(p.meshId) || lockedMeshIdsRef.current.includes(p.meshId) ||
            deletedMeshIdsRef.current.includes(p.meshId)))) {
        log("info", "CreaseSubDEdge: selection or scene changed; preview discarded.");
        return;
      }
      if (!edit.ok) { log("info", edit.message); return; }
      if ((name==="Slide" || name==="InsertEdge" || name==="Stitch") && (picks!==nativeSubDSelectionRef.current || snapshot!==sceneMeshesRef.current ||
          (name==="Stitch" && archSnapshot!==archPropsMapRef.current) || entries.some(p=>!liveChainCage(p.meshId)))) {
        log("info",name+": selection or scene changed. Select again."); return;
      }
      if (source !== subdCagesRef.current) {
        log("info", `${name}: SubD changed during the edit. Select again.`);
        return;
      }
      const { nextCages, touched, changed } = edit;
      if(!changed){log("info",`${name}: no change.`);return;}
      if (edit.created) {
        if (snapshot !== sceneMeshesRef.current || picks !== nativeSubDSelectionRef.current ||
            entries.some(p => hiddenMeshIdsRef.current.includes(p.meshId) ||
              lockedMeshIdsRef.current.includes(p.meshId) || deletedMeshIdsRef.current.includes(p.meshId))) {
          log("info", `${name}: source changed. Select again.`);
          return;
        }
        const id = uid("mesh");
        if (nextCages.has(id) || allMeshesNow().some(m => m.id === id)) throw Error("Object ID collision. Retry.");
        const cage = { ...edit.created.cage, name:uniqueMeshName(edit.created.cage.name) };
        const mesh = { ...subdCageToMesh(cage,id), ...edit.created.appearance };
        nextCages.set(id,cage);
        pushHistory();
        subdCagesRef.current = nextCages;
        commit({sceneMeshes:[...snapshot,mesh],selectedMeshIds:[id],selectedCurveIds:[]}, false);
        lastCreatedIdsRef.current = [id];
        syncNativeSubDSelection([]);
        log("result", `${name}: created ${cage.name} (${changed} faces); both inputs kept.`);
        return;
      }
      const next=sceneMeshesRef.current.flatMap(m=>{
        if(!touched.has(m.id))return [m];
        const c=nextCages.get(m.id);
        return c?[{...m,...subdCageToMesh(c,m.id)}]:[];
      });
      pushHistory();subdCagesRef.current=nextCages;
      commit({sceneMeshes:next,selectedMeshIds:selectedMeshIdsRef.current.filter(id=>!touched.has(id)||nextCages.has(id))},false);
      syncNativeSubDSelection(edit.postSelection ?? []);
      log("result", name==="Stitch" ? `Stitch: joined two SubDs along ${changed-1} shared control edge(s).` :
        `${name}: updated ${changed} SubD component(s).`);
    } catch(error) {
      log("error", `${name}: ${error instanceof Error?error.message:String(error)}`);
    }
    return;
  })();
  return NEXT_COMMAND;
}
