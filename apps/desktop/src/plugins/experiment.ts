import type { PluginScene } from "./scene";
import type { PluginInvocation, PluginManifest } from "./sdk";

declare const __TOMO_BUILD_COMMIT__: string | null;

export type SolverBackend = "rust-bvh" | "analytic" | "hybrid";

/** Dimensionless energy fractions. A missing measurement stays unknown. */
export interface SurfacePhysics {
  source: string;
  albedo?: number;
  emissivity?: number;
  absorption?: number;
}

export interface MaterialCalibration {
  materials?: Readonly<Record<string, SurfacePhysics>>;
  objects?: Readonly<Record<string, SurfacePhysics>>;
}

export function surfacePhysics(scene: PluginScene, calibration: MaterialCalibration) {
  const graph = scene.native?.metadata;
  const materials = new Map<string, string>();
  if (graph?.status === "ready") {
    const layers = new Map(graph.layers.map(layer => [layer.id, layer.material]));
    for (const obj of graph.objects) {
      const id = obj.material_source === "object" ? obj.material : layers.get(obj.layer);
      if (id) materials.set(obj.entityId, id);
    }
  }
  return scene.meshes.map(({ id }) => {
    const materialId = materials.get(id) ?? scene.archPropsMap[id]?.materialId;
    const object = Object.prototype.hasOwnProperty.call(calibration.objects ?? {}, id) ? calibration.objects?.[id] : undefined;
    const material = materialId && Object.prototype.hasOwnProperty.call(calibration.materials ?? {}, materialId)
      ? calibration.materials?.[materialId] : undefined;
    const sample = object ?? material;
    if (!sample) return { id, materialId, physics: null };
    if (!sample.source.trim()) throw new Error(`Missing calibration source for ${id}`);
    for (const key of ["albedo", "emissivity", "absorption"] as const) {
      const value = sample[key];
      if (value !== undefined && (!Number.isFinite(value) || value < 0 || value > 1)) {
        throw new Error(`${id}: ${key} must be a fraction in [0,1]`);
      }
    }
    return { id, materialId, physics: { ...sample } };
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
  if (!Number.isSafeInteger(input.seed)) throw new Error("Experiment seed must be a safe integer");
  if (!input.algorithmVersion.trim()) throw new Error("Missing algorithm version");
  const { scene } = input;
  return structuredClone({
    schema: "tomo.experiment/1" as const,
    timestamp: new Date().toISOString(),
    commit: __TOMO_BUILD_COMMIT__,
    plugin: { id: manifest.id, version: manifest.version, backend: manifest.solverBackend },
    algorithmVersion: input.algorithmVersion,
    command: invocation.name,
    seed: input.seed,
    parameters: invocation.parameters,
    options: invocation.options,
    scene: {
      documentId: scene.native?.documentId, revision: scene.native?.revision,
      worldUnits: scene.worldUnits, bounds: scene.bounds, sun: scene.sun,
      unavailable: scene.native?.unavailable,
      surfaces: surfacePhysics(scene, input.calibration ?? {}),
    },
  });
}

export type ExperimentManifest = ReturnType<typeof experimentManifest>;
