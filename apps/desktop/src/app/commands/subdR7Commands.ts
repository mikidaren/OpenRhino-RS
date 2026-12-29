/* Wave S1-C: Rhino 7 SubD suite extracted from App.tsx (L8239–L8914).
   The SubD engine is NEVER imported statically: every use goes through
   `await import("../../core/geometry/subd")` so `subd.ts` stays in its
   lazy chunk and out of the entry bundle. The `SubDCage` type import is
   erased at build time, exactly like App.tsx's own type-only import. */
import type { SubDCage } from "../../core/geometry/subd";
import type {
  ArchObjectProps,
  CommandLogEntry,
  CurveData,
  EvaluationResult,
  RhinoOptionsState,
  SubObjectSelection,
  TriMeshData,
} from "../../types/blueprint";
import type { DocSnapshot, Pt } from "../types";
import type { RhinoCommandSpec } from "../../rhino/commands";
import type { AppLanguage } from "../../i18n";
import type { GroupEditContext } from "../../rhino/groupEdit";
import type { SessionStepOutcome } from "../../rhino/interactive";
import { clone, findOptString, fmt2, fmtVec, parseNumOpt, parseVecOpt, uid } from "../sceneHelpers";
import { formatMeasurement } from "../../core/measurement";
import { MESH_COLORS } from "../constants";
import { createPrimitiveMesh, extrudeCurveLocal } from "../../api/bridge";
import { captureCadSelection } from "../captureCadSelection";
import { beginChamfer } from "../../rhino/chamferCommand";
import { beginFillet } from "../../rhino/filletCommand";
import { explicitExtrusionOptions } from "../../rhino/extrusionDistance";

export interface SubdR7CommandContext {
  /* --- document / selection refs --- */
  activeLayerRef: { current: string };
  archPropsMapRef: { current: Record<string, ArchObjectProps> };
  blockInstancesRef: { readonly current: ReadonlyArray<{ objectIds: string[] }> };
  deletedMeshIdsRef: { readonly current: string[] };
  groupEditCtxRef: { readonly current: GroupEditContext | null };
  hiddenMeshIdsRef: { readonly current: string[] };
  lastCreatedIdsRef: { current: string[] };
  lockedMeshIdsRef: { readonly current: string[] };
  nativeSubDSelectionRef: { current: SubObjectSelection[] };
  resultRef: { readonly current: EvaluationResult | null };
  rhinoOptionsRef: { readonly current: RhinoOptionsState };
  sceneCurvesRef: { readonly current: CurveData[] };
  sceneMeshesRef: { readonly current: TriMeshData[] };
  selectedCurveIdsRef: { current: string[] };
  selectedMeshIdsRef: { current: string[] };
  subdCagesRef: { current: Map<string, SubDCage> };

  /* --- command plumbing --- */
  spec: RhinoCommandSpec;
  lang: AppLanguage;
  commit: (patch: Partial<DocSnapshot>, recordHistory?: boolean) => void;
  log: (kind: CommandLogEntry["kind"], text: string) => void;
  pushHistory: () => void;

  /* --- mesh / curve resolution --- */
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurve: () => CurveData | null;
  resolveSelectedCurves: () => CurveData[];
  uniqueMeshName: (base: string) => string;
  finishCreatedMesh: (
    mesh: TriMeshData,
    label: string,
    color?: [number, number, number],
    subD?: SubDCage,
    selection?: "preserve-curves" | "mesh-only",
  ) => TriMeshData;
  bakeTransformed: (
    sources: TriMeshData[],
    transform: (m: TriMeshData) => TriMeshData,
    mode: "replace" | "copy",
  ) => { sceneMeshes: TriMeshData[]; hiddenMeshIds: string[]; newIds: string[] };

  /* --- SubD helpers --- */
  applyToSubD: (
    label: string,
    operation: (cage: SubDCage) => SubDCage,
    success: (cage: SubDCage) => string,
  ) => boolean;
  commitSubDEntries: (entries: Array<{ id: string; cage: SubDCage }>, record?: boolean) => void;
  createSubDObject: (cage: SubDCage) => TriMeshData;
  liveChainCage: (id: string) => SubDCage | undefined;
  resolveSubDEntries: () => Array<{ id: string; cage: SubDCage }>;
  selectedSubDEntries: () => Array<{ id: string; cage: SubDCage }>;
  syncNativeSubDSelection: (items: SubObjectSelection[]) => void;

  /* --- interactive session plumbing --- */
  applyInteractiveOutcome: (outcome: SessionStepOutcome) => void;
  beginInteractiveSession: (
    commandName: string,
    options: Record<string, string>,
    targetIds: string[],
    sourceCurve?: CurveData | null,
  ) => void;
  cancelInteractiveSession: () => void;
  setActivePrompt: (value: null) => void;
  setLastCommand: (value: string | null) => void;
  stopSubDPostSelect: () => void;

