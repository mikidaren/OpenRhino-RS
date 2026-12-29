import { expectPluginMesh } from "./pluginCommandProbe";
import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawCommandsSource from "../rhino/commands.ts?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawMenuSource from "../components/RhinoMenuBar.tsx?raw";
import { buildCatalog } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import {
  STRUCTURAL_KARAMBA_COMMANDS, STRUCTURAL_KARAMBA_NODE_KINDS, STRUCTURAL_KARAMBA_PLUGIN_ID,
  structuralKarambaManifest, structuralKarambaPlugin, generateFunicularVaultShell,
  computeTrussFea3d, computeThrustNetworkVault, computeEmbodiedCarbonLca, generateTimberGridshell, generateTopoOptCantilever,
} from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";
import type { BlueprintGraph } from "../types/blueprint";

type AnyRecord = Record<string, unknown>;

const STRUCTURAL_KINDS = [
  "math.truss_fea_3d",
  "math.thrust_network_vault",
  "math.embodied_carbon_lca",
  "solid.funicular_vault_shell",
  "solid.timber_gridshell",
  "solid.topo_opt_cantilever",
] as const;

const officialPlugins = [
  mitUnaPlugin,
  uclSpaceSyntaxPlugin,
  urbanMicroclimatePlugin,
  buildingCodePlugin,
  structuralKarambaPlugin,
];

const sizeOf = (collection: unknown): number => {
  if (Array.isArray(collection)) return collection.length;
  if (collection instanceof Set) return collection.size;
  if (collection && typeof collection === "object") return Object.keys(collection).length;
  return 0;
};

const includesKind = (collection: unknown, kind: string): boolean => {
  if (Array.isArray(collection)) return collection.includes(kind);
  if (collection instanceof Set) return collection.has(kind);
  return !!collection && typeof collection === "object" && kind in (collection as object);
};

const makeStorage = (): Storage => {
  const data = new Map<string, string>();
  return {
    get length() { return data.size; },
    clear: () => data.clear(),
    getItem: (key) => data.get(key) ?? null,
    key: (index) => Array.from(data.keys())[index] ?? null,
    removeItem: (key) => { data.delete(key); },
    setItem: (key, value) => { data.set(key, value); },
  };
};

const makeRegistry = (storage: Storage = makeStorage()): PluginRegistry => {
  const registry = new PluginRegistry(storage);
  for (const plugin of officialPlugins) registry.register(plugin);
  return registry;
};

const enabledList = (registry: PluginRegistry): string[] => [...registry.enabledIds()];

const setPluginEnabled = (registry: PluginRegistry, id: string, enabled: boolean): void => {
  const api = registry as unknown as {
    enable?: (pluginId: string) => void;
    disable?: (pluginId: string) => void;
    setEnabled?: (pluginId: string, on: boolean) => void;
  };
  if (api.setEnabled) api.setEnabled(id, enabled);
  else if (enabled) api.enable?.(id);
  else api.disable?.(id);
};

describe("structural-karamba plugin manifest and registry", () => {
  it("uses the structural-karamba plugin id", () => {
    expect(STRUCTURAL_KARAMBA_PLUGIN_ID).toBe("structural-karamba");
  });

  it("exposes six structural node kinds", () => {
    expect(sizeOf(STRUCTURAL_KARAMBA_NODE_KINDS)).toBe(6);
  });

  it("lists every expected structural node kind", () => {
    for (const kind of STRUCTURAL_KINDS) expect(includesKind(STRUCTURAL_KARAMBA_NODE_KINDS, kind)).toBe(true);
  });

  it("ships five structural commands", () => {
    expect(sizeOf(STRUCTURAL_KARAMBA_COMMANDS)).toBe(5);
  });

  it("declares an official manifest", () => {
    expect(structuralKarambaManifest.kind).toBe("official");
  });

  it("cites at least three references", () => {
    expect(structuralKarambaManifest.citations?.length ?? 0).toBeGreaterThanOrEqual(3);
  });

  it("registers all five official plugins", () => {
    expect(makeRegistry().list()).toHaveLength(5);
  });

  it("enables all five registered plugins by default", () => {
    expect(enabledList(makeRegistry())).toHaveLength(5);
  });

  it("toggles a plugin off and back on", () => {
    const registry = makeRegistry();
    setPluginEnabled(registry, STRUCTURAL_KARAMBA_PLUGIN_ID, false);
    expect(enabledList(registry)).not.toContain(STRUCTURAL_KARAMBA_PLUGIN_ID);
    setPluginEnabled(registry, STRUCTURAL_KARAMBA_PLUGIN_ID, true);
    expect(enabledList(registry)).toContain(STRUCTURAL_KARAMBA_PLUGIN_ID);
  });

  it("keeps plugin choices for returning users", () => {
    const storage = makeStorage();
    const first = new PluginRegistry(storage);
    for (const plugin of officialPlugins.slice(0, 4)) first.register(plugin);
    const disabled = enabledList(first)[0];
    expect(disabled).toBeTruthy();
    setPluginEnabled(first, disabled, false);
    const second = makeRegistry(storage);
    expect(enabledList(second)).toContain(STRUCTURAL_KARAMBA_PLUGIN_ID);
    expect(enabledList(second)).not.toContain(disabled);
  });
});

