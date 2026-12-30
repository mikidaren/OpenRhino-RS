import type { PluginScene } from "./scene";
import type { PluginInvocation, PluginManifest } from "./sdk";

declare const __TOMO_BUILD_COMMIT__: string | null;

export type SolverBackend = "rust-bvh" | "analytic" | "hybrid";

/** Dimensionless energy fractions. A missing measurement stays unknown. */
export interface SurfacePhysics {
  source: string;
  temperatureC?: number;
  albedo?: number;
  emissivity?: number;
  absorption?: number;
}

export interface MaterialCalibration {
  materials?: Readonly<Record<string, SurfacePhysics>>;
  objects?: Readonly<Record<string, SurfacePhysics>>;
}

export function surfacePhysics(scene: PluginScene, calibration: MaterialCalibration) {
  if (!scene || typeof scene !== "object") return [];
  const graph = scene.native?.metadata;
  const materials = new Map<string, string>();
  if (graph && (graph as { status?: string }).status === "ready") {
    const ready = graph as { layers?: unknown; objects?: unknown };
    const layers = new Map(
      Array.isArray(ready.layers)
        ? (ready.layers as Array<{ id?: unknown; material?: unknown }>).map(layer => [
            String(layer?.id ?? ""),
            typeof layer?.material === "string" ? layer.material : "",
          ])
        : [],
    );
    for (const obj of Array.isArray(ready.objects) ? ready.objects : []) {
      if (!obj || typeof obj !== "object") continue;
      const record = obj as { material_source?: unknown; material?: unknown; layer?: unknown; entityId?: unknown };
      const id = record.material_source === "object"
        ? (typeof record.material === "string" ? record.material : undefined)
        : layers.get(String(record.layer ?? ""));
      const entityId = typeof record.entityId === "string" ? record.entityId : String(record.entityId ?? "");
      if (id) materials.set(entityId, id);
    }
  }
  const meshes = Array.isArray(scene.meshes) ? scene.meshes : [];
  const archPropsMap = scene.archPropsMap && typeof scene.archPropsMap === "object" ? scene.archPropsMap : {};
  const objectsCal = calibration && typeof calibration === "object" ? calibration.objects : undefined;
  const materialsCal = calibration && typeof calibration === "object" ? calibration.materials : undefined;
  return meshes.map(({ id }) => {
    const meshId = typeof id === "string" ? id : String(id ?? "");
    const materialId = materials.get(meshId)
      ?? (Object.prototype.hasOwnProperty.call(archPropsMap, meshId)
        ? (archPropsMap as Record<string, { materialId?: string }>)[meshId]?.materialId
        : undefined);
    const hasObject = !!objectsCal && typeof objectsCal === "object"
      && Object.prototype.hasOwnProperty.call(objectsCal, meshId);
    const object = hasObject ? (objectsCal as Record<string, SurfacePhysics>)[meshId] : undefined;
    const hasMaterial = !!materialId && !!materialsCal && typeof materialsCal === "object"
      && Object.prototype.hasOwnProperty.call(materialsCal, materialId);
    const material = hasMaterial ? (materialsCal as Record<string, SurfacePhysics>)[materialId as string] : undefined;
    const sample = object ?? material;
    if (!sample || typeof sample !== "object") return { id: meshId, materialId, physics: null };
    const source = typeof (sample as SurfacePhysics).source === "string" ? (sample as SurfacePhysics).source : "";
    if (!source.trim()) throw new Error(`Missing calibration source for ${meshId}`);
    if (sample.temperatureC !== undefined && (!Number.isFinite(sample.temperatureC) || sample.temperatureC <= -273.15))
      throw new Error(meshId + ": invalid temperatureC");
    for (const key of ["albedo", "emissivity", "absorption"] as const) {
      const value = (sample as SurfacePhysics)[key];
      if (value !== undefined && (typeof value !== "number" || !Number.isFinite(value) || value < 0 || value > 1)) {
        throw new Error(`${meshId}: ${key} must be a fraction in [0,1]`);
      }
    }
    return { id: meshId, materialId, physics: { ...sample } };
  });
}

export interface ExperimentInput {
  algorithmVersion: string;
  seed: number;
  scene: PluginScene;
  calibration?: MaterialCalibration;
}

export function experimentManifest(
  manifest: PluginManifest,
  invocation: Pick<PluginInvocation, "name" | "parameters" | "options">,
  input: ExperimentInput,
) {
  if (!input || typeof input !== "object") throw new Error("Missing experiment input");
  if (!Number.isSafeInteger(input.seed)) throw new Error("Experiment seed must be a safe integer");
  if (typeof input.algorithmVersion !== "string" || !input.algorithmVersion.trim()) throw new Error("Missing algorithm version");
  const scene = input.scene;
  if (!scene || typeof scene !== "object") throw new Error("Missing experiment scene");
  if (!manifest || typeof manifest !== "object") throw new Error("Missing plugin manifest");
  const invocationSafe = invocation && typeof invocation === "object" ? invocation : { name: "", parameters: {}, options: {} };
  return structuredClone({
    schema: "tomo.experiment/1" as const,
    timestamp: new Date().toISOString(),
    commit: __TOMO_BUILD_COMMIT__,
    plugin: { id: manifest.id, version: manifest.version, backend: manifest.solverBackend },
    algorithmVersion: input.algorithmVersion,
    command: invocationSafe.name,
    seed: input.seed,
    parameters: invocationSafe.parameters,
    options: invocationSafe.options,
    scene: {
      documentId: scene.native?.documentId, revision: scene.native?.revision,
      worldUnits: scene.worldUnits, bounds: scene.bounds, sun: scene.sun,
      unavailable: scene.native?.unavailable,
      ...(scene.assetInstances && { assetInstances: scene.assetInstances, displayUnits: scene.displayUnits }),
      surfaces: surfacePhysics(scene, input.calibration ?? {}),
    },
  });
}

export type ExperimentManifest = ReturnType<typeof experimentManifest>;