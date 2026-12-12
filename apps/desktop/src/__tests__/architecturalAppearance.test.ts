import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { buildSceneMesh } from "../viewport/materials";
import { defaultArchProps } from "../rhino/arch";
import type { ArchObjectProps, TriMeshData } from "../types/blueprint";

type Mode = "shaded" | "rendered";
const displayOverrides = { showEdges: false, showIsocurves: false, edgeOpacity: 1, arcticAmbientStrength: 1, penPaperColor: "#ffffff", technicalBgColor: "#ffffff" };

function tri(over: Partial<TriMeshData> = {}): TriMeshData {
  return { id: "m0", name: "Panel", layer: "Default", color: [120, 120, 120], indices: [0, 1, 2], edges: [],
    positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]], ...over };
}

function std(mesh: TriMeshData, mode: Mode = "shaded", archProps?: ArchObjectProps): THREE.MeshStandardMaterial {
  const rec = buildSceneMesh({ model: new THREE.Group(), mesh, meshIndex: 0, displayMode: mode,
    isLocked: false, isSelected: false, archProps, displayOverrides });
  return (rec.object as THREE.Mesh).material as THREE.MeshStandardMaterial;
}

function inferred(name: string, layer = name): THREE.MeshStandardMaterial {
  const mesh = tri({ name, layer });
  return std(mesh, "rendered", defaultArchProps(mesh));
}

function finishKey(material: THREE.Material): string {
  return material.customProgramCacheKey();
}

/** Only the two GLSL sources matter for injection; uniforms/renderer are unused. */
type ShaderSource = { vertexShader: string; fragmentShader: string };
function compile(material: THREE.MeshStandardMaterial, source: ShaderSource = THREE.ShaderLib.standard): ShaderSource {
  const shader: ShaderSource = { vertexShader: source.vertexShader, fragmentShader: source.fragmentShader };
  (material.onBeforeCompile as unknown as (s: ShaderSource) => void)(shader);
  return shader;
}

function withoutToken(source: string, token: string): string {
  const next = source.split(token).join("");
  expect(next).not.toContain(token);
  return next;
}

