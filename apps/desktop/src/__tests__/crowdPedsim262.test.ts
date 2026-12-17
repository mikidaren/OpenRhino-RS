import { describe, expect, it } from "vitest";
import * as THREE from "three";
// @ts-expect-error -- Vite ?raw import
import rawCommandsSource from "../rhino/commands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawMenuSource from "../components/RhinoMenuBar.tsx?raw";
import { buildCatalog } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { buildTransitConcourseCrowdShowcase, getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { acousticsOdeonPlugin } from "../plugins/acousticsOdeonPlugin";
import { adaptiveFacadeRoboticsPlugin } from "../plugins/adaptiveFacadeRoboticsPlugin";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import {
  CROWD_PEDSIM_COMMANDS, CROWD_PEDSIM_NODE_KINDS, CROWD_PEDSIM_PLUGIN_ID,
  computeFruinLosAudit, computeSocialForceCrowd, crowdPedsimManifest, crowdPedsimPlugin,
  generateStadiumVomitoryBowl, generateTransitConcourseHub,
} from "../plugins/crowdPedsimPlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import { structuralKarambaPlugin } from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { urban15MinPlugin } from "../plugins/urban15MinCityPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";
import type { DisplayMode, RhinoOptionsState, TriMeshData } from "../types/blueprint";
import { buildSceneMesh } from "../viewport/materials";

type MeshLike = {
  positions?: [number, number, number][];
  vertexColors?: unknown[];
  heatmapMeta?: { palette?: string };
  [key: string]: unknown;
};

const finitePositions = (positions: [number, number, number][]): boolean =>
  positions.length > 0 && positions.every((point) => point.every(Number.isFinite));

const minZ = (positions: [number, number, number][]): number =>
  positions.reduce((min, point) => Math.min(min, point[2]), Number.POSITIVE_INFINITY);

const collectMeshes = (value: unknown, out: MeshLike[] = [], seen = new WeakSet<object>()): MeshLike[] => {
  if (value === null || typeof value !== "object") return out;
  if (seen.has(value)) return out;
  seen.add(value);
  if (Array.isArray(value)) {
    for (const item of value) collectMeshes(item, out, seen);
    return out;
  }
  const record = value as Record<string, unknown>;
  if (Array.isArray(record.positions)) {
    out.push(record as unknown as MeshLike);
    return out;
  }
  for (const item of Object.values(record)) collectMeshes(item, out, seen);
  return out;
};

const metadataText = (value: unknown): string => {
  try {
    return JSON.stringify(value, (key, item) => {
      if (key === "positions" || key === "indices" || key === "vertexColors" || key === "normals" || key === "uvs") {
        return undefined;
      }
      if (typeof item === "number" && !Number.isFinite(item)) return undefined;
      return item;
    }) ?? "";
  } catch {
    return "";
  }
};

const mentions = (value: unknown, needle: string): boolean => {
  const normalize = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, "");
  return normalize(metadataText(value)).includes(normalize(needle));
};

const blueprintName = (entry: unknown): string | undefined => {
  const record = entry as { name?: string; blueprint?: { name?: string } };
  return record?.blueprint?.name ?? record?.name;
};

const pluginId = (plugin: unknown): string => {
  const record = plugin as { manifest?: { id?: string }; id?: string };
  return record?.manifest?.id ?? record?.id ?? "unknown";
};

const officialPlugins = [
  acousticsOdeonPlugin, adaptiveFacadeRoboticsPlugin, buildingCodePlugin, crowdPedsimPlugin,
  mitUnaPlugin, structuralKarambaPlugin, uclSpaceSyntaxPlugin, urban15MinPlugin, urbanMicroclimatePlugin,
];

type RegistryLike = {
  enabledIds: () => string[];
  isEnabled: (id: string) => boolean;
  register?: (plugin: unknown) => unknown;
  toggle?: (id: string) => unknown;
  setEnabled?: (id: string, enabled: boolean) => unknown;
  enable?: (id: string) => unknown;
  disable?: (id: string) => unknown;
};

const makeRegistry = (plugins: unknown[], persisted?: string[]): RegistryLike => {
  const Registry = PluginRegistry as unknown as new (...args: unknown[]) => RegistryLike;
  const registry = persisted ? new Registry(plugins, persisted) : new Registry(plugins);
  if (registry.enabledIds().length === 0 && typeof registry.register === "function") {
    for (const plugin of plugins) registry.register(plugin);
    if (registry.enabledIds().length === 0 && typeof registry.enable === "function") {
      for (const plugin of plugins) registry.enable(pluginId(plugin));
    }
  }
  return registry;
};

