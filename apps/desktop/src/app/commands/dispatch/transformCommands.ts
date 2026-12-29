import type { CommandLog,CommandCommit } from "./commandContracts";
import { copiedBlockPatch } from "../../blockCopy";
import { explicitArrayComplete } from "../../../rhino/rectangularArray";
import { copiedArchProps } from "../../copiedArchProps";
import { stageAffineSubDCages } from "../../affineSubDCages";
import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { transformMeshLocal } from "../../../api/bridge";
import { polarCenter } from "../../../rhino/polarAxis";
import { explicitScaleRotate,scaleRotateUsage } from "../../../rhino/explicitScaleRotate";
import { explicitTwist,twistUsage } from "../../../rhino/explicitTwist";
import { explicitScale1D } from "../../../rhino/scale1dExplicit";
import type { TriMeshData,RhinoOptionsState,CurveData,ModelingAids,ArchObjectProps } from "../../../types/blueprint";
import { explicitCopyTranslation,explicitMoveTranslation,copyTranslationUsage,moveTranslationUsage } from "../../../rhino/namedTranslation";
import { fmt2,fmtVec,uid } from "../../sceneHelpers";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { SubDCage } from "../../../core/geometry/subdKey";
import { cloneCopiedGroups } from "../../groupCopy";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { BlockInstance, ObjectGroup } from "../../appHelpers";
import type { CurveTransformOptions,Pt } from "../../types";
import type { Tomo3DBlockInstance } from "../../../core/projectIO";
import type { SessionStepOutcome } from "../../../rhino/interactive";
import type { ParsedCommand } from "../../../rhino/commands";
import type { CPlanePt } from "../../../viewport/cplane";

