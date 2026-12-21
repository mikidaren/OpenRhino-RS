/*
 * Wave P-4A: game-style graphics quality presets, adaptive distance /
 * screen-space LOD with small-feature culling, high-DPI UI scaling and a
 * procedural volumetric cumulus + atmospheric sky dome.
 *
 * This module is intentionally standalone (ZERO edits to other files).
 * A later step wires it into Viewport3D.tsx / RhinoOptionsModal.tsx.
 *
 * Everything here is pure TypeScript + Three.js:
 *   - deterministic (NO `Math.random()`),
 *   - localStorage access is guarded so SSR / locked-down browsers are safe,
 *   - the sky shader is plain WebGL1/WebGL2 GLSL (Three.js injects precision
 *     and version directives), with Z-up semantics to match TOMO3D / Rhino.
 */
import * as THREE from "three";

/* ------------------------------------------------------------------ */
/* Types & presets                                                    */
/* ------------------------------------------------------------------ */

export type GraphicsQualityPreset = "low" | "medium" | "high" | "ultra";

export interface GraphicsQualitySettings {
  preset: GraphicsQualityPreset;
  /** Render resolution scale multiplier (0.5 .. 2.0, applied on top of devicePixelRatio capped cleanly). */
  renderScale: number;
  /** Dynamic Resolution Scaling: temporarily reduce resolution while actively orbiting for 60fps. */
  dynamicResolution: boolean;
  /** Shadow map resolution: 0 (off) | 1024 | 2048 | 4096. */
  shadowMapSize: 0 | 1024 | 2048 | 4096;
  /** Enable distance + screen-space LOD & small-feature culling. */
  lodEnabled: boolean;
  /** Screen-space pixel diameter below which fine edges & shadow casting are culled for far objects. */
  lodEdgeCullPx: number;
  /** Screen-space pixel diameter below which tiny far objects skip rendering entirely. */
  lodSmallFeatureCullPx: number;
  /** Enable procedural atmospheric sky & volumetric cumulus cloud dome in Rendered/Concept modes. */
  volumetricClouds: boolean;
  /** Cloud coverage (0 .. 1). */
  cloudCoverage: number;
  /** Cloud wind drift speed multiplier (0 .. 2). */
  cloudSpeed: number;
  /** UI scale preference; 0 is the previous Auto-DPI setting. */
  uiScale: number;
}

export const GRAPHICS_QUALITY_STORAGE_KEY = "tomo3d.graphics.quality.v1";
export const GRAPHICS_QUALITY_EVENT = "tomo:graphics-quality-changed";
export const DEFAULT_RHINO_UI_SCALE = 1.35;
export const RHINO_UI_SCALES = [1, 1.2, DEFAULT_RHINO_UI_SCALE, 1.5] as const;
type RhinoUiScale = typeof RHINO_UI_SCALES[number];

export function normalizeRhinoUiScale(scale: unknown): RhinoUiScale {
  if (scale === 1 || scale === 1.2 || scale === 1.35 || scale === 1.5) return scale;
  // Migrate the old buttons to the closest available preset. Keep the
  // stored value so an existing SketchUp profile preserves its old scale.
  if (scale === 1.15 || scale === 1.25) return 1.2;
  return DEFAULT_RHINO_UI_SCALE;
}

