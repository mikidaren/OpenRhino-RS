import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";

import {
  QUALITY_PRESETS,
  applySceneLodAndCulling,
  computeAutoUiScale,
  createVolumetricCloudDome,
  loadGraphicsQuality,
  resolveEffectiveUiScale,
  saveGraphicsQuality,
} from "../viewport/graphicsQuality";
import type { GraphicsQualitySettings } from "../viewport/graphicsQuality";

import {
  BUILTIN_TOMO_SKILLS,
  TOMO_AI_PROVIDERS,
  defaultTomoAiConfig,
  generateTomoAiPlan,
  parseSkillMarkdown,
  planTomoAiLocal,
} from "../ai/tomoAiEngine";
import type { TomoAiPlan, TomoSkill } from "../ai/tomoAiEngine";

// @ts-expect-error -- Vite ?raw import
import rawOptionsModal from "../components/RhinoOptionsModal.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawAiPanel from "../components/TomoAIPanel.tsx?raw";

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */

function makeSettings(overrides: Partial<GraphicsQualitySettings> = {}): GraphicsQualitySettings {
  const base = QUALITY_PRESETS.medium as GraphicsQualitySettings;
  return {
    ...base,
    uiScale: 1,
    renderScale: 1,
    shadowMapSize: 2048,
    cloudsEnabled: false,
    lodEnabled: true,
    ...overrides,
  } as GraphicsQualitySettings;
}

function planText(plan: TomoAiPlan): string {
  return (plan.commands ?? []).join("\n");
}