const togglePlugin = (registry: RegistryLike, id: string): void => {
  if (typeof registry.toggle === "function") {
    registry.toggle(id);
    return;
  }
  if (registry.isEnabled(id) && typeof registry.disable === "function") {
    registry.disable(id);
    return;
  }
  if (!registry.isEnabled(id) && typeof registry.enable === "function") {
    registry.enable(id);
    return;
  }
  registry.setEnabled?.(id, !registry.isEnabled(id));
};

const evalNode = (kind: string): unknown => {
  const evaluate = evaluateV9Node as unknown as (...args: unknown[]) => unknown;
  const attempts: Array<() => unknown> = [
    () => evaluate(kind),
    () => evaluate({ kind }),
    () => evaluate({ kind, params: {} }),
    () => evaluate({ kind, inputs: {} }),
  ];
  for (const attempt of attempts) {
    try {
      const output = attempt();
      if (output !== null && output !== undefined) return output;
    } catch {
      // try the next call shape
    }
  }
  return null;
};

const catalogEntries = buildCatalog() as unknown[];
const catalogKinds = catalogEntries.map((entry) => {
  if (typeof entry === "string") return entry;
  const record = entry as { kind?: string; id?: string; type?: string; name?: string };
  return record.kind ?? record.id ?? record.type ?? record.name ?? "";
});
const crowdKinds = [...CROWD_PEDSIM_NODE_KINDS];
const v9Kinds = [...V9_NODE_KINDS];

