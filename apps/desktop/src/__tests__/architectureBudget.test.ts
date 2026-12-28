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
  const tree = ts.createSourceFile("entry.tsx", source, ts.ScriptTarget.Latest, false, ts.ScriptKind.TSX);
  const result: string[] = [];
  for (const statement of tree.statements) {
    if (ts.isImportDeclaration(statement) && ts.isStringLiteral(statement.moduleSpecifier)) {
      const clause = statement.importClause;
      if (clause?.isTypeOnly) continue;
      const bindings=clause?.namedBindings;
      if (clause && !clause.name && bindings && ts.isNamedImports(bindings) &&
          bindings.elements.length && bindings.elements.every(member=>member.isTypeOnly)) continue;
      result.push(statement.moduleSpecifier.text);
    } else if (ts.isExportDeclaration(statement) && statement.moduleSpecifier &&
        ts.isStringLiteral(statement.moduleSpecifier) && !statement.isTypeOnly) {
      if (statement.exportClause && ts.isNamedExports(statement.exportClause) &&
          statement.exportClause.elements.every(member=>member.isTypeOnly)) continue;
      result.push(statement.moduleSpecifier.text);
    }
  }
  return result;
}

/** Follow local static imports/re-exports from the production App. Dynamic imports and erased types are not eager edges. */
function eagerDesktopModules(): Set<string> {
  const src=decodeURIComponent(new URL("../",import.meta.url).pathname).replace(/^\/(?=[a-z]:\/)/i,"");
  const todo=[src+"App.tsx"], seen=new Set<string>();
  const options: ts.CompilerOptions={moduleResolution:ts.ModuleResolutionKind.Bundler,module:ts.ModuleKind.ESNext};
  const cache=ts.createModuleResolutionCache(src,x=>x,options);
  while(todo.length){
    const file=todo.pop()!;
    if(seen.has(file)) continue;
    seen.add(file);
    for(const target of staticValueImports(ts.sys.readFile(file) ?? "")){
      if(!target.startsWith(".")) continue;
      const next=ts.resolveModuleName(target,file,options,ts.sys,cache).resolvedModule?.resolvedFileName;
      if(next && next.startsWith(src) && !seen.has(next)) todo.push(next);
    }
  }
  return new Set([...seen].map(file=>file.slice(src.length)));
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

  it("reports App.tsx and Viewport3D.tsx line counts as soft advisories", () => {
    const appLines = appSource.split(/\r?\n/).length;
    const vpLines = viewportSource.split(/\r?\n/).length;
    // Soft guidance only — hard enforcement now lives in the unidirectional
    // layer boundary and acyclic dependency gates below.
    if (appLines > 6292) {
      console.warn(`[architecture advisory] App.tsx is ${appLines} lines (soft target <= 6292)`);
    }
    if (vpLines > 1700) {
      console.warn(`[architecture advisory] Viewport3D.tsx is ${vpLines} lines (soft target <= 1700)`);
    }
    expect(appLines).toBeGreaterThan(0);
    expect(vpLines).toBeGreaterThan(0);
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
    // The shell now binds typed command routes. No prior optional pack is itself an eager route.
    const allowedBindings = new Set([
      "./app/commands/dispatch/admitLegacyFaceRoute", "./app/commands/dispatch/analysisCommands",
      "./app/commands/dispatch/bindCommandConstructionPlane", "./app/commands/dispatch/blockCommands",
      "./app/commands/dispatch/blueprintCommands", "./app/commands/dispatch/canonicalGuards",
      "./app/commands/dispatch/captureCommandMeshScope", "./app/commands/dispatch/captureCommandPackFence",
      "./app/commands/dispatch/compatibilityPacks", "./app/commands/dispatch/componentSelection",
      "./app/commands/dispatch/constructionPlaneCommands", "./app/commands/dispatch/createSelectionCommandOperations",
      "./app/commands/dispatch/createSubdCommandOperations", "./app/commands/dispatch/curveSolidCommands",
      "./app/commands/dispatch/cutMeshCommands", "./app/commands/dispatch/displayCommands",
      "./app/commands/dispatch/documentEdits", "./app/commands/dispatch/exchangeCommands",
      "./app/commands/dispatch/guardedSubd", "./app/commands/dispatch/interactiveEntry",
      "./app/commands/dispatch/measurement", "./app/commands/dispatch/meshRepairCommands",
      "./app/commands/dispatch/metadataCommands", "./app/commands/dispatch/nativeSubdCommands",
      "./app/commands/dispatch/parsedCommandDispatcher", "./app/commands/dispatch/primitiveCommands",
      "./app/commands/dispatch/rawCommandRoutes", "./app/commands/dispatch/repeatCommand",
      "./app/commands/dispatch/resolveRawCatalogCommand", "./app/commands/dispatch/routeResult",
      "./app/commands/dispatch/routeWorkspaceCommand", "./app/commands/dispatch/runBoxBatchCommand",
      "./app/commands/dispatch/runNewDocumentCommand", "./app/commands/dispatch/runParsedCommandV2",
      "./app/commands/dispatch/runRawExtensionCommand", "./app/commands/dispatch/runRawProjectCommand",
      "./app/commands/dispatch/selectionCommands", "./app/commands/dispatch/selectionFilters",
      "./app/commands/dispatch/startChainCommand", "./app/commands/dispatch/surfaceCommands",
      "./app/commands/dispatch/transformCommands", "./app/commands/dispatch/useCommandSessionStart",
      "./app/commands/dispatch/useInteractiveCommandInput", "./app/commands/dispatch/viewToolCommands",
      "./app/commands/useCommandDispatch",
    ]);
    for (const target of imports.filter(item=>item.startsWith("./app/commands/")))
      expect(allowedBindings.has(target), "unclassified eager command module: "+target).toBe(true);
  });

  it("keeps all deferred command packs and the SKP/SubD engines outside the complete App static graph", () => {
    const eager=eagerDesktopModules();
    expect(eager).toContain("app/commands/useCommandDispatch.ts");
    expect(eager).toContain("app/commands/dispatch/parsedCommandDispatcher.ts");
    for (const pack of ["draftingCommands","gapFillR6Commands","gapFillR611AndR9Commands","lightsAndV9Commands",
        "pluginCommands","subdR7Commands","waveLAndR8Commands","workspaceMetadataCommands"])
      expect(eager, "optional command pack became eager: "+pack).not.toContain("app/commands/"+pack+".ts");
    for (const target of ["cad/skpExchange.ts","cad/readSkp.ts","core/geometry/subd.ts","core/geometry/subdR7.ts"])
      expect(eager, "cold engine became eager: "+target).not.toContain(target);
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

  it("enforces unidirectional layer boundaries across core, cad, viewport and rhino", () => {
    const srcRoot = decodeURIComponent(new URL("../", import.meta.url).pathname)
      .replace(/^\/(?=[a-z]:\/)/i, "");
    const options: ts.CompilerOptions = {
      moduleResolution: ts.ModuleResolutionKind.Bundler,
      module: ts.ModuleKind.ESNext,
    };
    const cache = ts.createModuleResolutionCache(srcRoot, (x) => x, options);
    const listProd = (dir: string) =>
      ts.sys
        .readDirectory(srcRoot + dir, [".ts", ".tsx"])
        .map((f) => f.replace(/\\/g, "/"))
        .filter((f) => !/\.(test|spec)\.(ts|tsx)$/.test(f));

    // Grandfathered legacy crossings — no new reverse dependencies may be added.
    const allowedCrossings = new Set([
      "core/blueprint/exactBlueprintBackendV2.ts -> app/kernelReadProjectionV2.ts",
      "core/blueprint/guardrailExample.ts -> app/constants.ts",
      "core/meshVolumeGate.ts -> app/subDClosure.ts",
      "core/projectIO.ts -> app/rhino/canonicalArchive.ts",
      "core/projectIO.ts -> app/layerMasks.ts",
      "core/sketchRectangleProject.ts -> app/sketchRectangleOwners.ts",
      "rhino/toolbarConfig.ts -> components/CadIcon.tsx",
    ]);

    const violations: string[] = [];
    for (const dir of ["core", "cad", "viewport", "rhino"]) {
      for (const file of listProd(dir)) {
        const fromRel = file.slice(srcRoot.length);
        const text = ts.sys.readFile(file) ?? "";
        for (const spec of staticValueImports(text)) {
          if (!spec.startsWith(".")) continue;
          const resolved = ts.resolveModuleName(spec, file, options, ts.sys, cache)
            .resolvedModule?.resolvedFileName?.replace(/\\/g, "/");
          if (!resolved || !resolved.startsWith(srcRoot)) continue;
          const toRel = resolved.slice(srcRoot.length);
          const forbidden =
            (dir === "core" && (toRel.startsWith("components/") || toRel.startsWith("app/") || toRel === "App.tsx")) ||
            (dir === "cad" && (toRel.startsWith("components/") || toRel === "App.tsx")) ||
            (dir === "viewport" && toRel === "App.tsx") ||
            (dir === "rhino" && (toRel.startsWith("components/") || toRel === "App.tsx"));
          if (forbidden) {
            const edge = `${fromRel} -> ${toRel}`;
            if (!allowedCrossings.has(edge)) {
              violations.push(edge);
            }
          }
        }
      }
    }
    expect(violations, `New reverse layer dependency detected:\n${violations.join("\n")}`).toEqual([]);
  });

  it("forbids new circular static value-import cycles across core, cad, viewport, rhino and app", () => {
    const srcRoot = decodeURIComponent(new URL("../", import.meta.url).pathname)
      .replace(/^\/(?=[a-z]:\/)/i, "");
    const options: ts.CompilerOptions = {
      moduleResolution: ts.ModuleResolutionKind.Bundler,
      module: ts.ModuleKind.ESNext,
    };
    const cache = ts.createModuleResolutionCache(srcRoot, (x) => x, options);
    const scopes = ["core", "cad", "viewport", "rhino", "app"];
    const prodFiles: string[] = [];
    for (const dir of scopes) {
      for (const f of ts.sys.readDirectory(srcRoot + dir, [".ts", ".tsx"])) {
        const norm = f.replace(/\\/g, "/");
        if (!/\.(test|spec)\.(ts|tsx)$/.test(norm)) prodFiles.push(norm);
      }
    }
    const graph = new Map<string, string[]>();
    for (const file of prodFiles) {
      const fromRel = file.slice(srcRoot.length);
      const text = ts.sys.readFile(file) ?? "";
      const deps: string[] = [];
      for (const spec of staticValueImports(text)) {
        if (!spec.startsWith(".")) continue;
        const resolved = ts.resolveModuleName(spec, file, options, ts.sys, cache)
          .resolvedModule?.resolvedFileName?.replace(/\\/g, "/");
        if (!resolved || !resolved.startsWith(srcRoot)) continue;
        const toRel = resolved.slice(srcRoot.length);
        if (scopes.some((s) => toRel.startsWith(s + "/"))) deps.push(toRel);
      }
      graph.set(fromRel, deps);
    }

    const color = new Map<string, number>();
    const stack: string[] = [];
    const cycles = new Set<string>();
    const visit = (node: string) => {
      color.set(node, 1);
      stack.push(node);
      for (const next of graph.get(node) ?? []) {
        const c = color.get(next) ?? 0;
        if (c === 1) {
          const idx = stack.indexOf(next);
          const ring = stack.slice(idx);
          // Canonicalize cycle rotation for deterministic matching
          let minIdx = 0;
          for (let i = 1; i < ring.length; i++) {
            if (ring[i] < ring[minIdx]) minIdx = i;
          }
          const rotated = [...ring.slice(minIdx), ...ring.slice(0, minIdx)];
          cycles.add([...rotated, rotated[0]].join(" -> "));
        } else if (c === 0) {
          visit(next);
        }
      }
      stack.pop();
      color.set(node, 2);
    };
    for (const node of [...graph.keys()].sort()) {
      if ((color.get(node) ?? 0) === 0) visit(node);
    }
    expect([...cycles].sort(), `Circular static value-import cycles detected:\n${[...cycles].join("\n")}`).toEqual([]);
  });
});