  /* --- interactive SubD workflows --- */
  beginLoft: (
    ids: string[],
    source: CurveData[],
    mesh: (cage: SubDCage, id: string) => TriMeshData,
    commit: (cage: SubDCage) => void,
    previewId: string,
  ) => void;
  beginKnife: (api: {
    id: string;
    source: SubDCage;
    resolve: () => SubDCage | undefined;
    render: (cage: SubDCage, id: string) => TriMeshData;
    knife: (typeof import("../../core/geometry/subdKnifeStrip"))["knifeSubDStrip"];
    commit: (cage: SubDCage) => void;
  }) => void;
  beginMatch: (
    api: {
      resolve: (id: string) => SubDCage | undefined;
      match: (typeof import("../../core/geometry/matchSubDEdges"))["matchSubDEdges"];
      render: (cage: SubDCage, id: string) => TriMeshData;
      commit: (id: string, cage: SubDCage) => void;
    },
    preselected: SubObjectSelection[],
  ) => void;
}

export async function executeSubdR7Command(
  ctx: SubdR7CommandContext,
  name: string,
  rawArgs: string,
  options: Record<string, string>,
  hasExplicitArgs: boolean,
): Promise<boolean> {
  const {
    activeLayerRef,
    archPropsMapRef,
    blockInstancesRef,
    deletedMeshIdsRef,
    groupEditCtxRef,
    hiddenMeshIdsRef,
    lastCreatedIdsRef,
    lockedMeshIdsRef,
    nativeSubDSelectionRef,
    resultRef,
    rhinoOptionsRef,
    sceneCurvesRef,
    sceneMeshesRef,
    selectedCurveIdsRef,
    selectedMeshIdsRef,
    subdCagesRef,
    spec,
    lang,
    commit,
    log,
    pushHistory,
    allMeshesNow,
    resolveSelected,
    resolveSelectedCurve,
    resolveSelectedCurves,
    uniqueMeshName,
    finishCreatedMesh,
    bakeTransformed,
    applyToSubD,
    commitSubDEntries,
    createSubDObject,
    liveChainCage,
    resolveSubDEntries,
    selectedSubDEntries,
    syncNativeSubDSelection,
    applyInteractiveOutcome,
    beginInteractiveSession,
    cancelInteractiveSession,
    setActivePrompt,
    setLastCommand,
    stopSubDPostSelect,
    beginLoft,
    beginKnife,
    beginMatch,
  } = ctx;

  const num = (aliases: string[], fallback: number) => parseNumOpt(options, aliases, fallback);
  const vec = (aliases: string[], fallback: Pt) => parseVecOpt(options, aliases, fallback);
  const centerVec = (fallback: Pt = [0, 0, 0]) =>
    vec(["Center", "Centre", "Point", "Base", "Origin"], fallback);

  /* Lazy SubD engine (dynamic import only; see the file header). */
  const {
    bevelSubDFace,
    cloneSubDCage,
    createSubDBoxCage,
    createCheckedSubDLoftCage,
    createExactOpenSubDLoftCage,
    createSubDSweep1Cage,
    createMultiPipeCage,
    Bridge: bridgeSubDR7,
    InsertEdge: insertSubDEdgeR7,
    QuadRemesh: quadRemeshR7,
    Reflect: reflectSubDR7,
    RemoveCrease: removeCreaseR7,
    SoftTransform: softTransformR7,
    SubDCrease: creaseSubDR7,
    SubDDisplayToggle: toggleSubDDisplayR7,
    ToSubD: toSubDR7,
    extrudeSubDFace,
    insetSubDFace,
    reflectSubDCage,
    subdCageToMesh,
  } = await import("../../core/geometry/subd");

/* ---- Rhino 7 SubD suite (R7-1B, subdR7.ts) ---- */
const subdOptBool = (key: string, fallback: boolean): boolean => {
  const raw = options[key];
  return raw === undefined ? fallback : raw.toLowerCase() === "true" || raw === "1";
};
if (name === "SubDLoft") {
  if (!hasExplicitArgs) {
    beginLoft(selectedCurveIdsRef.current, resolveSelectedCurves(), subdCageToMesh, createSubDObject, uid("loft-preview"));
    return true;
  }
  const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
  const selected = resolveSelectedCurves().sort((a,b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
  const first = selected[0];
  const sameKind = first && selected.every(c => c.closed === first.closed);
  const valid = selected.every(c => {
    const points = c.points;
    const unique = new Set(points.map(v => `${v.x}:${v.y}:${v.z}`));
    return unique.size >= (c.closed ? 3 : 2) && points.every(v => [v.x,v.y,v.z].every(Number.isFinite));
  });
  if (selected.length < 2 || !sameKind || !valid) {
    log("info", lang === "zh-CN" ? "SubDLoft：按顺序选择至少两条有效截线，不要混用开放和闭合曲线。" : "SubDLoft: select at least two valid profiles in order; do not mix open and closed curves.");
    return true;
  }
  const cage = first.closed || subdOptBool("Resample", false)
    ? createCheckedSubDLoftCage(selected, { closed: first.closed, capped: first.closed && subdOptBool("Capped", true) })
    : createExactOpenSubDLoftCage(selected.map(c => c.points.map(v => [v.x, v.y, v.z] as Pt)), {
        creaseRails: subdOptBool("CreaseRails", false) ? ["start", "end"] : undefined,
      })?.cage;
  if (!cage) {
    log("info", lang === "zh-CN" ? "SubDLoft：截线退化、点数不符或连线交叉。请检查顺序和方向；点数不同时可使用 Resample=true。" : "SubDLoft: check for degenerate profiles, unmatched point counts, or crossed connections. Check profile order and direction; use Resample=true for unequal counts.");
    return true;
  }
  cage.layer = activeLayerRef.current;
  createSubDObject(cage);
  return true;
}
if (name === "RefreshSubD" || name === "SubDSeams" || name === "SubDCurtain") {
  const whole = [...selectedMeshIdsRef.current];
  const picked = nativeSubDSelectionRef.current;
  const ids = [...new Set([...whole,...picked.map(p=>p.meshId)])];
  const before = ids.map(id=>liveChainCage(id));
  const current = captureCadSelection(() => ({
    source:sceneMeshesRef.current, curveIds:selectedCurveIdsRef.current,
    meshIds:selectedMeshIdsRef.current, layer:activeLayerRef.current, units:rhinoOptionsRef.current.units,
  }));
  const zh = lang === "zh-CN";
  try {
    const [{refreshSubD,nativeSubDSources},seams,curtain] = await Promise.all([
      import("../../app/rhino/refreshSubD"),
      name==="SubDSeams" ? import("../../core/geometry/subdSeams") : undefined,
      name==="SubDCurtain" ? import("../../app/rhino/subdCurtain") : undefined,
    ]);
    if(!current() || picked!==nativeSubDSelectionRef.current || ids.some((id,i)=>before[i]!==liveChainCage(id))){
      log("info", name+(zh ? "：场景或选择已改变，请重选。" : ": scene or selection changed. Select again."));
      return true;
    }
    const scene=sceneMeshesRef.current, graph=resultRef.current?.meshes ?? [];
    if(name==="RefreshSubD"){
      if(rawArgs.trim() || !ids.length || selectedCurveIdsRef.current.length)
        throw Error(zh ? "请只选中可编辑的 SubD，不需要参数。" : "Select editable SubDs only; no arguments.");
      const next=refreshSubD(scene,graph,ids,liveChainCage);
      commit({sceneMeshes:next});
      log("result", zh ? "RefreshSubD：已刷新 "+ids.length+" 个对象。既有分缝和幕墙是独立快照，需要重新提取。" :
        "RefreshSubD: refreshed "+ids.length+" object(s). Existing seams and curtains are independent snapshots; re-extract after edits.");
      return true;
    }
    if(curtain){
      const id=picked[0]?.meshId;
      const mesh=id ? nativeSubDSources([id],scene,graph).get(id) : undefined;
      const result=curtain.subDCurtain(rawArgs,picked,id?liveChainCage(id):undefined,
        rhinoOptionsRef.current.units,id?{mesh,meshId:id,zh}:undefined);
      createSubDObject(result.cage);
      syncNativeSubDSelection([]);
      const detail = zh ? "独立快照，改壳后需重建；非 G2" : "independent snapshot, rebuild after edits; not G2";
      log("result", `SubDCurtain: ${result.samples} samples, gap=${formatMeasurement(result.maxGap, 1, rhinoOptionsRef.current.units)}; ${detail}.`);
      return true;
    }
    if(!seams) return true;
    const { seamCurves, resolveSeamInputs } = seams;
    const boundary = (findOptString(options, ["BoundaryOnly"]) ?? "false").trim();
    if(!/^(yes|no|true|false|1|0)$/i.test(boundary)) throw Error("BoundaryOnly=Yes/No");
    const entries = resolveSeamInputs(
      subdCagesRef.current, whole, picked, liveChainCage, /^(yes|true|1)$/i.test(boundary),
    );
    if (!entries.length) {
      log("info", lang === "zh-CN" ? "SubDSeams：请选中可编辑的细分曲面或控制边。" : "SubDSeams: select an editable SubD cage or its control edges.");
      return true;
    }
    const sources=nativeSubDSources(entries.map(e=>e.meshId),scene,graph);
    const curves = entries.flatMap(({ meshId, cage, edges }) => seamCurves(cage, edges,{meshId,mesh:sources.get(meshId),zh})
      .map(curve => ({ ...curve, id: uid("subd-seam"), layer: activeLayerRef.current })));
    if (!curves.length) { log("info", "SubDSeams: no matching edges."); return true; }
    commit({sceneCurves:[...sceneCurvesRef.current,...curves], selectedCurveIds:curves.map(c=>c.id),selectedMeshIds:[]});
    log("result", zh
      ? `SubDSeams：新增 ${curves.length} 条独立分缝线。修改控制笼后需重新提取，旧线不会替换。`
      : `SubDSeams: ${curves.length} editable curve(s). Re-extract after editing the cage. Existing curves are not replaced.`);
  } catch (error) {
    log("error", `${name}: ${error instanceof Error ? error.message : String(error)}`);
  }
  return true;
}
if (name === "RecessedRamp") {
  const zh = lang === "zh-CN";
  try {
    const source = sceneCurvesRef.current;
    const ids = [...selectedCurveIdsRef.current];
    const layer = activeLayerRef.current;
    const curves = resolveSelectedCurves();
    if (selectedMeshIdsRef.current.length || curves.length !== 2 || !rawArgs.trim()) {
      log("info", zh ? "先选起点、终点两条闭合地坪折线，再指定相向边（从 1 起）：RecessedRamp EdgeA=1 EdgeB=1" : spec.prompt);
      return true;
    }
    const { recessedRamp } = await import("../../rhino/recessedRamp");
    const current = selectedCurveIdsRef.current;
    if (source !== sceneCurvesRef.current || layer !== activeLayerRef.current ||
        selectedMeshIdsRef.current.length || ids.length !== current.length ||
        ids.some((id, index) => id !== current[index]) || resolveSelectedCurves().length !== 2) {
      log("info", zh ? "RecessedRamp：场景或选择已改变，请重新选择。" : "RecessedRamp: scene or selection changed. Select again.");
      return true;
    }
    const { mesh, slope, crossSlope } = recessedRamp(rawArgs, curves, ids);
    const ramp = { ...mesh, id: uid("ramp"), layer };
    commit({ sceneMeshes: [...sceneMeshesRef.current, ramp], selectedMeshIds: [ramp.id], selectedCurveIds: [] });
    const percent = (v: number) => (v*100).toFixed(2) + "%";
    log("result", zh
      ? `RecessedRamp：纵坡 ${percent(slope)}，横坡（左→右）${percent(crossSlope)}。仅生成坡面，未裁切场地。`
      : `RecessedRamp: slope ${percent(slope)}, cross slope (left to right) ${percent(crossSlope)}. Surface only; no site trimming.`);
  } catch (error) {
    log("error", `RecessedRamp: ${error instanceof Error ? error.message : String(error)}`);
  }
  return true;
}
if (name === "RecessedSite") {
  const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
  const selected = resolveSelectedCurves().sort((a,b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
  if (selected.length !== 2 || selected.some(c => !c.closed)) {
    log("info", lang === "zh-CN" ? "RecessedSite：先选场地外边界，再选下沉广场边界，两条都需要闭合。" : "RecessedSite: select the closed outside boundary first, then the closed plaza boundary.");
    return true;
  }
  try {
    const current = captureCadSelection(() => ({
      source: sceneCurvesRef.current, curveIds: selectedCurveIdsRef.current,
      meshIds: selectedMeshIdsRef.current, layer: activeLayerRef.current,
      units: rhinoOptionsRef.current.units,
    }));
    const { buildRecessedSite, parseSiteGrade } = await import("../../core/geometry/siteGrading");
    const available = resolveSelectedCurves();
    if (!current() || available.length !== selected.length || !selected.every(c => available.includes(c))) {
      log("info", lang === "zh-CN" ? "RecessedSite：场景或选择已改变，请重新选择。" : "RecessedSite: scene or selection changed. Select again.");
      return true;
    }
    const [outer, plaza] = selected.map(c => c.points.map(v => [v.x, v.y, v.z] as Pt));
    const grade = parseSiteGrade(rawArgs, rhinoOptionsRef.current.units);
    const result = buildRecessedSite(outer!, plaza!, grade);
    const next = [result.terrain,result.plaza,result.curb].map(m=>({...m,id:uid("site"),layer:activeLayerRef.current}));
    commit({sceneMeshes:[...sceneMeshesRef.current,...next],selectedMeshIds:next.map(m=>m.id),selectedCurveIds:[]});
    log("result","RecessedSite: created terrain, plaza floor and curb.");
  } catch (error) {
    log("error", `RecessedSite: ${error instanceof Error ? error.message : String(error)}`);
  }
  return true;
}

if (name === "SubDSweep1") {
  const radius = num(["Radius", "R"], 2);
  const curves = resolveSelectedCurves();
  const profileCurve = curves[0];
  const pathCurve = curves[1] ?? (curves.length === 1 ? undefined : sceneCurvesRef.current[1]);
  const scenePath = curves.length === 1 ? (profileCurve as CurveData) : pathCurve;
  const cage = profileCurve && pathCurve
    ? createSubDSweep1Cage(profileCurve, pathCurve)
    : scenePath
      ? createSubDSweep1Cage(radius, scenePath)
      : createSubDSweep1Cage(radius, []);
  cage.layer = activeLayerRef.current;
  createSubDObject(cage);
  return true;
}
if (name === "MultiPipe") {
  const radius = num(["Radius", "R"], 1);
  const selectedCurves = resolveSelectedCurves();
  const paths = selectedCurves.length > 0 ? selectedCurves : [...sceneCurvesRef.current];
  const cage = createMultiPipeCage(paths.length > 0 ? paths : [], radius, {
    radialSegments: Math.round(num(["Segments", "RadialSegments"], 8)),
  });
  cage.layer = activeLayerRef.current;
  createSubDObject(cage);
  if (paths.length === 0) {
    log("info", "MultiPipe: no rail curves selected — created default twin pipes.");
  }
  return true;
}
if (name === "Bridge") {
  const dist = num(["Distance"], 5);
  const selected = selectedSubDEntries();
  if (selected.length >= 2) {
    const first = selected[0] as { id: string; cage: SubDCage };
    const second = selected[1] as { id: string; cage: SubDCage };
    const bridged = bridgeSubDR7(cloneSubDCage(first.cage), cloneSubDCage(second.cage));
    bridged.name = first.cage.name;
    bridged.layer = first.cage.layer;
    pushHistory();
    subdCagesRef.current.delete(second.id);
    commitSubDEntries([{ id: first.id, cage: bridged }], false);
    commit({
      sceneMeshes: sceneMeshesRef.current.filter((m) => m.id !== second.id),
      selectedMeshIds: [first.id],
    }, false);
    log("result", `Bridge: connected ${first.cage.name} to ${second.cage.name} (${bridged.faces.length} faces).`);
  } else {
    applyToSubD(
      name,
      (c) => bridgeSubDR7(c, undefined, { distance: dist }),
      (c) => `Bridge: bridged the top face of ${c.name} outward by ${fmt2(dist)} (${c.faces.length} faces).`,
    );
  }
  return true;
}
if (name === "SubDCrease" || name === "RemoveCrease") {
  const faceRaw = Math.round(num(["FaceIndex"], -1));
  const faceIndex = faceRaw >= 0 ? faceRaw : undefined;
  applyToSubD(
    name,
    (c) => (name === "SubDCrease" ? creaseSubDR7(c, undefined, faceIndex) : removeCreaseR7(c, undefined, faceIndex)),
    (c) =>
      `${name}: ${c.name} now has ${c.creases?.length ?? 0} creased edge(s) — subdivision keeps them sharp.`,
  );
  return true;
}
if (name === "InsertEdge") {
  const faceRaw = Math.round(num(["FaceIndex"], -1));
  const faceIndex = faceRaw >= 0 ? faceRaw : undefined;
  applyToSubD(
    name,
    (c) => insertSubDEdgeR7(c, faceIndex),
    (c) => `InsertEdge: split a face of ${c.name} with a new edge (${c.vertices.length} cage verts, ${c.faces.length} faces).`,
  );
  return true;
}
if (name === "Reflect") {
  const point = vec(["Point", "Center", "Origin"], [0, 0, 0]);
  const normal = vec(["Normal", "Direction"], [1, 0, 0]);
  applyToSubD(
    name,
    (c) => reflectSubDR7(c, point, normal),
    (c) => `Reflect: mirrored ${c.name} across the plane through ${fmtVec(point)} (normal ${fmtVec(normal)}).`,
  );
  return true;
}
if (name === "OffsetSubD") {
  try {
    const [{parseSubDOffset}, {offsetSubDControlPoints}] = await Promise.all([
      import("../../core/geometry/subdOffsetCommand"), import("../../core/geometry/subdOffset"),
    ]);
    const opts = parseSubDOffset(rawArgs, rhinoOptionsRef.current.units);
    const snapshot = sceneMeshesRef.current;
    const selected = new Set(selectedMeshIdsRef.current);
    const sources = snapshot.filter(m => selected.has(m.id));
    if (!sources.length || sources.length !== selected.size || selectedCurveIdsRef.current.length ||
        nativeSubDSelectionRef.current.length || sources.some(m => !subdCagesRef.current.has(m.id) ||
          hiddenMeshIdsRef.current.includes(m.id) || lockedMeshIdsRef.current.includes(m.id) ||
          deletedMeshIdsRef.current.includes(m.id))) {
      throw Error("OffsetSubD: select only visible, unlocked whole SubDs.");
    }
    const outputs = sources.flatMap(source =>
      offsetSubDControlPoints(subdCagesRef.current.get(source.id)!, opts).map(cage => ({source,cage})));
    const nextCages = new Map(subdCagesRef.current);
    const existing = new Set(allMeshesNow().map(m => m.id));
    const copies = outputs.map(({source,cage}) => {
      const id = uid("mesh");
      if (existing.has(id) || nextCages.has(id)) throw Error("OffsetSubD: object ID collision.");
      cage.name = uniqueMeshName(cage.name);
      nextCages.set(id,cage);
      const {opacity,roughness,metalness,layer,color} = source;
      return {...subdCageToMesh(cage,id),opacity,roughness,metalness,layer,color};
    });
    const ids = copies.map(m => m.id);
    pushHistory();
    subdCagesRef.current = nextCages;
    commit({sceneMeshes:[...snapshot,...copies],selectedMeshIds:ids,selectedCurveIds:[]},false);
    lastCreatedIdsRef.current = ids;
    log("result", `OffsetSubD: created ${ids.length} independent ControlPoints copies. Smooth surface distance is approximate.`);
  } catch (error) {
    log("error", error instanceof Error ? error.message : String(error));
  }
  return true;
}
if (name === "SubDDisplayToggle") {
  const targets = resolveSubDEntries();
  if (targets.length === 0) {
    log("info", "SubDDisplayToggle: no SubD object yet — run SubDBox/SubDSphere first.");
    return true;
  }
  const modeRaw = (options["Mode"] ?? "toggle").toLowerCase();
  const mode = (modeRaw === "smooth" || modeRaw === "box" || modeRaw === "flat" ? modeRaw : "toggle") as
    | "smooth"
    | "box"
    | "toggle";
  const flipped = targets.map(({ id, cage }) => ({ id, cage: toggleSubDDisplayR7(cage, mode) }));
  commitSubDEntries(flipped);
  for (const entry of flipped) {
    log("result", `${entry.cage.name}: SubD display: ${entry.cage.smooth ? "Smooth" : "Box Cage"}`);
  }
  return true;
}
if (name === "Knife") {
  const ids = selectedMeshIdsRef.current;
  const id = ids[0];
  const resolve = () => id && sceneMeshesRef.current.some(m => m.id===id) &&
    ![...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current].includes(id)
      ? subdCagesRef.current.get(id) : undefined;
  const source = resolve();
  if (hasExplicitArgs || !id || ids.length!==1 || !source || nativeSubDSelectionRef.current.length) {
    log("info","Knife: select one editable SubD object. Only opposite-edge quad strips; no arguments or through-cut.");
    return true;
  }
  const { knifeSubDStrip } = await import("../../core/geometry/subdKnifeStrip");
  if (source!==resolve()) return true;
  cancelInteractiveSession();
  stopSubDPostSelect();
  beginKnife({id,source,resolve,knife:knifeSubDStrip,render:subdCageToMesh,commit: cage => {
    commitSubDEntries([{id,cage}]);
    log("result", "Knife: split "+(cage.faces.length-source.faces.length)+" quad(s), both sides retained.");
  }});
  return true;
}
if (name === "MatchSubD") {
  if (hasExplicitArgs) {
    log("info", "MatchSubD: use the interactive boundary picker; no scripted arguments.");
    return true;
  }
  const { matchSubDEdges } = await import("../../core/geometry/matchSubDEdges");
  cancelInteractiveSession();
  stopSubDPostSelect();
  const picks = nativeSubDSelectionRef.current;
  syncNativeSubDSelection([]);
  beginMatch({
    resolve: id => sceneMeshesRef.current.some(m => m.id === id) &&
      !hiddenMeshIdsRef.current.includes(id) && !lockedMeshIdsRef.current.includes(id) &&
      !deletedMeshIdsRef.current.includes(id) ? subdCagesRef.current.get(id) : undefined,
    match: matchSubDEdges,
    render: subdCageToMesh,
    commit: (id,cage) => {
      commitSubDEntries([{id,cage}]);
      log("result", "MatchSubD: updated source control positions only.");
    },
  }, picks);
  return true;
}
if (name === "SoftTransform") {
  const centre = vec(["Center", "Centre", "Point"], [0, 0, 5]);
  const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 5]);
  const radius = num(["Radius", "Falloff"], 10);
  applyToSubD(
    name,
    (c) => softTransformR7(c, { center: centre, delta, radius }),
    (c) => `SoftTransform: soft-moved ${c.name} around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
  );
  return true;
}
if (name === "SelSubD") {
  const live = new Set(allMeshesNow().map((m) => m.id));
  const ids = [...subdCagesRef.current.keys()].filter((id) => live.has(id));
  if (ids.length === 0) {
    log("info", "SelSubD: no SubD objects in the scene yet.");
  } else {
    commit({ selectedMeshIds: ids, selectedCurveIds: [] });
    log("result", `SelSubD: selected ${ids.length} SubD object(s).`);
  }
  return true;
}
if (name === "QuadRemesh") {
  const target = Math.round(num(["TargetFaces", "Faces", "Count"], 200));
  if (resolveSubDEntries().length > 0) {
    applyToSubD(
      name,
      (c) => {
        const remeshed = quadRemeshR7(c, target);
        remeshed.name = c.name;
        return remeshed;
      },
      (c) => `QuadRemesh: remeshed ${c.name} into a clean quad cage (${c.faces.length} faces, ${c.vertices.length} verts).`,
    );
    return true;
  }
  const meshTarget = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
  if (meshTarget) {
    const cage = quadRemeshR7(clone(meshTarget), target);
    cage.layer = activeLayerRef.current;
    const created = createSubDObject(cage);
    commit({
      hiddenMeshIds: hiddenMeshIdsRef.current.includes(meshTarget.id)
        ? hiddenMeshIdsRef.current
        : [...hiddenMeshIdsRef.current, meshTarget.id],
      selectedMeshIds: [created.id],
    });
    log("result", `QuadRemesh: remeshed ${meshTarget.name} -> ${created.name} (${cage.faces.length} quad faces).`);
    return true;
  }
  const fallback = quadRemeshR7(createSubDBoxCage(10, 10, 10, centerVec()), target);
  fallback.layer = activeLayerRef.current;
  createSubDObject(fallback);
  log("info", "QuadRemesh: scene empty — remeshed a default SubDBox into quads.");
  return true;
}
if (name === "NurbsSphere" || name === "NurbsTorus") {
  const mesh =
    name === "NurbsSphere"
      ? createPrimitiveMesh("sphere", { ...options, Segments: "40" })
      : createPrimitiveMesh("torus", { ...options, Segments: "40" });
  mesh.name = name === "NurbsSphere" ? "NURBS Sphere" : "NURBS Torus";
  finishCreatedMesh(mesh, mesh.name, name === "NurbsSphere" ? MESH_COLORS.Sphere : MESH_COLORS.Torus);
  log(
    "info",
    `${mesh.name}: high-precision NURBS surface (40 segments) — PointsOn shows control points, ToMesh converts to mesh.`,
  );
  return true;
}
if (name === "SubDExtrude" || name === "ExtrudeSubD") {
  const dist = num(["Height", "Distance", "H", "D"], 10);
  const target = resolveSubDEntries()[0];
  if (!target) {
    const base = createSubDBoxCage(10, 10, 10, centerVec());
    base.layer = activeLayerRef.current;
    createSubDObject(extrudeSubDFace(base, dist));
    log(
      "info",
      `SubDExtrude: no SubD selected — created a SubDBox and extruded its top face by ${fmt2(dist)}.`,
    );
    return true;
  }
  applyToSubD(
    name,
    (c) => extrudeSubDFace(c, dist),
    (c) =>
      `SubDExtrude: extruded top face of ${c.name} by ${fmt2(dist)} (${c.vertices.length} cage verts, ${c.faces.length} faces).`,
  );
  return true;
}
if (name === "SubDInset" || name === "SubDBevel" || name === "Bevel") {
  const isBevel = name === "SubDBevel" || name === "Bevel";
  const ratio = num(["Ratio"], isBevel ? 0.15 : 0.2);
  applyToSubD(
    name,
    (c) => (isBevel ? bevelSubDFace(c, ratio) : insetSubDFace(c, ratio)),
    (c) =>
      `${name}: ${isBevel ? "beveled" : "inset"} top face of ${c.name} (ratio ${fmt2(ratio)}, ${c.faces.length} faces).`,
  );
  return true;
}
if (name === "SubDReflect" || name === "SubDMirror") {
  applyToSubD(
    name,
    (c) => reflectSubDCage(c),
    (c) => `SubDReflect: mirrored ${c.name} across the X=0 symmetry plane (${c.faces.length} faces).`,
  );
  return true;
}
if (name === "SubDTab" || name === "ToggleSubD" || name === "Tab") {
  const targets = resolveSubDEntries();
  if (targets.length === 0) {
    log(
      "info",
      "SubDTab: no SubD object yet — run SubDBox/SubDSphere first, then Tab toggles Smooth/Box Cage.",
    );
    return true;
  }
  const flipped = targets.map(({ id, cage }) => {
    const next = cloneSubDCage(cage);
    next.smooth = !next.smooth;
    return { id, cage: next };
  });
  commitSubDEntries(flipped);
  for (const entry of flipped) {
    log(
      "result",
      `${entry.cage.name}: SubD display: ${entry.cage.smooth ? "Smooth" : "Box Cage"}`,
    );
  }
  return true;
}
if (name === "ToNURBS") {
  const selectedMesh = resolveSelected()[0];
  const subdTarget =
    selectedSubDEntries()[0] ?? (selectedMesh ? undefined : resolveSubDEntries()[0]);
  if (subdTarget) {
    const nurbsCage = cloneSubDCage(subdTarget.cage);
    nurbsCage.smooth = true;
    nurbsCage.level = 3;
    nurbsCage.name = `${subdTarget.cage.name} (NURBS)`;
    const mesh = subdCageToMesh(nurbsCage, subdTarget.id);
    const inScene = sceneMeshesRef.current.some((m) => m.id === subdTarget.id);
    commit({
      sceneMeshes: inScene
        ? sceneMeshesRef.current.map((m) => (m.id === subdTarget.id ? mesh : m))
        : [...sceneMeshesRef.current, mesh],
      selectedMeshIds: [subdTarget.id],
    });
    subdCagesRef.current.delete(subdTarget.id);
    lastCreatedIdsRef.current = [subdTarget.id];
    log(
      "result",
      `ToNURBS: converted ${subdTarget.cage.name} -> ${nurbsCage.name} (smooth level 3, ${Math.round(mesh.indices.length / 3)} triangles).`,
    );
    return true;
  }
  const meshTarget = selectedMesh ?? allMeshesNow().slice(-1)[0];
  if (!meshTarget) {
    const mesh = createPrimitiveMesh("sphere", { ...options, Segments: "40" });
    mesh.name = "NURBS Sphere";
    finishCreatedMesh(mesh, mesh.name, MESH_COLORS.Sphere);
    log("info", "ToNURBS: scene empty — created a default NURBS Sphere.");
    return true;
  }
  const baked = bakeTransformed(
    [meshTarget],
    (m) => {
      const converted = clone(m);
      converted.name = `${m.name} (NURBS)`;
      return converted;
    },
    "replace",
  );
  const nextArch = { ...archPropsMapRef.current };
  const nid = baked.newIds[0];
  if (nid && nid !== meshTarget.id && nextArch[meshTarget.id]) nextArch[nid] = nextArch[meshTarget.id];
  commit({
    sceneMeshes: baked.sceneMeshes,
    hiddenMeshIds: baked.hiddenMeshIds,
    selectedMeshIds: baked.newIds,
    archPropsMap: nextArch,
  });
  lastCreatedIdsRef.current = baked.newIds;
  log("result", `ToNURBS: converted ${meshTarget.name} -> ${meshTarget.name} (NURBS) (triangulated preview).`);
  return true;
}
if (name === "ToSubD") {
  if (selectedSubDEntries().length > 0) {
    log("info", "ToSubD: selection is already a SubD object.");
    return true;
  }
  const meshTarget = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
  if (meshTarget) {
    const cage = toSubDR7(clone(meshTarget));
    cage.layer = activeLayerRef.current;
    const created = createSubDObject(cage);
    commit({
      hiddenMeshIds: hiddenMeshIdsRef.current.includes(meshTarget.id)
        ? hiddenMeshIdsRef.current
        : [...hiddenMeshIdsRef.current, meshTarget.id],
      selectedMeshIds: [created.id],
    });
    log(
      "result",
      `ToSubD: converted ${meshTarget.name} -> editable SubD cage ${created.name} (${cage.vertices.length} verts, ${cage.faces.length} faces) — Tab toggles Smooth/Box.`,
    );
    return true;
  }
  const curveTarget = resolveSelectedCurve();
  if (curveTarget) {
    const cage = toSubDR7(clone(curveTarget));
    cage.layer = activeLayerRef.current;
    createSubDObject(cage);
    log("result", `ToSubD: converted curve ${curveTarget.name ?? ""} into a SubD cage.`);
    return true;
  }
  const fallback = createSubDBoxCage(10, 10, 10, centerVec());
  fallback.layer = activeLayerRef.current;
  createSubDObject(fallback);
  log("info", "ToSubD: scene empty — created a default SubDBox cage.");
  return true;
}
if (name === "ToMesh") {
  const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
  if (!target) {
    const mesh = createPrimitiveMesh("box", { ...options });
    mesh.name = "Box";
    finishCreatedMesh(mesh, mesh.name, MESH_COLORS.Box);
    log("info", "ToMesh: scene empty — created a default Box mesh.");
    return true;
  }
  const baked = bakeTransformed(
    [target],
    (m) => {
      const converted = clone(m);
      converted.name = `${m.name} Mesh`;
      return converted;
    },
    "replace",
  );
  const nextArch = { ...archPropsMapRef.current };
  const nid = baked.newIds[0];
  if (nid && nid !== target.id && nextArch[target.id]) nextArch[nid] = nextArch[target.id];
  commit({
    sceneMeshes: baked.sceneMeshes,
    hiddenMeshIds: baked.hiddenMeshIds,
    selectedMeshIds: baked.newIds,
    archPropsMap: nextArch,
  });
  subdCagesRef.current.delete(target.id);
  if (nid) subdCagesRef.current.delete(nid);
  lastCreatedIdsRef.current = baked.newIds;
  log("result", `${name}: converted ${target.name} → Mesh (triangulated preview).`);
  return true;
}

if (name === "Fillet" || name === "Chamfer") {
  const lines = resolveSelectedCurves();
  if (groupEditCtxRef.current || blockInstancesRef.current.some(b => lines.some(c => b.objectIds.includes(c.id!)))) {
    log("error", `${name}: use standalone lines outside block and group editing.`);
    return true;
  }
  setActivePrompt(null);
  setLastCommand(name);
  const units = rhinoOptionsRef.current.units;
  if (name === "Chamfer") {
    // resolveSelectedCurves follows scene order; asymmetric distances follow selection order.
    const ids = selectedCurveIdsRef.current;
    lines.sort((a,b) => ids.indexOf(a.id!) - ids.indexOf(b.id!));
    applyInteractiveOutcome(beginChamfer(lines, rawArgs, units, hasExplicitArgs));
  } else applyInteractiveOutcome(beginFillet(lines, options, units, hasExplicitArgs));
  return true;
}

// Both interactive and explicit-height extrusion consume one profile.
// Same-named CAD layers can contain plan and section curves in either order.
if (name === "ExtrudeCrv" && selectedCurveIdsRef.current.length > 1) {
  const count = selectedCurveIdsRef.current.length;
  log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
    ? `ExtrudeCrv：已选 ${count} 条曲线。请只选一条曲线；生成实体请选单条闭合平面轮廓。`
    : `ExtrudeCrv: ${count} curves selected. Select one curve. For a solid, choose one closed planar profile.`);
  return true;
}

if (name === "ExtrudeCrv") {
  // Only committed, visible, unlocked scene curves qualify. Never infer
  // consent from a lone scene object or a blueprint preview.
  const profiles = resolveSelectedCurves();
  const profile = profiles[0];
  if (profiles.length !== 1 || !profile?.id) {
    log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? "ExtrudeCrv：请先选中一条可见且未锁定的曲线，再运行拉伸。"
      : "ExtrudeCrv: select one visible, unlocked curve first.");
    return true;
  }
  if (!hasExplicitArgs) {
    beginInteractiveSession(name, { ...options }, [], clone(profile));
    return true;
  }
  const typed = explicitExtrusionOptions(rawArgs, rhinoOptionsRef.current.units);
  const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
  if ("error" in typed) {
    log("error", typed.error === "solid" ? (zh
      ? "ExtrudeCrv：Solid 只能指定一次，取值为 Yes 或 No。"
      : "ExtrudeCrv: specify Solid=Yes or Solid=No once.")
      : "ExtrudeCrv: enter a finite nonzero height along Z, e.g. Height=150mm.");
    return true;
  }
  if (typed.solid === "yes" && !profile.closed) {
    log("error", zh ? "ExtrudeCrv：Solid=Yes 需要闭合平面轮廓。"
      : "ExtrudeCrv: Solid=Yes needs a closed planar profile.");
    return true;
  }
  const mesh = extrudeCurveLocal(profile, typed.height, typed.solid !== "no");
  if (!mesh.positions.length) {
    log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? "ExtrudeCrv：轮廓含重复点或拉伸后退化，请检查轮廓和拉伸方向。"
      : "ExtrudeCrv: repeated points or degenerate extrusion. Check the profile and direction.");
    return true;
  }
  // Keep the authored profile; transfer the selection to the new shell
  // in the same transaction, as the interactive extrusion does.
  finishCreatedMesh(mesh, name, MESH_COLORS[name], undefined, "mesh-only");
  return true;
}

  return false;
}