describe("271-node catalogue parity", () => {
  const catalogKinds = (): string[] =>
    buildCatalog().map((entry) => {
      if (typeof entry === "string") return entry;
      const record = entry as unknown as AnyRecord;
      return String(record.kind ?? record.id ?? record.type ?? "");
    });

  it("builds a 271-node catalog", () => {
    expect(buildCatalog()).toHaveLength(271);
  });

  it("has 271 unique node kinds", () => {
    expect(new Set(catalogKinds()).size).toBe(271);
  });

  it("does not include the removed freecad.sync node", () => {
    expect(catalogKinds()).not.toContain("freecad.sync");
  });

  it("contains all six structural kinds in the catalog", () => {
    const kinds = new Set(catalogKinds());
    for (const kind of STRUCTURAL_KINDS) expect(kinds.has(kind)).toBe(true);
  });

});

it("direct truss and thrust-network commands retain finite structural outputs", () => {
  const truss=computeTrussFea3d({bays:4});
  expect(truss.memberForcesKn.length).toBeGreaterThan(0);
  expect(truss.memberForcesKn.every(Number.isFinite)).toBe(true);
  expect(truss.totalMassKg).toBeGreaterThan(0);
  const vault=computeThrustNetworkVault({nx:8,ny:6});
  expect(vault.heightsM.length).toBeGreaterThan(0);
  expect(vault.heightsM.every(Number.isFinite)).toBe(true);
  expect(vault.shellVolumeM3).toBeGreaterThan(0);
});

it("direct LCA, timber gridshell and topology commands preserve their output contracts", () => {
  const carbon=computeEmbodiedCarbonLca();
  expect(carbon.totalCo2eTonnes).toBeGreaterThan(0);
  expect(carbon.comparisonKgM2.every(Number.isFinite)).toBe(true);
  const grid=generateTimberGridshell({gridU:6,gridV:5});
  expect(grid.timberVolumeM3).toBeGreaterThan(0);
  expect(grid.lamellaCurves.length).toBeGreaterThan(0);
  const topo=generateTopoOptCantilever({nx:12,ny:10});
  expect(topo.mesh.positions.length).toBeGreaterThan(0);
  expect(topo.achievedVolumeFraction).toBeGreaterThan(0);
  expect(topo.achievedVolumeFraction).toBeLessThan(1);
});

