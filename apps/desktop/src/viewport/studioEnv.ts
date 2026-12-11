/*
 * Wave Q-10B: procedural Studio PBR environment map + viewport CAD-drop
 * helpers.
 *
 * `createProceduralStudioScene()` builds a pure-Three.js light-studio room
 * (dark shell, emissive softbox panels, strip lights and a floor bounce
 * card; zero external HDRI URLs). `bakeProceduralStudioEnvironment()`
 * bakes it through `THREE.PMREMGenerator.fromScene()` into a texture that
 * Viewport3D attaches to `scene.environment` in Rendered / Concept /
 * Shaded modes so PBR materials pick up believable studio reflections.
 * Baking is wrapped in try/catch: when WebGL PMREM is unavailable it
 * returns null and the viewport simply keeps its direct lights.
 *
 * The CAD-drop helpers (`isSupportedCadFilename`, ...) back the frosted
 * drag-and-drop overlay in Viewport3D; the actual parsing stays in the
 * lazy `core/geometry/cadIoImport.ts` importer wired from App.tsx.
 */
import * as THREE from "three";
import type { DisplayMode } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Procedural studio scene                                            */
/* ------------------------------------------------------------------ */

function studioPanel(
  name: string,
  width: number,
  height: number,
  color: THREE.Color,
  position: [number, number, number],
): THREE.Mesh {
  const mat = new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(width, height), mat);
  mesh.name = name;
  mesh.position.set(position[0], position[1], position[2]);
  mesh.lookAt(0, 0, 0);
  mesh.userData["studioPanel"] = true;
  return mesh;
}

/** Pure-Three.js light-studio room used for PMREM baking. No external assets. */
export function createProceduralStudioScene(): THREE.Scene {
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x111318);

  /* Dark room shell the panels are mounted inside (seen from within). */
  const room = new THREE.Mesh(
    new THREE.SphereGeometry(50, 32, 16),
    new THREE.MeshBasicMaterial({
      color: new THREE.Color(0.035, 0.04, 0.05),
      side: THREE.BackSide,
    }),
  );
  room.name = "studio-room";
  scene.add(room);

  /* Dim floor bounce card so undersides catch a soft lift. */
  const floor = new THREE.Mesh(
    new THREE.PlaneGeometry(60, 60),
    new THREE.MeshBasicMaterial({
      color: new THREE.Color(0.12, 0.11, 0.1),
      side: THREE.DoubleSide,
    }),
  );
  floor.name = "studio-floor-bounce";
  floor.position.set(0, 0, -12);
  scene.add(floor);

  /* Key softbox (large, warm white, HDR luminance > 1 for PMREM). */
  scene.add(studioPanel("studio-key-panel", 22, 14, new THREE.Color(6, 5.6, 5), [18, -14, 20]));
  /* Fill softbox (cooler, dimmer, opposite side). */
  scene.add(studioPanel("studio-fill-panel", 16, 10, new THREE.Color(2.2, 2.6, 3.4), [-20, -10, 12]));
  /* Overhead softbox. */
  scene.add(studioPanel("studio-top-softbox", 18, 18, new THREE.Color(3.2, 3.2, 3.2), [0, 2, 24]));
  /* Vertical rim strips front/back for crisp metal edge highlights. */
  scene.add(studioPanel("studio-rim-strip", 3, 26, new THREE.Color(5, 5.2, 5.8), [-6, 22, 10]));
  scene.add(studioPanel("studio-front-strip", 26, 3, new THREE.Color(4, 4, 4), [0, -24, 8]));

  return scene;
}

/** Dispose every geometry/material of a baked-then-discarded studio scene. */
export function disposeStudioScene(scene: THREE.Scene): void {
  scene.traverse((obj) => {
    const mesh = obj as THREE.Mesh;
    if (mesh.geometry) mesh.geometry.dispose();
    const mat = (mesh as { material?: THREE.Material | THREE.Material[] }).material;
    if (Array.isArray(mat)) mat.forEach((m) => m.dispose());
    else if (mat) mat.dispose();
  });
}

/**
 * Bake the procedural studio into a PMREM environment texture.
 * Returns null (graceful fallback) when no renderer is supplied or when
 * WebGL PMREM baking throws (unsupported context / headless drivers).
 */
export function bakeProceduralStudioEnvironment(
  renderer: THREE.WebGLRenderer | null | undefined,
): THREE.Texture | null {
  if (!renderer) return null;
  let pmrem: THREE.PMREMGenerator | null = null;
  let studioScene: THREE.Scene | null = null;
  try {
    pmrem = new THREE.PMREMGenerator(renderer);
    studioScene = createProceduralStudioScene();
    const renderTarget = pmrem.fromScene(studioScene, 0.04);
    return renderTarget.texture;
  } catch {
    return null;
  } finally {
    if (studioScene) disposeStudioScene(studioScene);
    if (pmrem) pmrem.dispose();
  }
}

export interface StudioEnvironmentHandle {
  texture: THREE.Texture | null;
  dispose: () => void;
}

/**
 * Bake + attach the studio environment to `scene.environment`.
 * The returned handle detaches and disposes the texture on `dispose()`.
 */
export function attachProceduralStudioEnvironment(
  scene: THREE.Scene,
  renderer: THREE.WebGLRenderer | null | undefined,
): StudioEnvironmentHandle {
  const texture = bakeProceduralStudioEnvironment(renderer);
  if (texture) scene.environment = texture;
  return {
    texture,
    dispose: () => {
      if (texture && scene.environment === texture) scene.environment = null;
      if (texture) texture.dispose();
    },
  };
}

/** Studio reflections are wanted in Rendered / Concept / Shaded( metallic tint). */
export function shouldUseStudioEnvironment(displayMode: DisplayMode | string): boolean {
  return displayMode === "rendered" || displayMode === "concept" || displayMode === "shaded";
}

/* ------------------------------------------------------------------ */
/* Drag-and-drop CAD file helpers (9 formats)                         */
/* ------------------------------------------------------------------ */

export const DROPPED_CAD_EXTENSIONS = [
  ".obj",
  ".stl",
  ".ply",
  ".dxf",
  ".gltf",
  ".glb",
  ".svg",
  ".off",
  ".3dm",
] as const;

export type DroppedCadExtension = (typeof DROPPED_CAD_EXTENSIONS)[number];

/** True when `filename` ends in one of the 9 supported CAD extensions. */
export function isSupportedCadFilename(filename: string): boolean {
  if (!filename) return false;
  const clean = filename.trim().split(/[?#]/)[0] ?? "";
  const dot = clean.lastIndexOf(".");
  if (dot < 0) return false;
  const slash = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  if (dot < slash) return false;
  const ext = clean.slice(dot).toLowerCase();
  return (DROPPED_CAD_EXTENSIONS as readonly string[]).includes(ext);
}

/** Keep only files whose names are supported CAD drop targets. */
export function filterSupportedCadFiles<T extends { name: string }>(files: readonly T[]): T[] {
  return files.filter((f) => isSupportedCadFilename(f.name));
}