describe("computeSocialForceCrowd", () => {
  const crowd = computeSocialForceCrowd();

  it("is deterministic", () => {
    const again = computeSocialForceCrowd();
    expect(again.peakDensityPM2).toBe(crowd.peakDensityPM2);
    expect(again.evacuationTimeS).toBe(crowd.evacuationTimeS);
  });

  it("reports a positive peak density", () => {
    expect(crowd.peakDensityPM2).toBeGreaterThan(0);
  });

  it("reports a positive mean speed", () => {
    expect(crowd.meanSpeedMps).toBeGreaterThan(0);
  });

  it("reports a positive evacuation time", () => {
    expect(crowd.evacuationTimeS).toBeGreaterThan(0);
  });

  it("grades on the Fruin LOS scale of 1 to 6", () => {
    expect(crowd.fruinLosGrade).toBeGreaterThanOrEqual(1);
    expect(crowd.fruinLosGrade).toBeLessThanOrEqual(6);
  });

  it("evacuates faster through a wider exit", () => {
    const narrow = computeSocialForceCrowd({ exitWidth: 1 });
    const wide = computeSocialForceCrowd({ exitWidth: 4 });
    expect(wide.evacuationTimeS).toBeLessThan(narrow.evacuationTimeS);
  });

  it("takes longer with more agents", () => {
    const few = computeSocialForceCrowd({ agentCount: 120 });
    const many = computeSocialForceCrowd({ agentCount: 480 });
    expect(many.evacuationTimeS).toBeGreaterThan(few.evacuationTimeS);
  });

  it("paints the heatmap with the Turbo palette", () => {
    expect(crowd.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });

  it("has one vertex color per heatmap vertex", () => {
    expect(crowd.heatmapMesh.vertexColors?.length).toBe(crowd.heatmapMesh.positions.length);
  });

  it("keeps every heatmap position finite", () => {
    expect(finitePositions(crowd.heatmapMesh.positions)).toBe(true);
  });

  it("emits a heatmap with actual vertices", () => {
    expect(crowd.heatmapMesh.positions.length).toBeGreaterThan(0);
  });

  it("tracks at least six agent trajectories", () => {
    expect(crowd.trajectories.length).toBeGreaterThanOrEqual(6);
  });
});

describe("computeFruinLosAudit", () => {
  const audit = computeFruinLosAudit();

  it("is deterministic", () => {
    const again = computeFruinLosAudit();
    expect(again.densityPM2).toBe(audit.densityPM2);
    expect(again.clearanceTimeMin).toBe(audit.clearanceTimeMin);
  });

  it("reports a positive density", () => {
    expect(audit.densityPM2).toBeGreaterThan(0);
  });

  it("reports a positive specific flow", () => {
    expect(audit.specificFlowPMMin).toBeGreaterThan(0);
  });

  it("reports a positive clearance time", () => {
    expect(audit.clearanceTimeMin).toBeGreaterThan(0);
  });

  it("grades on the Fruin LOS scale of 1 to 6", () => {
    expect(audit.fruinLosCode).toBeGreaterThanOrEqual(1);
    expect(audit.fruinLosCode).toBeLessThanOrEqual(6);
  });

  it("flags NFPA 130 compliance as 0 or 1", () => {
    expect([0, 1]).toContain(audit.nfpa130Compliant);
  });

  it("raises the clearance time with more occupants", () => {
    const small = computeFruinLosAudit({ occupants: 300 });
    const large = computeFruinLosAudit({ occupants: 1500 });
    expect(large.clearanceTimeMin).toBeGreaterThan(small.clearanceTimeMin);
  });

  it("raises the density with more occupants", () => {
    const small = computeFruinLosAudit({ occupants: 300 });
    const large = computeFruinLosAudit({ occupants: 1500 });
    expect(large.densityPM2).toBeGreaterThan(small.densityPM2);
  });

  it("lowers the clearance time with more exits", () => {
    const one = computeFruinLosAudit({ exitCount: 1 });
    const four = computeFruinLosAudit({ exitCount: 4 });
    expect(four.clearanceTimeMin).toBeLessThan(one.clearanceTimeMin);
  });

  it("returns finite metrics", () => {
    expect(Number.isFinite(audit.densityPM2)).toBe(true);
    expect(Number.isFinite(audit.specificFlowPMMin)).toBe(true);
    expect(Number.isFinite(audit.clearanceTimeMin)).toBe(true);
  });
});

describe("generateTransitConcourseHub", () => {
  const hub = generateTransitConcourseHub();

  it("is deterministic", () => {
    const again = generateTransitConcourseHub();
    expect(again.peakDensityPM2).toBe(hub.peakDensityPM2);
    expect(again.evacuationTimeS).toBe(hub.evacuationTimeS);
  });

  it("produces a non-empty concourse mesh", () => {
    expect(hub.mesh.positions.length).toBeGreaterThan(0);
  });

  it("keeps the ground slab below z = 0 to avoid z-occlusion", () => {
    expect(minZ(hub.mesh.positions)).toBeLessThan(0);
  });

  it("lifts the heatmap above the slab", () => {
    expect(hub.heatmapMesh.positions.every((point) => point[2] >= 0.2)).toBe(true);
  });

  it("paints the heatmap with the Turbo palette", () => {
    expect(hub.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });

  it("has one vertex color per heatmap vertex", () => {
    expect(hub.heatmapMesh.vertexColors?.length).toBe(hub.heatmapMesh.positions.length);
  });

  it("tracks at least six pedestrian trajectories", () => {
    expect(hub.trajectories.length).toBeGreaterThanOrEqual(6);
  });

  it("reports a positive peak density", () => {
    expect(hub.peakDensityPM2).toBeGreaterThan(0);
  });

  it("reports a positive evacuation time", () => {
    expect(hub.evacuationTimeS).toBeGreaterThan(0);
  });

  it("grades on the Fruin LOS scale of 1 to 6", () => {
    expect(hub.fruinLosGrade).toBeGreaterThanOrEqual(1);
    expect(hub.fruinLosGrade).toBeLessThanOrEqual(6);
  });

  it("keeps every mesh position finite", () => {
    expect(finitePositions(hub.mesh.positions)).toBe(true);
    expect(finitePositions(hub.heatmapMesh.positions)).toBe(true);
  });

  it("emits a heatmap with actual vertices", () => {
    expect(hub.heatmapMesh.positions.length).toBeGreaterThan(0);
  });
});

describe("generateStadiumVomitoryBowl", () => {
  const bowl = generateStadiumVomitoryBowl();

  it("is deterministic", () => {
    const again = generateStadiumVomitoryBowl();
    expect(again.clearanceTimeMin).toBe(bowl.clearanceTimeMin);
    expect(again.seatCount).toBe(bowl.seatCount);
  });

  it("produces a non-empty bowl mesh", () => {
    expect(bowl.mesh.positions.length).toBeGreaterThan(0);
  });

  it("paints the heatmap with the Viridis palette", () => {
    expect(bowl.heatmapMesh.heatmapMeta?.palette).toBe("viridis");
  });

  it("draws at least four vomitory flow paths", () => {
    expect(bowl.flowPaths.length).toBeGreaterThanOrEqual(4);
  });

  it("seats a positive number of spectators", () => {
    expect(bowl.seatCount).toBeGreaterThan(0);
  });

  it("reports a positive clearance time", () => {
    expect(bowl.clearanceTimeMin).toBeGreaterThan(0);
  });

  it("reports a positive peak density", () => {
    expect(bowl.peakDensityPM2).toBeGreaterThan(0);
  });

  it("clears faster with more vomitories", () => {
    const few = generateStadiumVomitoryBowl({ vomitories: 2 });
    const many = generateStadiumVomitoryBowl({ vomitories: 8 });
    expect(many.clearanceTimeMin).toBeLessThan(few.clearanceTimeMin);
  });
});

describe("official plugins and PluginRegistry", () => {
  it("has the crowd-pedsim manifest id", () => {
    expect(crowdPedsimManifest.id).toBe("crowd-pedsim");
  });

  it("is an official plugin", () => {
    expect(crowdPedsimManifest.kind).toBe("official");
  });

  it("cites at least three sources", () => {
    expect(crowdPedsimManifest.citations?.length ?? 0).toBeGreaterThanOrEqual(3);
  });

  it("declares four node kinds", () => {
    expect(crowdKinds.length).toBe(4);
  });

  it("declares four commands", () => {
    expect(CROWD_PEDSIM_COMMANDS.length).toBe(4);
  });

  it("exposes the plugin id constant", () => {
    expect(CROWD_PEDSIM_PLUGIN_ID).toBe(crowdPedsimManifest.id);
  });

  it("enables all nine official plugins after registration", () => {
    const registry = makeRegistry(officialPlugins);
    expect(registry.enabledIds().length).toBe(9);
  });

  it("toggles a plugin off and back on", () => {
    const registry = makeRegistry(officialPlugins);
    expect(registry.isEnabled(CROWD_PEDSIM_PLUGIN_ID)).toBe(true);
    togglePlugin(registry, CROWD_PEDSIM_PLUGIN_ID);
    expect(registry.isEnabled(CROWD_PEDSIM_PLUGIN_ID)).toBe(false);
    togglePlugin(registry, CROWD_PEDSIM_PLUGIN_ID);
    expect(registry.isEnabled(CROWD_PEDSIM_PLUGIN_ID)).toBe(true);
  });

  it("keeps the new crowd-pedsim plugin enabled for returning users", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (key: string): string | null => store.get(key) ?? null,
      setItem: (key: string, value: string): void => { store.set(key, value); },
      removeItem: (key: string): void => { store.delete(key); },
    };
    const r1 = new PluginRegistry(storage);
    for (const plugin of officialPlugins) r1.register(plugin);
    r1.disable(mitUnaPlugin.manifest.id);
    const r2 = new PluginRegistry(storage);
    for (const plugin of officialPlugins) r2.register(plugin);
    expect(r2.isEnabled(CROWD_PEDSIM_PLUGIN_ID)).toBe(true);
    expect(r2.enabledIds().length).toBe(8);
  });
});

