import { describe, expect, it } from "vitest";
import { retiredBlueprintTree } from "./retiredBlueprintImports";
// @ts-expect-error -- Vite ?raw import
import useSubDEdgeFilterSource from "../app/useSubDEdgeFilter.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import appSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewportSource from "../components/Viewport3D.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import subdKeySource from "../core/geometry/subdKey.ts?raw";
// @ts-expect-error -- Vite ?raw import
import invertSubObjectsSource from "../app/invertSubObjects.ts?raw";
// @ts-expect-error -- Vite ?raw import
import guardedEdgePickSource from "../app/rhino/guardedEdgePick.ts?raw";
// @ts-expect-error -- Vite ?raw import
import moveSubDGuardedSource from "../app/rhino/moveSubDGuarded.ts?raw";
// @ts-expect-error -- Vite ?raw import
import stageInsertRingSource from "../app/stageInsertRing.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subDExactLoopSource from "../app/subDExactLoop.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdChainSessionSource from "../app/subdChainSession.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdComponentTransformSource from "../app/subdComponentTransform.ts?raw";
// @ts-expect-error -- Vite ?raw import
import matchSubDEdgesSource from "../core/geometry/matchSubDEdges.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdBoundaryCurtainSource from "../core/geometry/subdBoundaryCurtain.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdBridgeCagesSource from "../core/geometry/subdBridgeCages.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdEdgeTypesSource from "../core/geometry/subdEdgeTypes.ts?raw";
// @ts-expect-error -- Vite ?raw import
import subdStitchOpenSource from "../core/geometry/subdStitchOpen.ts?raw";

function staticValueImports(source: string): string[] {
  const matches = [...source.matchAll(/^\s*import\s+(?!type\b)[\s\S]*?\bfrom\s+["']([^"']+)["']/gm)];
  return matches.map((m) => m[1]);
}

describe("TOMO3D Architecture Surgery Wave 1 budgets", () => {
  it("keeps frozen Blueprint evaluators out of production source, including workers and lazy paths", () => {
    expect(retiredBlueprintTree(new URL("../", import.meta.url)),
      "Production Blueprint evaluation must use the shared Rust kernel").toEqual([]);
  });

  it("keeps App.tsx and Viewport3D.tsx within line ceilings", () => {
    const appLines = appSource.split(/\r?\n/).length;
    const vpLines = viewportSource.split(/\r?\n/).length;
    expect(appLines).toBeLessThanOrEqual(12750);
    expect(vpLines).toBeLessThanOrEqual(6500);
  });

  it("keeps lazy chrome, command modules, SKP exchange, and subd.ts out of App.tsx static value imports", () => {
    const imports = staticValueImports(appSource);
    const forbidden = [
      "./components/RhinoOptionsModal",
      "./components/ReferenceImagesPanel",
      "./components/SketchupToolStrip",
      "./components/SketchupChrome",
      "./cad/skpExchange",
      "./cad/readSkp",
      "./plugins/buildingCodePlugin",
      "./core/geometry/subd",
      "./app/subdRegionSession",
      "./app/subdChainSession",
      "./app/invertSubObjects",
      "./core/referenceImage",
      "./core/projectIO",
      "./core/sketchRectangleProject",
      "./cad/tomoCad",
      "./core/geometry/subdR7",
    ];
    for (const target of forbidden) {
      expect(imports, `App.tsx must not statically value-import ${target}`).not.toContain(target);
    }
    expect(imports.some((s) => s.startsWith("./app/commands/"))).toBe(false);
  });

  it("installs the SketchUp rectangle pilot adapters in the same render as opt-in", () => {
    // These bindings are used immediately by SuperLine and P. A cold lazy
    // adapter can deny a valid split or a saved divided face until it resolves.
    expect(appSource).toMatch(/makeDividerEditor\.current=regionPilot\s*\?/);
    expect(appSource).toMatch(/rectangleRegionStoreRef\.current=regionPilot\s*\?/);
  });

  it("keeps useSubDEdgeFilter.tsx free of static value imports from subdEdgeFilter", () => {
    const imports = staticValueImports(useSubDEdgeFilterSource);
    expect(imports, "useSubDEdgeFilter.tsx must not statically value-import ./subdEdgeFilter").not.toContain("./subdEdgeFilter");
  });

  it("keeps subdKey.ts and decoupled leaf modules free of static value imports from subd.ts", () => {
    const leaves: Array<[string, string]> = [
      ["core/geometry/subdKey.ts", subdKeySource],
      ["app/invertSubObjects.ts", invertSubObjectsSource],
      ["app/rhino/guardedEdgePick.ts", guardedEdgePickSource],
      ["app/rhino/moveSubDGuarded.ts", moveSubDGuardedSource],
      ["app/stageInsertRing.ts", stageInsertRingSource],
      ["app/subDExactLoop.ts", subDExactLoopSource],
      ["app/subdChainSession.ts", subdChainSessionSource],
      ["app/subdComponentTransform.ts", subdComponentTransformSource],
      ["core/geometry/matchSubDEdges.ts", matchSubDEdgesSource],
      ["core/geometry/subdBoundaryCurtain.ts", subdBoundaryCurtainSource],
      ["core/geometry/subdBridgeCages.ts", subdBridgeCagesSource],
      ["core/geometry/subdEdgeTypes.ts", subdEdgeTypesSource],
      ["core/geometry/subdStitchOpen.ts", subdStitchOpenSource],
    ];
    for (const [rel, src] of leaves) {
      const imports = staticValueImports(src);
      const leaksSubd = imports.some((s) => /(?:^|\/)subd$/.test(s));
      expect(leaksSubd, `${rel} must not statically value-import subd.ts`).toBe(false);
    }
  });
});
