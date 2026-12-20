// @ts-expect-error -- Vite ?raw import
import softCreaseArchiveSource from "../core/geometry/subdSoftCrease.ts?raw";
// @ts-expect-error -- Vite ?raw import
import nativeSubDEditSource from "../app/nativeSubDEdit.ts?raw";
import { describe, expect, it } from "vitest";
import ts from "typescript";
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
  it("keeps retired evaluators and mesh booleans out of runtime imports", () => {
    expect(retiredBlueprintTree(new URL("../", import.meta.url)),
      "Solid authoring and Blueprint evaluation must use the shared Rust kernel").toEqual([]);
  });

  it("does not resurrect retired geometry engines or experimental export pilots", () => {
    const retiredFiles = [
      "app/rhino/booleanPair.ts",
      "app/rhino/joinMeshes.ts",
      "app/rhino/exactStep.ts",
      "app/rhino/nativeBox/NativeBoxDevPanel.tsx",
      "app/rhino/nativeBox/codec.ts",
      "app/rhino/nativeBox/codecLoader.ts",
      "app/rhino/nativeBox/pilot.ts",
      "app/rhino/nativeBox/stage.ts",
      "app/rhino/canonicalBox.ts",
      "app/rhino/canonicalCreateTransaction.ts",
      "app/rhino/canonicalExtrusion.ts",
      "app/rhino/canonicalPiercedExtrusion.ts",
      "app/rhino/explicitCanonicalExtrusion.ts",
      "app/rhino/lazyCanonicalAuthoring.ts",
      "app/rhino/sketchRectangleExactPullScaffold.ts",
      "app/rhino/sketchRectanglePullEnrollment.ts",
      "app/rhino/exactOpening.ts",
      "app/rhino/exactPair.ts",
      "app/rhino/exactRect.ts",
      "app/rhino/exactSplit.ts",
      "app/rhino/canonicalPushPullInput.ts",
      "app/rhino/capStraightEnds.ts",
      "app/rhino/capWithTranslatedFallback.ts",
      "app/rhino/wallCut.ts",
      "app/rhino/trimMesh.ts",
      "app/rhino/prismHole.ts",
      "app/rhino/joinOpenLines.ts",
      "app/rhino/explodeOrdinaryCurves.ts",
      "app/rhino/resizeLease.ts",
      "app/rhino/latestDrag.ts",
      "app/rhino/sketchExactBoxPull.ts",
      "app/rhino/sketchPullExactBindings.ts",
      "app/rhino/curveExtrudeSelection.ts",
      "app/rhino/preselectedLineLength.ts",
      "app/rhino/cplaneProfile.ts",
      "app/rhino/frontProfile.ts",
      "app/rhino/prismProfile.ts",
      "app/rhino/sketchRectanglePlaneBirth.ts",
      "app/rhino/sketchPullOwner.ts",
      "app/rhino/guardedEdgePick.ts",
      "app/rhino/capTranslatedShell.ts",
      "app/rhino/prismArchive.ts",
      "app/rhino/faceCopyEdit.ts",
      "app/rhino/canonicalBoxInput.ts",
      "app/rhino/selectedCurveInput.ts",
      "app/rhino/useExactPreview.tsx",
      "app/rhino/exactRequest.ts",
      "app/rhino/exactTargets.ts",
      "app/rhino/sketchRectangleRegionTool.ts",
      "core/blueprint/localEval.ts",
      "core/blueprint/v9Eval.ts",
      "core/geometry/meshCsg.ts",
      "core/geometry/meshCsgEmpty.ts",
      "core/geometry/boxDoorDifference.ts",
      "core/geometry/conformBoxShell.ts",
    ];
    for (const relative of retiredFiles) {
      const path = decodeURIComponent(new URL("../" + relative, import.meta.url).pathname)
        .replace(/^\/(?=[a-z]:\/)/i, "");
      expect(ts.sys.fileExists(path), `${relative} was retired; use the product Rust session`).toBe(false);
    }
  });

  it("locks the P4 Rhino folder ceiling", () => {
    const prefix = decodeURIComponent(new URL("../app/rhino/", import.meta.url).pathname)
      .replace(/^\/(?=[a-z]:\/)/i, "");
    expect(ts.sys.readDirectory(prefix).length).toBeLessThanOrEqual(40);
  });

  it("keeps App.tsx and Viewport3D.tsx within line ceilings", () => {
    const appLines = appSource.split(/\r?\n/).length;
    const vpLines = viewportSource.split(/\r?\n/).length;
    // First P4-B extraction. These interim ceilings include the trailing empty line;
    // the final targets are App < 2,500 lines and Viewport < 1,500 lines.
    expect(appLines).toBeLessThanOrEqual(10444);
    expect(vpLines).toBeLessThanOrEqual(4144);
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
      "./app/rhino/moveSubDGuarded",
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

  it("keeps SoftCrease authoring cold and archive validation dependency-free", () => {
    expect(staticValueImports(softCreaseArchiveSource)).toEqual([]);
    expect(softCreaseArchiveSource).not.toMatch(/setSubDSoftCrease|softStep|refineSoftCreases/);
    expect(staticValueImports(nativeSubDEditSource)).not.toContain("../core/geometry/subdSoftCreaseEdit");
    expect(nativeSubDEditSource).toContain('await import("../core/geometry/subdSoftCreaseEdit")');
  });

  it("keeps subdKey.ts and decoupled leaf modules free of static value imports from subd.ts", () => {
    const leaves: Array<[string, string]> = [
      ["core/geometry/subdKey.ts", subdKeySource],
      ["app/invertSubObjects.ts", invertSubObjectsSource],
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