export const QUALITY_PRESETS: Record<GraphicsQualityPreset, GraphicsQualitySettings> = {
  low: {
    preset: "low",
    renderScale: 0.75,
    dynamicResolution: true,
    shadowMapSize: 0,
    lodEnabled: true,
    lodEdgeCullPx: 48,
    lodSmallFeatureCullPx: 6,
    volumetricClouds: false,
    cloudCoverage: 0.35,
    cloudSpeed: 0.6,
    uiScale: 0,
  },
  medium: {
    preset: "medium",
    renderScale: 1.0,
    dynamicResolution: true,
    shadowMapSize: 1024,
    lodEnabled: true,
    lodEdgeCullPx: 28,
    lodSmallFeatureCullPx: 3,
    volumetricClouds: false,
    cloudCoverage: 0.45,
    cloudSpeed: 0.8,
    uiScale: 0,
  },
  high: {
    preset: "high",
    renderScale: 1.0,
    dynamicResolution: false,
    shadowMapSize: 2048,
    lodEnabled: true,
    lodEdgeCullPx: 16,
    lodSmallFeatureCullPx: 1.5,
    volumetricClouds: true,
    cloudCoverage: 0.48,
    cloudSpeed: 0.8,
    uiScale: 0,
  },
  ultra: {
    preset: "ultra",
    renderScale: 1.5,
    dynamicResolution: false,
    shadowMapSize: 4096,
    lodEnabled: true,
    lodEdgeCullPx: 8,
    lodSmallFeatureCullPx: 0.5,
    volumetricClouds: true,
    cloudCoverage: 0.55,
    cloudSpeed: 1.0,
    uiScale: 0,
  },
};

const PRESET_NAMES: readonly GraphicsQualityPreset[] = ["low", "medium", "high", "ultra"];

/** Clamp helper (no dependency on the viewport's own util module). */
function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/* ------------------------------------------------------------------ */
/* Persistence & high-DPI auto UI scale                               */
/* ------------------------------------------------------------------ */

/** Match the drift slider; malformed preferences must also be safe in the numeric input. */
export function cloudDriftSpeed(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 && value <= 2 ? value : 1;
}

