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
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { buildingCodePlugin } from "../plugins/buildingCodePlugin";
import { mitUnaPlugin } from "../plugins/mitUnaPlugin";
import { PluginRegistry } from "../plugins/sdk";
import {
  STRUCTURAL_KARAMBA_COMMANDS, STRUCTURAL_KARAMBA_NODE_KINDS, STRUCTURAL_KARAMBA_PLUGIN_ID,
  structuralKarambaManifest, structuralKarambaPlugin,
} from "../plugins/structuralKarambaPlugin";
import { uclSpaceSyntaxPlugin } from "../plugins/uclSpaceSyntaxPlugin";
import { urbanMicroclimatePlugin } from "../plugins/urbanMicroclimatePlugin";
import type { BlueprintGraph, PinValue } from "../types/blueprint";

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

const makeGraph = (kind: string): BlueprintGraph => ({
  version: "1.0",
  name: "t",
  description: "",
  nodes: [{ id: "n1", kind, position: [0, 0], params: {} }],
  wires: [],
});

const isNonZero = (value: unknown): boolean => {
  if (value === null || value === undefined) return false;
  if (typeof value === "number") return Number.isFinite(value) && value !== 0;
  if (typeof value === "string") return value.length > 0;
  if (typeof value === "boolean") return value;
  if (Array.isArray(value)) return value.length > 0;
  if (ArrayBuffer.isView(value)) return (value as unknown as ArrayLike<number>).length > 0;
  if (typeof value === "object") {
    const record = value as AnyRecord;
    for (const key of ["positions", "vertices", "points", "path", "values", "data", "value"]) {
      if (key in record) return isNonZero(record[key] as PinValue);
    }
    return Object.keys(record).length > 0;
  }
  return true;
};

const errorDiagnostics = (result: ReturnType<typeof evaluateGraphLocal>) =>
  result.diagnostics.filter((diagnostic) => {
    const record = diagnostic as unknown as AnyRecord;
    return String(record.severity ?? record.level ?? "") === "error";
  });

const expectSingleNodeEvaluates = (kind: string): void => {
  const outputs = evaluateV9Node(kind, {});
  expect(outputs).not.toBeNull();
  expect(Object.values(outputs!).length).toBeGreaterThan(0);
  expect(Object.values(outputs!).some((value) => isNonZero(value))).toBe(true);
  const result = evaluateGraphLocal(makeGraph(kind));
  expect(errorDiagnostics(result)).toHaveLength(0);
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

describe("261-node catalog parity and local evaluation", () => {
  const catalogKinds = (): string[] =>
    buildCatalog().map((entry) => {
      if (typeof entry === "string") return entry;
      const record = entry as unknown as AnyRecord;
      return String(record.kind ?? record.id ?? record.type ?? "");
    });

  it("builds a 261-node catalog", () => {
    expect(buildCatalog()).toHaveLength(261);
  });

  it("has 261 unique node kinds", () => {
    expect(new Set(catalogKinds()).size).toBe(261);
  });

  it("does not include the removed freecad.sync node", () => {
    expect(catalogKinds()).not.toContain("freecad.sync");
  });

  it("contains all six structural kinds in the catalog", () => {
    const kinds = new Set(catalogKinds());
    for (const kind of STRUCTURAL_KINDS) expect(kinds.has(kind)).toBe(true);
  });

  it("contains all six structural kinds in V9_NODE_KINDS", () => {
    for (const kind of STRUCTURAL_KINDS) expect(includesKind(V9_NODE_KINDS, kind)).toBe(true);
  });

  it("evaluates math.truss_fea_3d", () => expectSingleNodeEvaluates("math.truss_fea_3d"));
  it("evaluates math.thrust_network_vault", () => expectSingleNodeEvaluates("math.thrust_network_vault"));
  it("evaluates math.embodied_carbon_lca", () => expectSingleNodeEvaluates("math.embodied_carbon_lca"));
  it("evaluates solid.funicular_vault_shell", () => expectSingleNodeEvaluates("solid.funicular_vault_shell"));
  it("evaluates solid.timber_gridshell", () => expectSingleNodeEvaluates("solid.timber_gridshell"));
  it("evaluates solid.topo_opt_cantilever", () => expectSingleNodeEvaluates("solid.topo_opt_cantilever"));
});

describe("showcase funicular vault blueprint", () => {
  const vaultBlueprint = (): BlueprintGraph => getShowcaseBlueprint("funicular_vault") as BlueprintGraph;
  const vaultResult = () => evaluateGraphLocal(vaultBlueprint());
  const meshName = (mesh: unknown): string => {
    const record = mesh as AnyRecord;
    const meta = record.meta as AnyRecord | undefined;
    return String(record.name ?? meta?.name ?? record.label ?? record.id ?? "");
  };

  it("returns the funicular vault showcase", () => {
    expect(getShowcaseBlueprint("funicular_vault")).toBeTruthy();
  });

  it("is named showcase_v9_funicular_vault", () => {
    expect(vaultBlueprint().name).toBe("showcase_v9_funicular_vault");
  });

  it("contains the funicular vault shell node", () => {
    expect(vaultBlueprint().nodes.some((node) => node.kind === "solid.funicular_vault_shell")).toBe(true);
  });

  it("evaluates without error diagnostics", () => {
    expect(errorDiagnostics(vaultResult())).toHaveLength(0);
  });

  it("produces at least two meshes", () => {
    expect(vaultResult().meshes.length).toBeGreaterThanOrEqual(2);
  });

  it("produces at least four curves", () => {
    expect(vaultResult().curves.length).toBeGreaterThanOrEqual(4);
  });

  it("includes the FunicularVault mesh", () => {
    expect(vaultResult().meshes.some((mesh) => /FunicularVault/i.test(meshName(mesh)))).toBe(true);
  });

  it("includes the VaultThrustHeatmap mesh with turbo vertex colors", () => {
    const heatmap = vaultResult().meshes.find((mesh) => /VaultThrustHeatmap/i.test(meshName(mesh))) as unknown as AnyRecord | undefined;
    expect(heatmap).toBeTruthy();
    const positions = heatmap!.positions as ArrayLike<number>;
    const vertexColors = heatmap!.vertexColors as ArrayLike<number>;
    expect(vertexColors.length).toBe(positions.length);
    expect((heatmap!.heatmapMeta as AnyRecord | undefined)?.palette).toBe("turbo");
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

  it("App.tsx wires the structural-karamba plugin", () => {
    expect(rawPluginCommandsSource).toContain("structural-karamba");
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