describe("architectural material appearance", () => {
  it("shaded unassigned mesh stays opaque and matte", () => {
    const m = std(tri());
    expect(m.roughness).toBeGreaterThanOrEqual(0.7);
    expect(m.metalness).toBe(0);
    expect(m.opacity).toBe(1); expect(m.depthWrite).toBe(true);
  });

  it("explicit mesh PBR values are retained", () => {
    const m = std(tri({ roughness: 0.33, metalness: 0.65, opacity: 0.62 }));
    expect(m.roughness).toBeCloseTo(0.33);
    expect(m.metalness).toBeCloseTo(0.65);
    expect(m.opacity).toBeCloseTo(0.62); expect(m.depthWrite).toBe(false);
  });

  it("rendered preset keeps the same mesh colour as shaded", () => {
    const mesh = tri();
    const props = defaultArchProps(mesh);
    expect(props.materialId).toBe("default");
    expect(std(mesh, "rendered", props).color.getHex()).toBe(std(mesh, "shaded").color.getHex());
  });

  it("inferred curtain wall glass keeps custom mesh colour opaque in rendered mode", () => {
    const mesh = tri({ name: "End rib", layer: "Curtain Wall", color: [51, 13, 4], opacity: 1, roughness: 0.62, metalness: 0.04 });
    const props = defaultArchProps(mesh);
    expect(props.materialId.toLowerCase()).toContain("glass");
    const rendered = std(mesh, "rendered", props);
    expect(rendered.color.getHex()).toBe(std(mesh, "shaded").color.getHex());
    expect(rendered.color.getHex(THREE.LinearSRGBColorSpace)).toBe(0x330d04);
    expect(rendered.opacity).toBe(1);
    expect(rendered.transparent).toBe(false);
    expect(rendered.depthWrite).toBe(true);
    const overridden = std(mesh, "rendered", { ...props, customColor: "#336699" });
    expect(overridden.color.getHex()).toBe(0x336699);
  });

  it("customOpacity 1 on glass keeps the mesh opaque with depthWrite", () => {
    const mesh = tri({ name: "玻璃", layer: "玻璃" });
    const m = std(mesh, "rendered", { ...defaultArchProps(mesh), customOpacity: 1 });
    expect(m.opacity).toBe(1);
    expect(m.transparent).toBe(false); expect(m.depthWrite).toBe(true);
  });

  it("custom roughness and opacity override mesh PBR values", () => {
    const mesh = tri({ roughness: 0.9, opacity: 1 });
    const m = std(mesh, "shaded", { ...defaultArchProps(mesh), customRoughness: 0.42, customOpacity: 0.55 });
    expect(m.roughness).toBeCloseTo(0.42);
    expect(m.opacity).toBeCloseTo(0.55); expect(m.depthWrite).toBe(false);
  });

  it("scientific heatmaps multiply by neutral white and stay opaque, unlit and grain-free", () => {
    const mesh = tri({ name: "timber", layer: "timber", vertexColors: [[255, 0, 0], [0, 255, 0], [0, 0, 255]] });
    const m = std(mesh, "rendered", defaultArchProps(mesh));
    expect(m.vertexColors).toBe(true);
    expect(m.color.getHex()).toBe(0xffffff);
    expect(m.toneMapped).toBe(false);
    expect(m.opacity).toBe(1);
    expect(m.transparent).toBe(false); expect(m.depthWrite).toBe(true);
    expect(m.roughness).toBe(0.9);
    expect(m.metalness).toBe(0);
    expect(finishKey(m)).not.toContain("surfaceFinish");
    const shader = compile(m);
    expect(shader.vertexShader).toBe(THREE.ShaderLib.standard.vertexShader);
    expect(shader.fragmentShader).toBe(THREE.ShaderLib.standard.fragmentShader);
  });

  it("gives concrete, timber and aluminum distinct rendered surface-finish cache keys", () => {
    const materials = [inferred("清水混凝土"), inferred("timber"), inferred("aluminum", "幕墙")];
    for (const m of materials) {
      expect(m.transparent).toBe(false);
      expect(m.opacity).toBe(1);
      const src = compile(m);
      expect(src.vertexShader).toContain("vSfPos");
      expect(src.fragmentShader).toContain("roughnessFactor = clamp");
    }
    const keys = materials.map(finishKey);
    for (const key of keys) expect(key).toContain("surfaceFinish");
    expect(new Set(keys).size).toBe(3);
  });

  it("leaves both shader sources untouched when a surface-finish token is missing", () => {
    const m = inferred("清水混凝土");
    expect(finishKey(m)).toContain("surfaceFinish");
    const standard = THREE.ShaderLib.standard;

    const vertex = withoutToken(standard.vertexShader, "#include <begin_vertex>");
    const vertexCase = compile(m, { vertexShader: vertex, fragmentShader: standard.fragmentShader });
    expect(vertexCase.vertexShader).toBe(vertex);
    expect(vertexCase.fragmentShader).toBe(standard.fragmentShader);

    const fragment = withoutToken(standard.fragmentShader, "#include <roughnessmap_fragment>");
    const fragmentCase = compile(m, { vertexShader: standard.vertexShader, fragmentShader: fragment });
    expect(fragmentCase.vertexShader).toBe(standard.vertexShader);
    expect(fragmentCase.fragmentShader).toBe(fragment);
  });

  it("does not inject surface finish on shaded presets or rendered glass", () => {
    const shadedMesh = tri({ name: "清水混凝土" });
    const glassMesh = tri({ name: "玻璃", layer: "玻璃" });
    const materials = [std(shadedMesh, "shaded", defaultArchProps(shadedMesh)), std(glassMesh, "rendered", defaultArchProps(glassMesh))];
    for (const m of materials) {
      expect(finishKey(m)).not.toContain("surfaceFinish");
      const shader = compile(m);
      expect(shader.vertexShader).toBe(THREE.ShaderLib.standard.vertexShader);
      expect(shader.fragmentShader).toBe(THREE.ShaderLib.standard.fragmentShader);
    }
  });

  it("infers 清水混凝土 matte and water blue (Chinese/English)", () => {
    const concrete = inferred("清水混凝土");
    const water = inferred("water");
    expect(concrete.roughness).toBeGreaterThanOrEqual(0.7);
    expect(concrete.metalness).toBe(0);
    expect(water.metalness).toBe(0);
    expect(water.color.b).toBeGreaterThan(water.color.r);
    expect(water.color.b).toBeGreaterThan(water.color.g);
  });

  it("infers steel 钢腹杆 on 木拱 layer and aluminum on 幕墙", () => {
    expect(inferred("钢腹杆", "木拱").metalness).toBeGreaterThan(0.3);
    expect(inferred("aluminum", "幕墙").metalness).toBeGreaterThan(0.3);
  });

  it("infers timber matte-warm and 玻璃 translucent", () => {
    const timber = inferred("timber");
    const glass = inferred("玻璃");
    expect(timber.roughness).toBeGreaterThanOrEqual(0.6);
    expect(timber.color.r).toBeGreaterThan(timber.color.b);
    expect(glass.opacity).toBeLessThan(1); expect(glass.transparent).toBe(true);
    expect(glass.depthWrite).toBe(false);
  });
});