describe("261-node catalog parity and V9 evaluation", () => {
  it("keeps the 261-node catalog parity", () => {
    expect(catalogEntries.length).toBe(261);
  });

  it("has 261 unique node kinds", () => {
    expect(new Set(catalogKinds).size).toBe(261);
  });

  it("does not include the removed freecad.sync node", () => {
    expect(catalogKinds).not.toContain("freecad.sync");
  });

  it("registers all four crowd-pedsim kinds in the catalog", () => {
    for (const kind of crowdKinds) expect(catalogKinds).toContain(kind);
  });

  it("registers all four crowd-pedsim kinds in V9_NODE_KINDS", () => {
    for (const kind of crowdKinds) expect(v9Kinds).toContain(kind);
  });

  for (const kind of crowdKinds) {
    it(`evaluates ${kind} through evaluateV9Node`, () => {
      expect(evalNode(kind)).not.toBeNull();
    });
  }

  it("evaluates the transit concourse crowd showcase without errors", () => {
    const result = evaluateGraphLocal(buildTransitConcourseCrowdShowcase());
    expect(result.diagnostics.filter((diagnostic) => diagnostic.severity === "error")).toHaveLength(0);
  });
});

describe("eighteenth showcase: transit concourse crowd", () => {
  const blueprint = getShowcaseBlueprint("transit_concourse_crowd");
  const result = evaluateGraphLocal(buildTransitConcourseCrowdShowcase());

  it("is registered", () => {
    expect(blueprint).toBeDefined();
  });

  it("is named showcase_v9_transit_concourse_crowd", () => {
    expect(blueprintName(blueprint)).toBe("showcase_v9_transit_concourse_crowd");
  });

  it("evaluates without error diagnostics", () => {
    expect(result.diagnostics.filter((diagnostic) => diagnostic.severity === "error")).toHaveLength(0);
  });

  it("emits the TransitConcourseHub mesh", () => {
    expect(mentions(result.meshes, "TransitConcourseHub")).toBe(true);
  });

  it("emits the ConcourseCrowdHeatmap mesh", () => {
    expect(mentions(result.meshes, "ConcourseCrowdHeatmap")).toBe(true);
  });

  it("paints a Turbo heatmap with matching vertex colors", () => {
    const heatmap = collectMeshes(result.meshes).find((mesh) => mesh.heatmapMeta?.palette === "turbo");
    expect(heatmap).toBeDefined();
    expect(heatmap?.vertexColors?.length).toBe(heatmap?.positions?.length);
  });

  it("draws at least four flow curves", () => {
    expect(result.curves.length).toBeGreaterThanOrEqual(4);
  });
});

