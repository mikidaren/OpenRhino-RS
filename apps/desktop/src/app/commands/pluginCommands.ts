import type { ExperimentResult } from "../../plugins/contributions";
import type { StudySink } from "../../plugins/study";
import { experimentManifest } from "../../plugins/experiment";
import { readScene, type SceneSource } from "../../plugins/scene";
import type { ArchObjectProps, CommandLogEntry, CurveData, TriMeshData } from "../../types/blueprint";
import type { DocSnapshot } from "../types";
import { clone, findOptString, uid } from "../sceneHelpers";
import { defaultArchProps } from "../../rhino/arch";
import { readParameters } from "../../plugins/parameters";
import type { PluginHostApi } from "../../plugins/sdk";
import { commandKey, isPluginManager, isBundledCommand } from "../../plugins/commandNames";

export interface PluginCommandContext {
  sceneSource: () => SceneSource;
  allMeshesNow: () => TriMeshData[];
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number]) => void;
  finishCreatedCurve: (curve: CurveData, label: string) => void;
  log: (kind: CommandLogEntry["kind"], text: string) => void;
  openPluginManager: () => void;
  setEnabledPluginCount: (count: number) => void;
  commit: (patch: Partial<DocSnapshot>) => boolean;
  uniqueMeshName: (base: string) => string;
  uniqueCurveName: (base: string) => string;
  attachAndSyncNewBlockObjects: (
    freshMeshes: TriMeshData[],
    freshCurves: CurveData[],
  ) => { extraMeshes: TriMeshData[]; extraCurves: CurveData[]; patch: Pick<DocSnapshot, "blocks" | "blockInstances"> };
  activeLayerRef: { current: string };
  archPropsMapRef: { current: Record<string, ArchObjectProps> };
  sceneMeshesRef: { readonly current: TriMeshData[] };
  sceneCurvesRef: { readonly current: CurveData[] };
  lastCreatedIdsRef: { current: string[] };
  lastCurveRef: { current: CurveData | null };
}

function createHost(ctx: PluginCommandContext): PluginHostApi {
  const {
    finishCreatedMesh, finishCreatedCurve, log, commit, uniqueMeshName, uniqueCurveName,
    attachAndSyncNewBlockObjects, activeLayerRef, archPropsMapRef, sceneMeshesRef,
    sceneCurvesRef, lastCreatedIdsRef, lastCurveRef,
  } = ctx;
  return {
    readScene: () => readScene(ctx),
    solveScene: async (meshes, query) => (await import("../../plugins/science")).solveScene(meshes, query, query.assetLayers ? ctx.sceneSource() : undefined),
    allMeshesNow: () => structuredClone(ctx.allMeshesNow()),
    finishCreatedMesh, finishCreatedCurve, log,
    publish(meshes, curves, label, resultLayer) {
      if (!meshes.length && !curves.length) return false;
      const layer = resultLayer?.trim() || activeLayerRef.current;
      const { layers } = ctx.sceneSource();
      const addLayer = resultLayer?.trim() && !layers.some(l => l.name === layer);
      const preparedMeshes = structuredClone(meshes).map((mesh) => {
        mesh.id = uid("mesh");
        mesh.layer = layer;
        mesh.name = uniqueMeshName(mesh.name || label);
        return mesh;
      });
      const preparedCurves = curves.map((curve) => {
        const stored = clone(curve);
        stored.id = uid("crv");
        stored.name = uniqueCurveName(stored.name || label);
        stored.layer = layer;
        stored.color = stored.color || [61, 211, 245];
        return stored;
      });
      const synced = attachAndSyncNewBlockObjects(preparedMeshes, preparedCurves);
      const archPropsMap = { ...archPropsMapRef.current };
      for (const mesh of [...preparedMeshes, ...synced.extraMeshes]) {
        archPropsMap[mesh.id] = defaultArchProps(mesh);
      }
      if (!commit({
        ...synced.patch,
        ...(addLayer ? { layers: [...layers, { name: layer, color: [61, 211, 245] as [number, number, number] }] } : {}),
        sceneMeshes: [...sceneMeshesRef.current, ...preparedMeshes, ...synced.extraMeshes],
        sceneCurves: [...sceneCurvesRef.current, ...preparedCurves, ...synced.extraCurves],
        selectedMeshIds: preparedMeshes.map((mesh) => mesh.id),
        selectedCurveIds: preparedCurves.map((curve) => curve.id as string),
        archPropsMap,
      })) return false;
      if (preparedMeshes.length > 0) lastCreatedIdsRef.current = preparedMeshes.map((mesh) => mesh.id);
      const lastCurve = preparedCurves[preparedCurves.length - 1];
      if (lastCurve) lastCurveRef.current = lastCurve;
      return true;
    },
  };
}