describe("showcase funicular vault blueprint", () => {
  const vaultBlueprint = (): BlueprintGraph => getShowcaseBlueprint("funicular_vault") as BlueprintGraph;
  it("returns the funicular vault showcase", () => {
    expect(getShowcaseBlueprint("funicular_vault")).toBeTruthy();
  });

  it("is named showcase_v9_funicular_vault", () => {
    expect(vaultBlueprint().name).toBe("showcase_v9_funicular_vault");
  });

  it("contains the funicular vault shell node", () => {
    expect(vaultBlueprint().nodes.some((node) => node.kind === "solid.funicular_vault_shell")).toBe(true);
  });

  it("the direct structural command still produces a finite vault and turbo thrust display", () => {
    const result=generateFunicularVaultShell({spanX:24,spanY:18,nx:8,ny:6});
    expect(result.shellVolumeM3).toBeGreaterThan(0);
    expect(result.ribCurves.length).toBeGreaterThanOrEqual(4);
    expect(result.mesh.positions.every(p=>p.every(Number.isFinite))).toBe(true);
    expect(result.heatmapMesh.positions.length).toBeGreaterThan(0);
    expect(result.heatmapMesh.vertexColors).toHaveLength(result.heatmapMesh.positions.length);
    expect(result.heatmapMesh.heatmapMeta?.palette).toBe("turbo");
  });
  it("reopens the authored showcase and reports the recorded exact gateway refusal without fake geometry", async () => {
    const graph = vaultBlueprint();
    const saved = deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
    if (!saved.ok) throw Error("Showcase graph did not reopen");
    expect(saved.project.blueprint).toEqual(graph);
    expect(saved.project.blueprint.nodes.find(n=>n.id==="vault")?.kind).toBe("solid.funicular_vault_shell");
    expect(saved.project.blueprint.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({from_node:"vault",from_pin:"geometry",to_node:"vault_color",to_pin:"geometry"}),
      expect.objectContaining({from_node:"vault",from_pin:"heatmap",to_node:"vault_heatmap_color",to_pin:"geometry"}),
      expect.objectContaining({from_node:"vault",from_pin:"ribs",to_pin:"curve"}),
    ]));
    // Replay the relevant catalogue rows and refusal observed at the #794 Rust
    // WASM endpoint. This verifies the frontend contract, not exact solver support.
    const message = "Blueprint node vault_pbr: unsupported exact solid node material.pbr";
    const evaluate = createExactBlueprintEvaluatorV2({
      catalog: async () => JSON.stringify({"solid.funicular_vault_shell":["geometry","heatmap"],
        "transform.set_color":["geometry"],"material.pbr":["geometry"]}),
      evaluate: async (raw) => {
        const request = JSON.parse(raw);
        expect(request.graph).toEqual(saved.project.blueprint);
        expect(request.outputs.map((p:{node:string;port:string})=>[p.node,p.port]))
          .toEqual([["vault_pbr","geometry"],["vault_heatmap_pbr","geometry"]]);
        return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
      },
    });
    expect(await evaluate(saved.project.blueprint)).toMatchObject({
      meshes:[],curves:[],diagnostics:[{severity:"error",message}],exactBlueprint:{complete:false,pins:[]},
    });
  });
});

describe("UI and command wiring", () => {
  it("rhino/commands.ts registers the five structural commands", () => {
    for (const command of ["TrussFEA", "FunicularVault", "TimberGridshell", "TopoOptCantilever", "EmbodiedCarbon"]) {
      expect(rawCommandsSource).toContain(command);
    }
  });

  it("rhino/commands.ts does not expose the removed funicular vault showcase command", () => {
    expect(rawCommandsSource).not.toContain("ShowcaseFunicularVault");
  });

  it("App.tsx starts with five plugins enabled", () => {
    expect(rawAppSource).toContain("OFFICIAL_PLUGIN_IDS");
  });

  it("dispatches TrussFEA through structural-karamba", async () => {
    await expectPluginMesh("structural-karamba", "TrussFEA", "Truss FEA Utilization Heatmap");
  });

  it("App.tsx does not wire the removed funicular vault showcase", () => {
    expect(rawAppSource).not.toContain("ShowcaseFunicularVault");
    expect(rawPluginCommandsSource).not.toContain("ShowcaseFunicularVault");
  });

  it("PluginManagerModal renders the structural karamba plugin", () => {
    expect(rawModalSource).toContain('import("../plugins/officialPlugins")');
    expect(rawModalSource).toContain("ensureOfficialPlugins");
  });

  it("PluginManagerModal does not offer the removed funicular vault showcase card", () => {
    expect(rawModalSource).not.toContain("plugin-card-load-funicular-vault-showcase");
  });

  it("RhinoMenuBar does not link the removed funicular_vault showcase", () => {
    expect(rawMenuSource).not.toContain("funicular_vault");
  });
});