/** Safe localStorage load: parsed values are merged onto the `high` default. */
export function loadGraphicsQuality(): GraphicsQualitySettings {
  const base: GraphicsQualitySettings = { ...QUALITY_PRESETS.high };
  try {
    if (typeof window === "undefined" || !window.localStorage) return base;
    const raw = window.localStorage.getItem(GRAPHICS_QUALITY_STORAGE_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<GraphicsQualitySettings> | null;
    if (!parsed || typeof parsed !== "object") return base;
    const merged: GraphicsQualitySettings = { ...base, ...parsed };
    if (!PRESET_NAMES.includes(merged.preset)) merged.preset = base.preset;
    merged.cloudSpeed = cloudDriftSpeed(merged.cloudSpeed);
    if (typeof merged.uiScale !== "number" || !Number.isFinite(merged.uiScale)) merged.uiScale = base.uiScale;
    return merged;
  } catch {
    return base;
  }
}

/** Safe localStorage save: failures (quota / privacy mode) are ignored. */
export function saveGraphicsQuality(settings: GraphicsQualitySettings): void {
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    window.localStorage.setItem(GRAPHICS_QUALITY_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    /* viewport keeps working with in-memory settings */
  }
}

/**
 * Auto UI scale for ultrawide 2K / 4K monitors, with a gentle devicePixelRatio
 * nudge. Thresholds match common 2560 / 3440 / 3840+ horizontal resolutions.
 */
export function computeAutoUiScale(viewportWidth: number, devicePixelRatio = 1): number {
  const width = Math.max(0, viewportWidth || 0);
  let base: number;
  if (width >= 3000) base = 1.32;
  else if (width >= 2200) base = 1.2;
  else if (width >= 1750) base = 1.1;
  else base = 1.0;

  // Low-DPI panels get a tiny reduction, very high-DPI panels a tiny lift.
  const dpr = Math.max(0, devicePixelRatio || 1);
  const adjust = dpr <= 1 ? 1 : 1 + Math.min(dpr - 1, 2) * 0.02;
  return Math.round(clamp(base * adjust, 0.85, 1.5) * 100) / 100;
}

/** The Rhino chrome uses CSS pixels. DPR is independent and still drives
 * the renderer; the untouched SketchUp chrome retains its Auto-DPI mode. */
export function resolveEffectiveUiScale(
  settings: Pick<GraphicsQualitySettings,"uiScale">,
  viewportWidth: number,
  devicePixelRatio = 1,
  profile: "rhino" | "sketchup" = "rhino",
): number {
  if (profile === "rhino") return normalizeRhinoUiScale(settings.uiScale);
  return settings.uiScale > 0
    ? clamp(settings.uiScale, 0.85, 1.5)
    : computeAutoUiScale(viewportWidth, devicePixelRatio);
}

/* ------------------------------------------------------------------ */
/* Real-time distance & screen-space LOD + frustum culling             */
/* ------------------------------------------------------------------ */

export interface LodStats {
  totalMeshes: number;
  visibleMeshes: number;
  culledSmall: number;
  simplifiedEdges: number;
}

/** userData key used to remember a mesh's author-intended castShadow flag. */
const ORIGINAL_CAST_SHADOW_KEY = "__gqOriginalCastShadow";

function hasVertexColors(mesh: THREE.Mesh): boolean {
  const material = mesh.material as THREE.Material | THREE.Material[] | undefined;
  if (!material) return false;
  const check = (m: THREE.Material): boolean =>
    (m as THREE.MeshStandardMaterial).vertexColors === true;
  return Array.isArray(material) ? material.some(check) : check(material);
}

function meshIdOf(mesh: THREE.Object3D): string | undefined {
  const id = mesh.userData["meshId"];
  return typeof id === "string" ? id : id == null ? undefined : String(id);
}

function isProtected(mesh: THREE.Mesh, selectedIds?: ReadonlySet<string>): boolean {
  if (mesh.geometry?.getAttribute?.("color")) return true; // heatmap meshes must never be LOD-culled
  if (hasVertexColors(mesh)) return true; // heatmap / analysis overlays
  if (!selectedIds || selectedIds.size === 0) return false;
  const id = meshIdOf(mesh);
  return id !== undefined && selectedIds.has(id);
}

function rememberCastShadow(mesh: THREE.Mesh): void {
  if (!(ORIGINAL_CAST_SHADOW_KEY in mesh.userData)) {
    mesh.userData[ORIGINAL_CAST_SHADOW_KEY] = mesh.castShadow;
  }
}

function restoreCastShadow(mesh: THREE.Mesh): void {
  if (ORIGINAL_CAST_SHADOW_KEY in mesh.userData) {
    mesh.castShadow = mesh.userData[ORIGINAL_CAST_SHADOW_KEY] as boolean;
  }
}

/**
 * Projected screen-space diameter (px) of a world-space bounding sphere.
 * Perspective: (2r / dist) * focalLengthPx.
 * Orthographic: (2r / orthoWorldHeight) * viewportHeightPx.
 */
function projectedPixelDiameter(
  radius: number,
  center: THREE.Vector3,
  camera: THREE.Camera,
  cameraPos: THREE.Vector3,
  viewportHeightPx: number,
): number {
  if (radius <= 0 || viewportHeightPx <= 0) return Number.POSITIVE_INFINITY;
  if (camera instanceof THREE.PerspectiveCamera) {
    const fovRad = (camera.fov * Math.PI) / 180;
    const focalPx = viewportHeightPx / (2 * Math.tan(fovRad / 2));
    const dist = Math.max(cameraPos.distanceTo(center), 1e-4);
    return (2 * radius * focalPx) / dist;
  }
  if (camera instanceof THREE.OrthographicCamera) {
    const worldHeight = Math.max((camera.top - camera.bottom) / Math.max(camera.zoom, 1e-4), 1e-4);
    return (2 * radius * viewportHeightPx) / worldHeight;
  }
  return Number.POSITIVE_INFINITY;
}

/**
 * Apply frustum + distance/screen-space LOD and small-feature culling to every
 * Mesh under `modelGroup`. Selected objects and vertex-colored heatmaps are
 * never culled. Edge overlays are found via `userData.edgeForMeshId`.
 */
export interface LodView {
  readonly camera: THREE.Camera;
  readonly viewportHeightPx: number;
}

export function applySceneLodAndCulling(
  modelGroup: THREE.Group,
  camera: THREE.Camera,
  viewportHeightPx: number,
  settings: GraphicsQualitySettings,
  selectedIds?: ReadonlySet<string>,
  additionalViews: readonly LodView[] = [],
): LodStats {
  const stats: LodStats = {
    totalMeshes: 0,
    visibleMeshes: 0,
    culledSmall: 0,
    simplifiedEdges: 0,
  };

  modelGroup.updateMatrixWorld(true);
  camera.updateMatrixWorld(true);

  const meshes: THREE.Mesh[] = [];
  const edges: THREE.LineSegments[] = [];
  modelGroup.traverse((obj) => {
    if (obj instanceof THREE.Mesh) meshes.push(obj);
    if (
      obj instanceof THREE.LineSegments &&
      obj.userData["edgeForMeshId"] !== undefined
    ) {
      edges.push(obj);
    }
  });

  stats.totalMeshes = meshes.length;

  // Group edge overlays by the mesh they annotate.
  const edgesByMeshId = new Map<string, THREE.LineSegments[]>();
  for (const line of edges) {
    const raw = line.userData["edgeForMeshId"];
    const key = typeof raw === "string" ? raw : raw == null ? "" : String(raw);
    const list = edgesByMeshId.get(key);
    if (list) list.push(line);
    else edgesByMeshId.set(key, [line]);
  }

  const setEdgeVisibility = (line: THREE.LineSegments, visible: boolean): void => {
    line.userData.lodEdgeVisible = visible;
    line.visible = visible && line.geometry.drawRange.count !== 0;
  };
  const setEdgesVisible = (id: string | undefined, visible: boolean): void => {
    if (id === undefined) return;
    const list = edgesByMeshId.get(id);
    if (list) for (const line of list) setEdgeVisibility(line, visible);
  };

  if (!settings.lodEnabled) {
    // Full detail: reveal everything and restore author-intended shadows.
    for (const mesh of meshes) {
      mesh.visible = true;
      restoreCastShadow(mesh);
    }
    for (const line of edges) setEdgeVisibility(line, true);
    stats.visibleMeshes = stats.totalMeshes;
    return stats;
  }

  // Mesh.visible is shared across all panes; evaluate each rendered camera
  // against its own pixel viewport before making a global visibility change.
  const views = [{ camera, viewportHeightPx }, ...additionalViews].map(view => {
    view.camera.updateMatrixWorld(true);
    const frustum = new THREE.Frustum().setFromProjectionMatrix(
      new THREE.Matrix4().multiplyMatrices(view.camera.projectionMatrix, view.camera.matrixWorldInverse),
    );
    const cameraPos = new THREE.Vector3();
    view.camera.getWorldPosition(cameraPos);
    return { ...view, frustum, cameraPos };
  });
  const sphere = new THREE.Sphere();

  for (const mesh of meshes) {
    const id = meshIdOf(mesh);
    const protectedObject = isProtected(mesh, selectedIds);

    // No usable bounds -> keep it at full fidelity rather than guessing.
    if (!mesh.geometry.boundingSphere) mesh.geometry.computeBoundingSphere();
    if (!mesh.geometry.boundingSphere) {
      mesh.visible = true;
      restoreCastShadow(mesh);
      setEdgesVisible(id, true);
      if (mesh.visible) stats.visibleMeshes++;
      continue;
    }

    sphere.copy(mesh.geometry.boundingSphere).applyMatrix4(mesh.matrixWorld);
    let projPx = -Infinity;
    for (const view of views) {
      if (!view.frustum.intersectsSphere(sphere)) continue;
      projPx = Math.max(projPx, projectedPixelDiameter(
        sphere.radius, sphere.center, view.camera, view.cameraPos, view.viewportHeightPx,
      ));
    }

    if (protectedObject) {
      mesh.visible = true;
      restoreCastShadow(mesh);
      setEdgesVisible(id, true);
    } else if (projPx < settings.lodSmallFeatureCullPx) {
      mesh.visible = false;
      setEdgesVisible(id, false);
      stats.culledSmall++;
    } else if (projPx < settings.lodEdgeCullPx) {
      mesh.visible = true;
      rememberCastShadow(mesh);
      mesh.castShadow = false;
      setEdgesVisible(id, false);
      stats.simplifiedEdges++;
    } else {
      mesh.visible = true;
      restoreCastShadow(mesh);
      setEdgesVisible(id, true);
    }

    if (mesh.visible) stats.visibleMeshes++;
  }

  return stats;
}

/* ------------------------------------------------------------------ */
/* Procedural volumetric cumulus + atmospheric sky dome                */
/* ------------------------------------------------------------------ */

export interface VolumetricCloudDome {
  mesh: THREE.Mesh;
  update: (args: {
    elapsedSec: number;
    sunDirection: THREE.Vector3;
    coverage: number;
    speed: number;
    cameraPos: THREE.Vector3;
    skyStyle: "day" | "concept" | "dusk";
  }) => void;
  dispose: () => void;
}

const CLOUD_VERTEX_SHADER = /* glsl */ `
  varying vec3 vDir;
  void main() {
    // Sphere is centered on the camera; object-space position gives a stable
    // view direction unaffected by the dome's translation.
    vDir = normalize(position);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;

const CLOUD_FRAGMENT_SHADER = /* glsl */ `
  varying vec3 vDir;

  uniform float uTime;
  uniform float uCoverage;
  uniform float uSpeed;
  uniform vec3  uSunDir;
  uniform vec3  uZenithColor;
  uniform vec3  uHorizonColor;
  uniform vec3  uGroundColor;
  uniform vec3  uSunColor;

  float hash21(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
  }

  float valueNoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
  }

  // 4-octave FBM (deterministic value noise, no random()).
  float fbm(vec2 p) {
    float v = 0.0;
    float amp = 0.5;
    mat2 rot = mat2(0.8, -0.6, 0.6, 0.8);
    for (int i = 0; i < 4; i++) {
      v += amp * valueNoise(p);
      p = rot * p * 2.02;
      amp *= 0.5;
    }
    return v;
  }

  void main() {
    vec3 dir = normalize(vDir);
    float h = dir.z; // Z-up (Rhino / TOMO3D convention)

    /* --- Atmospheric sky gradient --------------------------------- */
    float skyT = pow(clamp(h, 0.0, 1.0), 0.55);
    vec3 skyUp = mix(uHorizonColor, uZenithColor, skyT);
    vec3 skyDown = mix(uHorizonColor, uGroundColor, smoothstep(0.0, 0.28, -h));
    vec3 sky = h >= 0.0 ? skyUp : skyDown;

    /* --- Sun disc + Mie forward-scatter glow ----------------------- */
    float sunDot = dot(dir, normalize(uSunDir));
    float sunGlow = pow(max(sunDot, 0.0), 90.0) * 0.55
                  + pow(max(sunDot, 0.0), 10.0) * 0.16;
    float sunDisc = smoothstep(0.9987, 0.9996, sunDot);

    /* --- Curved cloud plane above the horizon ---------------------- */
    float alt = smoothstep(0.02, 0.14, h);
    // Below the fade band density is zero. Keep the sun glow outside the branch.
    vec3 col = sky;
    if (alt > 0.0) {
      vec2 uv = dir.xy * (1.0 / max(h, 0.08)) * 0.75;
      uv += vec2(uTime * uSpeed * 0.020, uTime * uSpeed * 0.008);

      float n = fbm(uv);
      float threshold = mix(0.72, 0.30, clamp(uCoverage, 0.0, 1.0));
      float density = smoothstep(threshold, threshold + 0.18, n) * alt;

      // Warm sun-lit tops, cool blue-gray undersides, silver lining toward sun.
      float lit = smoothstep(threshold, threshold + 0.34, n) * (0.45 + 0.55 * max(sunDot, 0.0));
      vec3 cloudShade = vec3(0.42, 0.50, 0.62);
      vec3 cloudLit = vec3(1.00, 0.97, 0.92);
      vec3 cloudCol = mix(cloudShade, cloudLit, lit);
      float silver = pow(max(sunDot, 0.0), 5.0) * smoothstep(threshold, threshold + 0.10, n) * 0.9;
      cloudCol += uSunColor * silver;

      // Soft horizon mist fades the cloud deck into the sky (no hard seam).
      col = mix(sky, cloudCol, density);
    }
    col += uSunColor * (sunGlow + sunDisc * 0.9) * smoothstep(-0.05, 0.15, h);

    gl_FragColor = vec4(col, 1.0);
  }