export async function executePluginCommand(
  ctx: PluginCommandContext,
  rawName: string,
  rawArgs = "",
  options?: Record<string, string>,
  sink?: StudySink,
): Promise<boolean> {
  const sdk = await import("../../plugins/sdk");
  const registry = sdk.pluginRegistry;
  const cmd = commandKey(rawName);
  const { log, setEnabledPluginCount, openPluginManager } = ctx;
  if (isPluginManager(cmd) || isBundledCommand(cmd)) {
    const { ensureOfficialPlugins } = await import("../../plugins/officialPlugins");
    const { failedIds } = await ensureOfficialPlugins(registry);
    if (failedIds.length > 0) {
      log("error", `Failed to register official plugins: ${failedIds.join(", ")}`);
    }
  }
  if (isPluginManager(cmd)) {
    setEnabledPluginCount(registry.enabledIds().length);
    openPluginManager();
    log(
      "result",
      `PlugInManager: ${registry.enabledIds().length} plug-in(s) enabled (${registry.enabledIds().join(", ") || "none"}) — toggles are hot and persisted.`,
    );
    return true;
  }
  const route = registry.resolveCommand(cmd);
  if (!route) return false;
  const { manifest, handler, name } = route;
  if (!registry.isEnabled(manifest.id)) {
    log("error", `${manifest.name} plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).`);
    return true;
  }
  const parsedOpts: Record<string, string> = { ...(options ?? {}) };
  for (const match of rawArgs.matchAll(/([A-Za-z_][\w]*)=("[^"]*"|[^\s;]+)/g)) {
    const key = match[1] as string;
    if (!(key in parsedOpts)) parsedOpts[key] = (match[2] as string).replace(/^"|"$/g, "");
  }
  const resolved: Record<string, number | boolean> = {};
  const optNum = (aliases: string[], fallback: number): number => {
    const text = findOptString(parsedOpts, aliases);
    const value = text !== undefined ? Number.parseFloat(text) : Number.NaN;
    return resolved[aliases[0]] = Number.isFinite(value) ? value : fallback;
  };
  const optBool = (aliases: string[], fallback: boolean): boolean => {
    const text = findOptString(parsedOpts, aliases)?.trim().toLowerCase();
    return resolved[aliases[0]] = !text ? fallback : !["false", "0", "no"].includes(text);
  };
  let parameters;
  try {
    parameters = readParameters(route.schema, parsedOpts);
  } catch (error) {
    log("error", String(error));
    return true;
  }
  const invocation = { name, parameters, options: parsedOpts };
  const host = createHost(ctx);
  const experiment = (input: import("../../plugins/experiment").ExperimentInput) =>
    experimentManifest(manifest, { ...invocation, parameters: { ...parameters, ...resolved } }, input);
  if (!sink) return handler({ ...invocation, optNum, optBool, host, experiment });

  // Capture inputs before results enter the document. No shared "last result" across runs.
  const scene = host.readScene();
  const messages: string[] = [];
  let calibration: import("../../plugins/experiment").MaterialCalibration | undefined;
  let data: Omit<ExperimentResult, "manifest"> | undefined;
  let error: string | undefined;
  const handled = await handler({
    ...invocation, optNum, optBool, experiment, report: (value, surfaces) => { data = value; calibration = surfaces; },
    host: { ...host, log(kind, text) {
      if (kind === "result") messages.push(text);
      if (kind === "error") error = text;
      log(kind, text);
    } },
  });
  if (error || !handled) throw new Error(error ?? "Command did not complete");
  sink({
    ...(data ?? { rows: messages.map(message => ({ message })) }),
    manifest: experiment({ scene, calibration, algorithmVersion: manifest.version, seed: Math.trunc(Number(resolved.Seed ?? parameters.Seed ?? 0)) }),
  });
  return true;
}
