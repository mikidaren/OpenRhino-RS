import type { BlueprintGraph, BooleanOp, CameraPreset, DisplayMode, ModelingAids } from "../types/blueprint";
import type { LayerState } from "./types";

export const EMPTY_GRAPH: BlueprintGraph = {
  version: "1.0",
  name: "Untitled Blueprint",
  description: "",
  nodes: [
    {
      id: "event_begin_build",
      kind: "event.on_build",
      position: [120, 160],
      params: {},
      label: "Event BeginBuild",
    },
  ],
  wires: [],
};

export const DEFAULT_LAYERS: LayerState[] = [
  { name: "Default", color: [150, 160, 175] },
  { name: "Architecture", color: [140, 165, 195] },
  { name: "Structure", color: [120, 125, 135] },
  { name: "Mechanical", color: [185, 150, 70] },
  { name: "RhinoModel", color: [198, 110, 58] },
  { name: "Curves", color: [61, 211, 245] },
];

const RHINO_TEMPLATE_LAYERS: LayerState[] = DEFAULT_LAYERS.map((layer, index) => ({
  ...layer,
  name: index === 0 ? "Default" : `Layer ${String(index).padStart(2, "0")}`,
}));

export const workspaceTemplateLayers = (profile: "rhino" | "sketchup") =>
  profile === "rhino" ? RHINO_TEMPLATE_LAYERS : DEFAULT_LAYERS;

export const isWorkspaceTemplateLayers = (layers: readonly LayerState[]) =>
  layers === RHINO_TEMPLATE_LAYERS || layers === DEFAULT_LAYERS;

export const LAYER_PALETTE: [number, number, number][] = [
  [214, 128, 64],
  [80, 180, 170],
  [168, 120, 210],
  [132, 178, 92],
  [72, 148, 196],
  [190, 90, 80],
];

export const MESH_COLORS: Record<string, [number, number, number]> = {
  Box: [198, 110, 58],
  Cylinder: [72, 148, 196],
  Sphere: [132, 178, 92],
  Cone: [168, 120, 210],
  Torus: [80, 180, 170],
  Plane: [170, 175, 182],
  ExtrudeCrv: [196, 154, 92],
  Pipe: [190, 90, 80],
  Revolve: [150, 170, 190],
  Loft: [150, 170, 190],
};

export const PRIMITIVE_KINDS: Record<string, "box" | "cylinder" | "sphere" | "cone" | "torus" | "plane"> = {
  Box: "box",
  Cylinder: "cylinder",
  Sphere: "sphere",
  Cone: "cone",
  Torus: "torus",
  Plane: "plane",
};

export const CURVE_KINDS: Record<
  string,
  "line" | "polyline" | "circle" | "arc" | "rectangle" | "polygon" | "helix" | "nurbs"
> = {
  Line: "line",
  Polyline: "polyline",
  Circle: "circle",
  Arc: "arc",
  Rectangle: "rectangle",
  Polygon: "polygon",
  Helix: "helix",
  InterpCrv: "nurbs",
};

export const BOOLEAN_OPS: Record<string, BooleanOp> = {
  BooleanUnion: "Union",
  BooleanDifference: "Difference",
  BooleanIntersection: "Intersection",
};

export const DISPLAY_BY_COMMAND: Record<string, DisplayMode> = {
  Shaded: "shaded",
  Wireframe: "wireframe",
  Ghosted: "ghosted",
  XRay: "xray",
  Rendered: "rendered",
  Arctic: "arctic",
  Technical: "technical",
  Pen: "pen",
  Artistic: "artistic",
  Monochrome: "monochrome",
  Concept: "concept",
  Zebra: "zebra",
  EMap: "emap",
  DraftAngle: "draftangle",
};

export const CAMERA_BY_COMMAND: Record<string, CameraPreset> = {
  Top: "top",
  Front: "front",
  Right: "right",
  Perspective: "perspective",
  Bottom: "bottom",
  Back: "back",
  Left: "left",
  Isometric: "isometric",
  Iso: "isometric",
};

export const DEFAULT_AIDS: ModelingAids = {
  gridSnap: false,
  gridSnapStep: 5,
  ortho: false,
  planar: false,
  osnap: true,
  osnapFilters: {
    end: true,
    near: true,
    point: true,
    mid: true,
    cen: true,
    int: false,
    perp: false,
    tan: false,
    quad: false,
    grid: true,
  },
  smartTrack: true,
  gumball: true,
  gumballMode: "translate",
  showGrid: true,
  recordHistory: true,
};