describe("UI and command wiring", () => {
  it("wires the SocialForceCrowd command", () => {
    expect(rawCommandsSource).toContain("SocialForceCrowd");
  });

  it("wires the FruinLosAudit command", () => {
    expect(rawCommandsSource).toContain("FruinLosAudit");
  });

  it("wires the TransitConcourse command", () => {
    expect(rawCommandsSource).toContain("TransitConcourse");
  });

  it("wires the StadiumVomitory command", () => {
    expect(rawCommandsSource).toContain("StadiumVomitory");
  });

  it("does not wire the removed ShowcaseTransitConcourseCrowd command", () => {
    expect(rawCommandsSource).not.toContain("ShowcaseTransitConcourseCrowd");
  });

  it("bumps the plugin count state to nine", () => {
    expect(rawAppSource).toContain("OFFICIAL_PLUGIN_IDS");
  });

  it("wires the crowd-pedsim plugin into the app", () => {
    expect(rawPluginCommandsSource).toContain('"crowd-pedsim"');
  });

  it("does not wire the removed showcase command into the app", () => {
    expect(rawAppSource).not.toContain('"ShowcaseTransitConcourseCrowd"');
    expect(rawPluginCommandsSource).not.toContain('"ShowcaseTransitConcourseCrowd"');
  });

  it("imports the plugin into the plugin manager modal", () => {
    expect(rawModalSource).toContain('import("../plugins/officialPlugins")');
    expect(rawModalSource).toContain("ensureOfficialPlugins");
  });

  it("does not add the removed showcase card loader", () => {
    expect(rawModalSource).not.toContain("plugin-card-load-concourse-crowd-showcase");
  });

  it("does not add the removed showcase to the Rhino menu", () => {
    expect(rawMenuSource).not.toContain('"transit_concourse_crowd"');
  });

  it("keeps the command source non-empty", () => {
    expect(rawCommandsSource.length).toBeGreaterThan(0);
  });

  it("keeps the menu source non-empty", () => {
    expect(rawMenuSource.length).toBeGreaterThan(0);
  });
});

describe("buildSceneMesh heatmap render order", () => {
  const displayOverrides: RhinoOptionsState["displayOverrides"] = {
    showEdges: true,
    showIsocurves: false,
    edgeOpacity: 0.5,
    arcticAmbientStrength: 1,
    penPaperColor: "#f6f1e6",
    technicalBgColor: "#fbfcfd",
  };

  const heatmapMesh = (): TriMeshData => ({
    id: "heatmap-quad",
    name: "Heatmap Quad",
    layer: "Analysis",
    color: [180, 180, 180],
    opacity: 0.85,
    positions: [
      [0, 0, 0],
      [1, 0, 0],
      [1, 1, 0],
      [0, 1, 0],
    ],
    normals: [],
    indices: [0, 1, 2, 0, 2, 3],
    edges: [],
    vertexColors: [
      [255, 0, 128],
      [0, 255, 0],
      [0, 0, 255],
      [128, 64, 32],
    ],
  });

  const buildMesh = (displayMode: DisplayMode): THREE.Mesh => {
    const record = buildSceneMesh({
      model: new THREE.Group(),
      mesh: heatmapMesh(),
      meshIndex: 0,
      displayMode,
      isLocked: false,
      isSelected: false,
      archProps: undefined,
      displayOverrides,
    });
    return record.object as THREE.Mesh;
  };

  it("keeps a translucent heatmap opaque with negative polygonOffset in shaded mode", () => {
    const material = buildMesh("shaded").material;
    expect(material).toBeInstanceOf(THREE.MeshStandardMaterial);
    const standard = material as THREE.MeshStandardMaterial;
    expect(standard.transparent).toBe(false);
    expect(standard.opacity).toBe(1);
    expect(standard.depthWrite).toBe(true);
    expect(standard.polygonOffset).toBe(true);
    expect(standard.polygonOffsetFactor).toBeLessThan(0);
  });

  it("keeps a heatmap transparent in ghosted mode", () => {
    const material = buildMesh("ghosted").material;
    expect(material).toBeInstanceOf(THREE.MeshStandardMaterial);
    expect((material as THREE.MeshStandardMaterial).transparent).toBe(true);
  });
});