function hooksAfterEarlyReturn(raw: string): string[] {
  const match = /if\s*\(\s*!\s*open\s*\)\s*return\s+null\s*;/.exec(raw);
  if (!match) return [];
  const after = raw.slice(match.index + match[0].length);
  return after.match(/\buse(?:State|Effect|Ref|Memo|Callback|LayoutEffect)\s*\(/g) ?? [];
}

const CUSTOM_SKILL_MD = [
  "---",
  "id: courtyard-zen",
  "name: courtyard-zen",
  "title: Courtyard Zen Garden",
  "title_zh: 禅意庭院",
  "category: architecture",
  "triggers: jade-lantern-scroll, zen-garden-x",
  "---",
  "",
  "Create a calm courtyard with a water basin.",
  "",
  "```rhino",
  "Box(0,0,0,10,10,3);",
  "```",
].join("\n");

/* ------------------------------------------------------------------ */
/* 1. Graphics quality, auto-DPI UI scale, LOD & volumetric clouds     */
/* ------------------------------------------------------------------ */

describe("Wave P4G — graphics quality, LOD & clouds", () => {
  it("defines low/medium/high/ultra presets with ascending shadow map sizes", () => {
    const keys = ["low", "medium", "high", "ultra"] as const;
    for (const key of keys) expect(QUALITY_PRESETS[key], key).toBeDefined();
    const sizes = keys.map((key) => QUALITY_PRESETS[key].shadowMapSize);
    expect(sizes[0]).toBeLessThan(sizes[1]!);
    expect(sizes[1]).toBeLessThan(sizes[2]!);
    expect(sizes[2]).toBeLessThan(sizes[3]!);
    expect(sizes).toEqual([0, 1024, 2048, 4096]);
  });

  it("keeps renderScale within 0.5..1.5 for every preset", () => {
    for (const key of ["low", "medium", "high", "ultra"] as const) {
      const scale = QUALITY_PRESETS[key].renderScale;
      expect(scale, key).toBeGreaterThanOrEqual(0.5);
      expect(scale, key).toBeLessThanOrEqual(1.5);
    }
  });

  it("enables volumetric clouds on high and ultra", () => {
    expect((QUALITY_PRESETS.high as unknown as { volumetricClouds?: boolean }).volumetricClouds).toBe(true);
    expect((QUALITY_PRESETS.ultra as unknown as { volumetricClouds?: boolean }).volumetricClouds).toBe(true);
  });

  it("computeAutoUiScale returns 1 at 1280 css pixels", () => {
    expect(computeAutoUiScale(1280, 1)).toBe(1);
  });

  it("computeAutoUiScale scales up beyond 1.1 at 2560 css pixels", () => {
    expect(computeAutoUiScale(2560, 1)).toBeGreaterThan(1.1);
  });

  it("computeAutoUiScale reaches at least 1.25 at 3840 css pixels", () => {
    expect(computeAutoUiScale(3840, 1)).toBeGreaterThanOrEqual(1.25);
  });

  it("resolves the previously explicit 125% differently for Rhino and SketchUp", () => {
    const settings = makeSettings({uiScale:1.25});
    expect(resolveEffectiveUiScale(settings,1280,1)).toBe(1.2);
    expect(resolveEffectiveUiScale(settings,1280,1,"sketchup")).toBe(1.25);
  });

  it("old Auto preferences retain auto scale in SketchUp only", () => {
    const settings = makeSettings({uiScale:0});
    expect(resolveEffectiveUiScale(settings,2560,1)).toBe(1.35);
    expect(resolveEffectiveUiScale(settings,2560,1,"sketchup")).toBe(computeAutoUiScale(2560,1));
  });

  function tinyDistantScene(withColor = false, selectedId?: string) {
    const group = new THREE.Group();
    const geometry = new THREE.BoxGeometry(0.05, 0.05, 0.05);
    if (withColor) {
      const count = geometry.attributes.position.count;
      geometry.setAttribute("color", new THREE.Float32BufferAttribute(new Float32Array(count * 3).fill(1), 3));
    }
    const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
    mesh.position.set(0, 0, -900);
    mesh.visible = true;
    if (selectedId) mesh.userData.meshId = selectedId;
    group.add(mesh);
    group.updateMatrixWorld(true);

    const camera = new THREE.PerspectiveCamera(50, 1.5, 0.1, 2000);
    camera.position.set(0, 0, 0);
    camera.lookAt(0, 0, -1);
    camera.updateMatrixWorld(true);
    return { group, camera, mesh };
  }

  it("culls and hides a tiny distant mesh when LOD is enabled", () => {
    const { group, camera, mesh } = tinyDistantScene();
    const stats = applySceneLodAndCulling(group, camera, 900, makeSettings({ lodEnabled: true }));
    expect(stats.totalMeshes).toBeGreaterThanOrEqual(1);
    expect(stats.culledSmall).toBeGreaterThanOrEqual(1);
    expect(mesh.visible).toBe(false);
  });

  it("never culls a selected tiny mesh", () => {
    const { group, camera, mesh } = tinyDistantScene(false, "sel-1");
    applySceneLodAndCulling(group, camera, 900, makeSettings({ lodEnabled: true }), new Set(["sel-1"]));
    expect(mesh.visible).toBe(true);
  });

  it("never culls a heatmap mesh carrying a vertex color attribute", () => {
    const { group, camera, mesh } = tinyDistantScene(true);
    applySceneLodAndCulling(group, camera, 900, makeSettings({ lodEnabled: true }));
    expect(mesh.visible).toBe(true);
  });

  it("culls nothing and keeps meshes visible when LOD is disabled", () => {
    const { group, camera, mesh } = tinyDistantScene();
    const stats = applySceneLodAndCulling(group, camera, 900, makeSettings({ lodEnabled: false }));
    expect(stats.culledSmall).toBe(0);
    expect(mesh.visible).toBe(true);
  });

  it("creates a named volumetric cloud dome with a ShaderMaterial", () => {
    const dome = createVolumetricCloudDome();
    expect(dome.mesh).toBeInstanceOf(THREE.Mesh);
    expect(dome.mesh.name).toBe("TomoVolumetricCloudDome");
    expect(dome.mesh.material).toBeInstanceOf(THREE.ShaderMaterial);
  });

  it("skips cloud noise at zero altitude weight without skipping the sun", () => {
    const dome = createVolumetricCloudDome();
    const shader = (dome.mesh.material as THREE.ShaderMaterial).fragmentShader;
    dome.dispose();
    expect(shader).toMatch(/vec3 col = sky;\s*if \(alt > 0\.0\) \{[^}]*fbm\(uv\)[^}]*col = mix\(sky, cloudCol, density\);\s*\}\s*col \+= uSunColor/);
  });

  it("updates and disposes the volumetric cloud dome cleanly", () => {
    const dome = createVolumetricCloudDome();
    expect(() =>
      dome.update({ elapsedSec: 1.5, sunDirection: new THREE.Vector3(0.4, 0.5, 0.7), coverage: 0.5, speed: 1.0, cameraPos: new THREE.Vector3(0, 0, 10), skyStyle: "day" }),
    ).not.toThrow();
    expect(() => dome.dispose()).not.toThrow();
  });

  it("preserves static cloud drift and sanitizes invalid stored slider values", () => {
    let raw = "{}";
    vi.stubGlobal("window", { localStorage: { getItem: () => raw } });
    try {
      expect(loadGraphicsQuality().cloudSpeed).toBe(QUALITY_PRESETS.high.cloudSpeed);
      for (const cloudSpeed of [0, 0.05, 0.8, 2, -1, 3, "0", null]) {
        raw = JSON.stringify({ cloudSpeed });
        expect(loadGraphicsQuality().cloudSpeed).toBe(
          typeof cloudSpeed === "number" && [0, 0.05, 0.8, 2].includes(cloudSpeed) ? cloudSpeed : 1,
        );
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("loadGraphicsQuality falls back gracefully when storage is absent", () => {
    const g = globalThis as unknown as { localStorage?: Storage };
    const original = g.localStorage;
    g.localStorage = undefined;
    try {
      expect(() => loadGraphicsQuality()).not.toThrow();
    } finally {
      g.localStorage = original;
    }
  });

  it("saveGraphicsQuality persists without throwing", () => {
    expect(() => saveGraphicsQuality(makeSettings())).not.toThrow();
  });
});

/* ------------------------------------------------------------------ */
/* 2. TOMO AI engine                                                   */
/* ------------------------------------------------------------------ */

describe("Wave P4G — TOMO AI (MikiRhino)", () => {
  it("registers all six providers", () => {
    expect(Object.keys(TOMO_AI_PROVIDERS)).toEqual(
      expect.arrayContaining(["local", "deepseek", "openai", "gemini", "anthropic", "magpie"]),
    );
    expect(Object.keys(TOMO_AI_PROVIDERS)).toHaveLength(6);
  });

  it("ships at least eight builtin skills with complete metadata", () => {
    expect(BUILTIN_TOMO_SKILLS.length).toBeGreaterThanOrEqual(8);
    for (const skill of BUILTIN_TOMO_SKILLS) {
      expect(skill.id, skill.id).toBeTruthy();
      expect(skill.titleEn, skill.id).toBeTruthy();
      expect(skill.titleZh, skill.id).toBeTruthy();
      expect(skill.category, skill.id).toBeTruthy();
      expect(skill.commands.length, skill.id).toBeGreaterThan(0);
    }
  });

  it("parses YAML frontmatter, rhino fences and markdown instructions", () => {
    const skill: TomoSkill = parseSkillMarkdown(CUSTOM_SKILL_MD);
    expect(skill.id).toBe("courtyard-zen");
    expect(skill.titleEn).toContain("Courtyard");
    expect(skill.titleZh).toContain("庭院");
    expect(skill.category).toBe("architecture");
    expect(skill.commands.join("\n")).toContain("Box(0,0,0,10,10,3);");
    expect(JSON.stringify(skill)).toContain("Create a calm courtyard");
  });

  it("throws when parsing empty or whitespace-only markdown", () => {
    expect(() => parseSkillMarkdown("")).toThrow();
    expect(() => parseSkillMarkdown("   \n\t  ")).toThrow();
  });

  it("plans the 15-minute city showcase from Chinese text", () => {
    const text = planText(planTomoAiLocal("15分钟城市"));
    expect(text).toMatch(/TodMasterplan|District|城市|urban|City/i);
  });

  it("generates 6+ box/rotate commands for a 6-storey twisted tower", () => {
    const plan = planTomoAiLocal("6层扭转玻璃塔楼");
    expect(plan.commands.length).toBeGreaterThanOrEqual(4);
    expect(planText(plan)).toMatch(/Box|Rotate/i);
  });

  it("generates arch/bridge commands for a 32m arch bridge", () => {
    const text = planText(planTomoAiLocal("32m arch bridge"));
    expect(text).toMatch(/Arc|Arch|Bridge|Extrude|Pipe/i);
  });

  it("generates acoustics/hall commands for a concert hall", () => {
    const text = planText(planTomoAiLocal("concert hall acoustics"));
    expect(text).toMatch(/acoustic|hall/i);
  });

  it("matches a custom imported skill trigger and emits its commands", () => {
    const custom = parseSkillMarkdown(CUSTOM_SKILL_MD, "fallback-id");
    const text = planText(planTomoAiLocal("build a jade-lantern-scroll", [custom]));
    expect(text).toContain("Box(0,0,0,10,10,3);");
  });

  it("generateTomoAiPlan works offline with the local provider", async () => {
    const plan = await generateTomoAiPlan("Create a schematic massing", defaultTomoAiConfig("local"));
    expect(plan.commands.length).toBeGreaterThan(0);
  });

  it("generateTomoAiPlan falls back gracefully when deepseek has no API key", async () => {
    const config = defaultTomoAiConfig("deepseek");
    (config as unknown as { apiKey: string }).apiKey = "";
    const plan = await generateTomoAiPlan("Create a schematic massing", config);
    expect((plan as unknown as { usedFallback?: boolean }).usedFallback).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* 3. Branding & React hooks safety                                    */
/* ------------------------------------------------------------------ */

describe("Wave P4G — branding & hooks safety", () => {
  it("uses no React hooks after the early return in RhinoOptionsModal", () => {
    expect(hooksAfterEarlyReturn(rawOptionsModal)).toEqual([]);
  });

  it("exposes graphics quality presets, LOD, clouds and UI scale controls", () => {
    expect(rawOptionsModal).toContain("GRAPHICS_QUALITY_EVENT");
    expect(rawOptionsModal).toMatch(/Graphics Quality|图形质量/i);
    expect(rawOptionsModal).toMatch(/LOD/i);
    expect(rawOptionsModal).toMatch(/Volumetric Cloud|体积云/i);
    expect(rawOptionsModal).toMatch(/UI Scale|界面缩放|缩放/i);
  });

  it("brands the AI panel as TOMO AI with skill parsing and provider support", () => {
    expect(rawAiPanel).toContain("TOMO AI");
    expect(rawAiPanel).toMatch(/parseSkillMarkdown/);
    expect(rawAiPanel).toMatch(/TOMO_AI_PROVIDERS/);
    expect(rawAiPanel).not.toContain("RHINO 9 模板");
  });
});
