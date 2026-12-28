import * as THREE from "three";
import type { CameraPreset, DisplayMode } from "../types/blueprint";

export const DISPLAY_MODES: { id: DisplayMode; label: string }[] = [
  { id: "wireframe", label: "Wireframe" },
  { id: "shaded", label: "Shaded" },
  { id: "ghosted", label: "Ghosted" },
  { id: "xray", label: "X-Ray" },
  { id: "rendered", label: "Rendered" },
  { id: "arctic", label: "Arctic" },
  { id: "technical", label: "Technical" },
  { id: "pen", label: "Pen" },
  { id: "artistic", label: "Artistic" },
  { id: "monochrome", label: "Monochrome" },
  { id: "concept", label: "Concept" },
  { id: "zebra", label: "Zebra" },
  { id: "curvature-gaussian", label: "Gaussian curvature" },
  { id: "curvature-mean", label: "Mean curvature" },
  { id: "curvature-minimum", label: "Minimum curvature" },
  { id: "curvature-maximum", label: "Maximum curvature" },
  { id: "emap", label: "EMap" },
  { id: "draftangle", label: "Draft Angle" },
];

export const LIGHT_BACKDROP_MODES: ReadonlySet<DisplayMode> = new Set([
  "arctic",
  "technical",
  "pen",
  "artistic",
  "monochrome",
  "concept",
]);

/** Wave R6-6B1 paper / ink / clay palette for the Artistic & Monochrome modes. */
export const ARTISTIC_PAPER = "#f3ead8";
export const ARTISTIC_CLAY = "#c8a67a";
export const ARTISTIC_EDGE = "#3a2f26";
export const MONOCHROME_PAPER = "#f8f9fb";
export const MONOCHROME_CLAY = "#e9ebee";
export const MONOCHROME_EDGE = "#1e232b";
/** Wave R9-1B Rhino 9 Concept palette: crisp blue-gray sky, matte blue-gray clay, charcoal creases. */
export const CONCEPT_SKY = "#dce6f0";
export const CONCEPT_CLAY = "#b7c8dc";
export const CONCEPT_EDGE = "#20262e";

export const CAMERA_PRESETS: { id: CameraPreset; label: string }[] = [
  { id: "perspective", label: "Perspective" },
  { id: "top", label: "Top" },
  { id: "front", label: "Front" },
  { id: "right", label: "Right" },
  { id: "bottom", label: "Bottom" },
  { id: "back", label: "Back" },
  { id: "left", label: "Left" },
  { id: "isometric", label: "Isometric" },
];

/* Classic Rhino 2x2: TL Top, TR Perspective, BL Front, BR Right */
export const FOUR_PRESETS: CameraPreset[] = ["top", "perspective", "front", "right"];
export const FOUR_POS: Record<CameraPreset, { col: number; row: number }> = {
  top: { col: 0, row: 0 },
  perspective: { col: 1, row: 0 },
  front: { col: 0, row: 1 },
  right: { col: 1, row: 1 },
  bottom: { col: 0, row: 1 },
  back: { col: 1, row: 1 },
  left: { col: 0, row: 1 },
  isometric: { col: 1, row: 0 },
};

export const PRESET_LABEL: Record<CameraPreset, string> = {
  perspective: "Perspective",
  top: "Top",
  front: "Front",
  right: "Right",
  bottom: "Bottom",
  back: "Back",
  left: "Left",
  isometric: "Isometric",
};

export const SELECTION_YELLOW = 0xffd84d;
export const LOCKED_GRAY = 0x8d97a1;
export const CYAN = 0x35d3f5;
export const AMBER = 0xf5b93d;

export function presetDirection(preset: CameraPreset): THREE.Vector3 {
  switch (preset) {
    case "top":
      return new THREE.Vector3(0, 0, 1);
    case "bottom":
      return new THREE.Vector3(0, 0, -1);
    case "front":
      return new THREE.Vector3(0, -1, 0);
    case "back":
      return new THREE.Vector3(0, 1, 0);
    case "right":
      return new THREE.Vector3(1, 0, 0);
    case "left":
      return new THREE.Vector3(-1, 0, 0);
    case "isometric":
      return new THREE.Vector3(1, -1, 1).normalize();
    default:
      return new THREE.Vector3(1, -1, 0.62).normalize();
  }
}

export function presetUp(preset: CameraPreset): THREE.Vector3 {
  /* Top/Bottom plan views look along ±Z, so screen-up is +Y.
     Every other view keeps Rhino's Z-up screen-up. */
  return preset === "top" || preset === "bottom"
    ? new THREE.Vector3(0, 1, 0)
    : new THREE.Vector3(0, 0, 1);
}

export function meshColor(c: [number, number, number]): THREE.Color {
  const max = Math.max(c[0], c[1], c[2], 0.0001);
  const div = max > 1.001 ? 255 : 1;
  return new THREE.Color(c[0] / div, c[1] / div, c[2] / div);
}

export function parseColorSafe(value: string | undefined, fallback: number): THREE.Color {
  if (!value) return new THREE.Color(fallback);
  try {
    const c = new THREE.Color(value);
    return c;
  } catch {
    return new THREE.Color(fallback);
  }
}

export function finiteOr(value: number | undefined, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

export function disposeObject(root: THREE.Object3D) {
  root.traverse((obj) => {
    const mesh = obj as THREE.Mesh;
    if (mesh.geometry) mesh.geometry.dispose();
    const mat = (mesh as { material?: unknown }).material as
      | THREE.Material
      | THREE.Material[]
      | undefined;
    if (Array.isArray(mat)) mat.forEach((m) => m.dispose());
    else if (mat) mat.dispose();
  });
}
