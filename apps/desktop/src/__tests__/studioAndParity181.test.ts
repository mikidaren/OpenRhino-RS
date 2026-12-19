import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { buildCatalog, bv, fv, iv, vecPin } from "../core/blueprint/catalog";
import {
  DROPPED_CAD_EXTENSIONS,
  bakeProceduralStudioEnvironment,
  createProceduralStudioScene,
  filterSupportedCadFiles,
  isSupportedCadFilename,
  shouldUseStudioEnvironment,
} from "../viewport/studioEnv";

describe("181-node blueprint catalog parity", () => {
  const catalog = buildCatalog();
  const kinds = catalog.map((s) => s.kind);

  it("contains at least 181 nodes with zero duplicates", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(181);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("adds the 3 Q-10 Curve nodes with exact Q-10A pin names and defaults", () => {
    const project = catalog.find((s) => s.kind === "curve.project_to_srf");
    expect(project?.category).toBe("Curve");
    expect(project?.inputs.map((p) => p.id)).toEqual(["curve", "geometry", "direction", "samples"]);
    expect(project?.inputs.find((p) => p.id === "direction")?.default_value).toEqual(
      vecPin(0, 0, -1),
    );
    expect(project?.inputs.find((p) => p.id === "samples")?.default_value).toEqual(iv(32));
    expect(project?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);

    const pull = catalog.find((s) => s.kind === "curve.pull_to_srf");
    expect(pull?.category).toBe("Curve");
    expect(pull?.inputs.map((p) => p.id)).toEqual(["curve", "geometry", "samples"]);
    expect(pull?.inputs.find((p) => p.id === "samples")?.default_value).toEqual(iv(32));
    expect(pull?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curve", "Curve"]]);

    const iso = catalog.find((s) => s.kind === "curve.extract_isocurve");
    expect(iso?.category).toBe("Curve");
    expect(iso?.inputs.map((p) => p.id)).toEqual(["geometry", "is_u", "param"]);
    expect(iso?.inputs.find((p) => p.id === "is_u")?.default_value).toEqual(bv(true));
    expect(iso?.inputs.find((p) => p.id === "param")?.default_value).toEqual(fv(0.5));
    expect(iso?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curve", "Curve"]]);
  });

  it.each(["curve.project_to_srf", "curve.pull_to_srf", "curve.extract_isocurve"])(
    "preserves %s as an authored node without inventing a mesh on a host with no exact pins",
    async kind => {
      const graph = {version:"1", name:"Legacy surface curve", description:"",
        nodes:[{id:"curve", kind, position:[0,0] as [number,number], params:{}}], wires:[]};
      let called = false;
      const preview = createExactBlueprintEvaluatorV2({
        catalog: async () => "{}",
        evaluate: async () => { called = true; throw Error("No exact body plan was expected."); },
      });
      expect(await preview(JSON.parse(JSON.stringify(graph)))).toMatchObject({
        meshes:[], curves:[], exactBlueprint:{complete:false,pins:[]},
        diagnostics:[{severity:"error", message:expect.stringContaining("No visible exact Blueprint body outputs")}],
      });
      expect(called).toBe(false);
    },
  );
});

describe("procedural Studio environment", () => {
  it("builds a named light-panel studio scene with HDR panel colors", () => {
    const scene = createProceduralStudioScene();
    const names: string[] = [];
    let meshCount = 0;
    scene.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        meshCount += 1;
        names.push(obj.name);
      }
    });
    expect(meshCount).toBeGreaterThanOrEqual(6);
    expect(names).toContain("studio-room");
    expect(names).toContain("studio-key-panel");
    expect(names).toContain("studio-fill-panel");
    expect(names).toContain("studio-top-softbox");
    expect(names).toContain("studio-rim-strip");

    const key = scene.getObjectByName("studio-key-panel") as THREE.Mesh;
    const mat = key.material as THREE.MeshBasicMaterial;
    // HDR luminance (> 1) is what PMREM bakes into environment reflections.
    expect(mat.color.r).toBeGreaterThan(1);
  });

  it("falls back gracefully (null texture) without a renderer", () => {
    expect(bakeProceduralStudioEnvironment(null)).toBeNull();
    expect(bakeProceduralStudioEnvironment(undefined)).toBeNull();
  });

  it("enables the Studio env map only in Rendered / Concept / Shaded modes", () => {
    expect(shouldUseStudioEnvironment("rendered")).toBe(true);
    expect(shouldUseStudioEnvironment("concept")).toBe(true);
    expect(shouldUseStudioEnvironment("shaded")).toBe(true);
    expect(shouldUseStudioEnvironment("wireframe")).toBe(false);
    expect(shouldUseStudioEnvironment("arctic")).toBe(false);
    expect(shouldUseStudioEnvironment("technical")).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* CAD drop filename helpers (9 formats)                               */
/* ------------------------------------------------------------------ */

describe("viewport CAD drop helpers", () => {
  it("accepts all 9 supported CAD extensions case-insensitively", () => {
    expect(DROPPED_CAD_EXTENSIONS).toHaveLength(9);
    for (const ext of DROPPED_CAD_EXTENSIONS) {
      expect(isSupportedCadFilename(`model${ext}`), ext).toBe(true);
      expect(isSupportedCadFilename(`MODEL${ext.toUpperCase()}`), ext).toBe(true);
    }
    expect(isSupportedCadFilename("C:\\models\\part.STL")).toBe(true);
    expect(isSupportedCadFilename("assets/chair.glb")).toBe(true);
  });

  it("rejects unsupported or extension-less filenames", () => {
    for (const name of ["model.step", "model.stp", "notes.txt", "model", "model.obj.bak", ""]) {
      expect(isSupportedCadFilename(name), name).toBe(false);
    }
  });

  it("filters dropped files down to supported CAD names", () => {
    const files = [
      { name: "a.obj" },
      { name: "b.txt" },
      { name: "c.GLb" },
      { name: "d.step" },
      { name: "e.3dm" },
    ];
    const kept = filterSupportedCadFiles(files);
    expect(kept.map((f) => f.name)).toEqual(["a.obj", "c.GLb", "e.3dm"]);
  });
});