export interface TransformsPorts {
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  hiddenMeshIdsRef: { readonly current: string[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  activeLayerRef: React.MutableRefObject<string>;
  aidsRef: React.MutableRefObject<ModelingAids>;
  archPropsMapRef: React.MutableRefObject<Record<string, ArchObjectProps>>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  groupsRef?: React.MutableRefObject<ObjectGroup[]>;
  groupEditCtxRef?: React.MutableRefObject<GroupEditContext>;
  historyLinksRef: React.MutableRefObject<Map<string, string>>;
  log: CommandLog;
  commit: CommandCommit;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurves: () => CurveData[];
  curveTransform: (c: CurveData, opts: CurveTransformOptions) => CurveData;
  curveOptsFromCommand: (cmdName: string, vec: (aliases: string[], fallback: Pt) => Pt) => CurveTransformOptions;
  bakeTransformed: (sources: TriMeshData[], transform: (m: TriMeshData) => TriMeshData, mode: "replace" | "copy") => { sceneMeshes: TriMeshData[]; hiddenMeshIds: string[]; newIds: string[]; };
  commitLinearArray: (targets: string[] | undefined, options: Record<string, string>, label?: string) => void;
  prepareMove: (ids: readonly string[], delta: Pt, moveCurves?: boolean) => { ok: false; error: string; } | { movedCurves: Map<string, CurveData>; ok: true; moved: Map<string, TriMeshData>; patch: { blockInstances: Tomo3DBlockInstance[]; } | { blockInstances?: undefined; }; } | undefined;
  applyInteractiveOutcome: (outcome: SessionStepOutcome, edgeReceipt?: Readonly<{ curve: CurveData; segmentIndex: number; point: Pt; }> | undefined, rimReceipt?: Readonly<{ source: TriMeshData; edgeId: string; t: number; point: [number, number, number]; }> | undefined) => void;
}
export interface TransformsInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  centerVec: (fallback?: Pt) => Pt;
  polarAxis: { error: string; normal?: undefined; } | { normal: undefined; error?: undefined; } | { normal: CPlanePt; error?: undefined; } | undefined;
}

export function routeTransforms(ports: TransformsPorts, input: TransformsInput): CommandRouteResult {
  const {
    rhinoOptionsRef, hiddenMeshIdsRef, sceneCurvesRef, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, activeLayerRef, aidsRef, archPropsMapRef, lastCreatedIdsRef, subdCagesRef,
    blockInstancesRef, historyLinksRef, log, commit, refuseRectangleLegacyEdit, allMeshesNow,
    resolveSelected, resolveSelectedCurves, curveTransform, curveOptsFromCommand, bakeTransformed,
    commitLinearArray, prepareMove, applyInteractiveOutcome,
  } = ports;
  const { parsed, name, options, num, vec, centerVec, polarAxis } = input;
  /* ---- Transforms on the selection ---- */
  const transformNames = new Set([
    "Move",
    "Copy",
    "Rotate",
    "Rotate3D",
    "Scale",
    "Scale1D",
    "Mirror",
    "Twist",
    "ArrayLinear",
    "ArrayPolar",
  ]);
  if (transformNames.has(name)) {
    const sources = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
    const curveSources = resolveSelectedCurves();
    if (refuseRectangleLegacyEdit(name,sources.map(mesh=>mesh.id))) return;
    const lockedSkipped =
      selectedMeshIdsRef.current.length + selectedCurveIdsRef.current.length -
      sources.length - curveSources.length;
    if (sources.length === 0 && curveSources.length === 0) {
      log(
        "error",
        `${name}: no objects selected${lockedSkipped > 0 ? " (locked objects are skipped)" : ""} — click objects in the viewport or run SelAll first.`,
      );
      return;
    }
    if (name === "Scale1D") {
      const ids = [...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])];
      const result = explicitScale1D(parsed.rawArgs, ids, rhinoOptionsRef.current.units);
      if (result.status === "commit") applyInteractiveOutcome(result);
      else log("error", result.logMessage ?? "Scale1D: invalid arguments.");
      return;
    }
    let fn: (m: TriMeshData) => TriMeshData;
    let mode: "replace" | "copy" = "replace";
    let verb = name;
    let affine: Parameters<typeof transformMeshLocal>[1] | undefined;
    switch (name) {
      case "Move":
      case "Copy": {
        const delta = name === "Copy" ? explicitCopyTranslation(parsed.rawArgs) : explicitMoveTranslation(parsed.rawArgs);
        if (delta === null) {
          const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
          log("error", name === "Copy" ? copyTranslationUsage(zh) : moveTranslationUsage(zh));
          return;
        }
        affine = { translate: delta };
        fn = (m) => transformMeshLocal(m, affine!);
        if (name === "Copy") mode = "copy";
        verb = `${name} ${fmtVec(delta)}`;
        break;
      }
      case "Rotate":
      case "Scale": {
        const transform=explicitScaleRotate(name,parsed.rawArgs);
        if(!transform) {
          log("error",scaleRotateUsage(name,rhinoOptionsRef.current.appearance.language==="zh-CN"));
          return;
        }
        const {value,pivot,rotateDeg,copy}=transform;
        if(copy) mode="copy";
        affine=name==="Rotate" ? {rotateDeg,pivot} : {scale:[value,value,value],pivot};
        fn=m=>transformMeshLocal(m,affine!);
        verb=name==="Rotate" ? `Rotate ${fmt2(value)}°` : `Scale ×${fmt2(value)}`;
        break;
      }
      case "Rotate3D": {
        const angle = num(["Angle", "AngleDeg", "Degrees"], NaN);
        if (!Number.isFinite(angle)) {
          log("error", "Rotate3D: enter Angle=<degrees> and optional Axis=x,y,z Center=x,y,z.");
          return;
        }
        const pivot = vec(["Center", "Centre", "Origin", "Point", "Base"], [0, 0, 0]);
        const axisRaw = vec(["Axis", "Direction"], [0, 0, 1]);
        const len = Math.hypot(axisRaw[0], axisRaw[1], axisRaw[2]);
        if (!(len > 1e-12)) { log("error", "Rotate3D: Axis must be nonzero."); return; }
        const rotateAxis: Pt = [axisRaw[0] / len, axisRaw[1] / len, axisRaw[2] / len];
        const copyVal = (options.Copy ?? options.copy ?? "").toLowerCase();
        const copy = /^(yes|true|on|1)$/.test(copyVal);
        applyInteractiveOutcome({
          status: "commit", session: null, logMessage: `Rotate3D ${fmt2(angle)}°`,
          transformAction: {
            kind: "rotate", targetIds: [...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])],
            rotateDegZ: angle, rotateAxis, pivot, copy,
          },
        });
        return;
      }
      case "Mirror": {
        const modeMatch = /(?:^|\s)mode\s*=\s*([^\s]*)/ig;
        const modeValues = [...parsed.rawArgs.matchAll(modeMatch)].map((m) => m[1].toLowerCase());
        let modeNormal: Pt | undefined;
        if (modeValues.length > 1) {
          log("error", "Mirror: use one Mode=Horizontal or Mode=Vertical. Model unchanged.");
          return;
        }
        if (modeValues.length === 1) {
          if (modeValues[0] === "horizontal") modeNormal = [0, 1, 0];
          else if (modeValues[0] === "vertical") modeNormal = [1, 0, 0];
          else {
            log("error", "Mirror: Mode supports Horizontal or Vertical. Model unchanged.");
            return;
          }
        }
        const copy = [...parsed.rawArgs.matchAll(/(?:^|\s)copy\s*=\s*([^\s]*)/ig)].map((m) => m[1].toLowerCase());
        if (copy.length > 1 || (copy.length && !/^(yes|no|on|off|true|false)$/.test(copy[0]))) {
          log("error", "Mirror: use one Copy=Yes or Copy=No. Model unchanged.");
          return;
        }
        if (copy[0] === "yes" || copy[0] === "on" || copy[0] === "true") mode = "copy";
        const pivot = vec(["Point", "Center", "Origin", "Pivot"], [0, 0, 0]);
        const normal = modeNormal ?? vec(["Normal", "PlaneNormal"], [0, 0, 1]);
        affine = { mirrorNormal: normal, pivot };
        fn = (m) => transformMeshLocal(m, affine!);
        verb = "Mirror";
        break;
      }
      case "Twist": {
        const twist = viewportInteractionProfile() === "rhino"
          ? explicitTwist(parsed.rawArgs, options)
          : { angle: num(["Angle", "Twist", "TwistDeg"], 90), pivot: centerVec() };
        if (!twist) {
          log("error", twistUsage(rhinoOptionsRef.current.appearance.language === "zh-CN"));
          return;
        }
        const { angle, pivot } = twist;
        fn = (m) => transformMeshLocal(m, { twistDeg: angle, pivot });
        verb = `Twist ${fmt2(angle)}°`;
        break;
      }
      case "ArrayLinear": {
        if (!explicitArrayComplete(parsed,"linear")) {
          log("error","ArrayLinear: use Count and Step=x,y,z, or run ArrayLinear on its own to pick spacing.");
          return;
        }
        commitLinearArray([...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])], options);
        return;
      }
      default: {
        if (!explicitArrayComplete(parsed,"polar")) {
          log("error","ArrayPolar: use Count, Center=x,y,z and Angle, or run ArrayPolar on its own for the point picker.");
          return;
        }
        // Explicit ArrayPolar shares the interactive copy transaction, never replace the source.
        const targetIds = [...sources.map(m=>m.id),...curveSources.flatMap(c=>c.id ? [c.id] : [])];
        const center = polarCenter(options.Center);
        if (!center) {
          log("error","ArrayPolar: expected Center=x,y,z."); return;
        }
        applyInteractiveOutcome({status:"commit",session:null,transformAction:{kind:"array_polar",
          targetIds,pivot:center,polarNormal:polarAxis?.normal,arrayCount:Number(options.Count),rotateDegZ:Number(options.Angle)}});
        return;
      }
    }
    /* RecordHistory: children of the transformed sources follow live. */
    const historyLinks = historyLinksRef.current;
    const sourceIds = new Set([...sources.map((m) => m.id), ...curveSources.map((c) => c.id ?? "")]);
    const descendantIds = new Set<string>();
    let frontier = [...sourceIds];
    while (mode === "replace" && aidsRef.current.recordHistory && frontier.length > 0) {
      const nextFrontier: string[] = [];
      for (const [child, parent] of historyLinks) {
        if (frontier.includes(parent) && !sourceIds.has(child) && !descendantIds.has(child)) {
          descendantIds.add(child);
          nextFrontier.push(child);
        }
      }
      frontier = nextFrontier;
    }
    const placement = (name === "Move" || name === "Copy") && affine?.translate
      ? prepareMove([...sources.map(m => m.id), ...descendantIds,
          ...(name === "Move" ? curveSources.flatMap(c => c.id ? [c.id] : []) : [])],
          affine.translate, name === "Move") : undefined;
    if (placement && !placement.ok) { log("error", name + ": " + placement.error); return; }
    const baked = bakeTransformed(sources, m => placement?.moved.get(m.id) ?? fn(m), mode);
    let nextCurves = [...sceneCurvesRef.current];
    const newCurveIds: string[] = [];
    for (const curve of curveSources) {
      const transformed = placement?.movedCurves.get(curve.id!) ?? curveTransform(curve,
        (name==="Move" || name==="Copy" || name==="Scale" || name==="Rotate") && affine
          ? affine : curveOptsFromCommand(name,vec));
      if (mode === "copy") {
        transformed.id = uid("crv");
        transformed.name = `${curve.name || name}_Copy`;
      } else {
        transformed.id = curve.id;
        transformed.name = curve.name;
      }
      transformed.layer = curve.layer || activeLayerRef.current;
      if (mode === "copy") nextCurves.push(transformed);
      else nextCurves = nextCurves.map((c) => (c.id === curve.id ? transformed : c));
      newCurveIds.push(transformed.id as string);
    }
    const childSources = allMeshesNow().filter((m) => descendantIds.has(m.id) &&
      !lockedMeshIdsRef.current.includes(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
    const childBaked =
      childSources.length > 0 ? bakeTransformed(childSources, m => placement?.moved.get(m.id) ?? fn(m), "replace") : null;
    let finalSceneMeshes = baked.sceneMeshes;
    let finalHiddenIds = baked.hiddenMeshIds;
    if (childBaked) {
      const changed = new Set(childBaked.newIds);
      const childById = new Map(childBaked.sceneMeshes.filter(m => changed.has(m.id)).map((m) => [m.id, m] as const));
      finalSceneMeshes = finalSceneMeshes.map((m) => childById.get(m.id) ?? m);
      for (const m of childBaked.sceneMeshes) {
        if (!finalSceneMeshes.some((s) => s.id === m.id)) finalSceneMeshes.push(m);
      }
      finalHiddenIds = Array.from(new Set([...finalHiddenIds, ...childBaked.hiddenMeshIds]));
    }
    commit({
      ...(mode === "copy"
        ? copiedBlockPatch(blockInstancesRef.current, placement, sources, baked.newIds, () => uid("blk"))
        : placement?.patch),
      ...(mode === "copy" && ports.groupsRef ? (() => {
        const idMap = new Map<string, string>();
        sources.forEach((src, i) => { if (baked.newIds[i]) idMap.set(src.id, baked.newIds[i]!); });
        curveSources.forEach((src, i) => { if (src.id && newCurveIds[i]) idMap.set(src.id, newCurveIds[i]!); });
        const activeName = ports.groupEditCtxRef?.current?.kind === "group" ? ports.groupEditCtxRef.current.name : undefined;
        const nextGroups = cloneCopiedGroups(ports.groupsRef.current, idMap, activeName);
        return nextGroups ? { groups: nextGroups } : {};
      })() : {}),
      subdCages: affine ? stageAffineSubDCages(
        subdCagesRef.current, [...sources, ...childSources],
        [...baked.newIds, ...(childBaked?.newIds ?? [])], affine,
      ) : undefined,
      ...(name === "Mirror" && mode === "copy"
        ? { archPropsMap: copiedArchProps(archPropsMapRef.current, sources, baked.newIds) }
        : {}),
      sceneMeshes: finalSceneMeshes,
      hiddenMeshIds: finalHiddenIds,
      selectedMeshIds: baked.newIds,
      sceneCurves: nextCurves,
      selectedCurveIds: newCurveIds,
    });
    lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
    if (aidsRef.current.recordHistory) {
      sources.forEach((src, i) => {
        const newId = baked.newIds[i];
        if (newId && newId !== src.id) historyLinks.set(newId, src.id);
      });
      curveSources.forEach((src, i) => {
        const newId = newCurveIds[i];
        if (newId && newId !== src.id) historyLinks.set(newId, src.id as string);
      });
      log(
        "info",
        `RecordHistory: ${baked.newIds.length + newCurveIds.length} object(s) recorded as children of their source` +
          `${childSources.length ? `; ${childSources.length} child object(s) updated live` : ""}.`,
      );
    }
    log(
      "result",
      `${verb}: ${sources.length + curveSources.length} object(s) ${mode === "copy" ? "copied" : "transformed"}` +
        `${lockedSkipped > 0 ? ` (${lockedSkipped} locked skipped)` : ""}.`,
    );
    return;
  }
  return NEXT_COMMAND;
}