`;

interface SkyPalette {
  zenith: [number, number, number];
  horizon: [number, number, number];
  ground: [number, number, number];
  sun: [number, number, number];
}

const SKY_PALETTES: Record<"day" | "concept" | "dusk", SkyPalette> = {
  day: {
    zenith: [0.47, 0.64, 0.80],
    horizon: [0.90, 0.93, 0.95],
    ground: [0.75, 0.77, 0.78],
    sun: [1.0, 0.96, 0.89],
  },
  concept: {
    zenith: [0.30, 0.40, 0.52],
    horizon: [0.72, 0.76, 0.80],
    ground: [0.28, 0.30, 0.34],
    sun: [1.0, 0.97, 0.92],
  },
  dusk: {
    zenith: [0.10, 0.13, 0.30],
    horizon: [0.85, 0.45, 0.28],
    ground: [0.16, 0.14, 0.18],
    sun: [1.0, 0.62, 0.34],
  },
};

/** Create the inverted, camera-centered sky + cumulus cloud dome. */
export function createVolumetricCloudDome(radius = 2400): VolumetricCloudDome {
  const geometry = new THREE.SphereGeometry(radius, 32, 20);
  const uniforms = {
    uTime: { value: 0 },
    uCoverage: { value: 0.48 },
    uSpeed: { value: 0.8 },
    uSunDir: { value: new THREE.Vector3(0, 0, 1) },
    uZenithColor: { value: new THREE.Color() },
    uHorizonColor: { value: new THREE.Color() },
    uGroundColor: { value: new THREE.Color() },
    uSunColor: { value: new THREE.Color() },
  };

  const material = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: CLOUD_VERTEX_SHADER,
    fragmentShader: CLOUD_FRAGMENT_SHADER,
    side: THREE.BackSide,
    depthWrite: false,
    toneMapped: false,
  });

  const mesh = new THREE.Mesh(geometry, material);
  mesh.name = "TomoVolumetricCloudDome";
  mesh.frustumCulled = false;
  mesh.renderOrder = -100;

  // Seed with the day palette so the dome is valid before the first update().
  const applyPalette = (style: "day" | "concept" | "dusk"): void => {
    const p = SKY_PALETTES[style];
    uniforms.uZenithColor.value.setRGB(p.zenith[0], p.zenith[1], p.zenith[2]);
    uniforms.uHorizonColor.value.setRGB(p.horizon[0], p.horizon[1], p.horizon[2]);
    uniforms.uGroundColor.value.setRGB(p.ground[0], p.ground[1], p.ground[2]);
    uniforms.uSunColor.value.setRGB(p.sun[0], p.sun[1], p.sun[2]);
  };
  applyPalette("day");

  const update: VolumetricCloudDome["update"] = ({
    elapsedSec,
    sunDirection,
    coverage,
    speed,
    cameraPos,
    skyStyle,
  }) => {
    uniforms.uTime.value = elapsedSec;
    uniforms.uCoverage.value = clamp(coverage, 0, 1);
    uniforms.uSpeed.value = clamp(speed, 0, 2);
    if (sunDirection.lengthSq() > 1e-8) {
      uniforms.uSunDir.value.copy(sunDirection).normalize();
    }
    // Keep the dome centered on the camera so it can never be exited.
    mesh.position.copy(cameraPos);
    applyPalette(skyStyle);
  };

  const dispose = (): void => {
    geometry.dispose();
    material.dispose();
  };

  return { mesh, update, dispose };
}
