import { describe, expect, it } from "vitest";
import { retiredBlueprintImports } from "./retiredBlueprintImports";

describe("retired Blueprint dependency audit", () => {
  it("recognizes multiline imports, re-exports, require, URL and aliased module specifiers", () => {
    const source = [
      'import {\n evaluateGraphLocal\n} from\n "../core/blueprint/localEval";',
      'const lazy = import(\n "@/core/blueprint/v9Eval.ts?raw"\n);',
      'const requireCase = require(\n "localEval"\n);',
      'export * from "@/core/blueprint/localEval.js";',
      'import Legacy = require("v9Eval");',
      'new Worker(new URL("../core/blueprint/localEval.ts", import.meta.url));',
      'const concatenated = import("core/blueprint/" + "v9Eval");',
      'type LegacyType = import("core/blueprint/localEval").Evaluation;',
    ].join("\n");
    expect(retiredBlueprintImports("src/components/Draft.tsx", source).map(x => x.specifier)).toEqual([
      "../core/blueprint/localEval", "@/core/blueprint/v9Eval.ts?raw", "localEval",
      "@/core/blueprint/localEval.js", "v9Eval", "../core/blueprint/localEval.ts",
      "core/blueprint/v9Eval", "core/blueprint/localEval",
    ]);
  });

  it("does not match comments or unrelated module basenames", () => {
    expect(retiredBlueprintImports("src/App.tsx", [
      '// import "../core/blueprint/v9Eval";',
      'const info = "require(\'v9Eval\')";',
      'import "./core/blueprint/localEvalReplacement";',
    ].join("\n"))).toEqual([]);
  });

  it("allows only the frozen orphan's existing relative v9 dependency", () => {
    const p = "src/core/blueprint/localEval.ts";
    expect(retiredBlueprintImports(p, 'import {evaluateV9Node} from "./v9Eval";')).toEqual([]);
    expect(retiredBlueprintImports(p, 'import "@core/blueprint/v9Eval";')).toHaveLength(1);
    expect(retiredBlueprintImports("src/core/blueprint/replacement.ts", 'import {evaluateV9Node} from "./v9Eval";')).toHaveLength(1);
  });
});
