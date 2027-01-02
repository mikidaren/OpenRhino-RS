export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export interface Plane {
  origin: Vec3;
  x_axis: Vec3;
  y_axis: Vec3;
  normal: Vec3;
}

export type CurveKind =
  | "Polyline"
  | "Line"
  | "Circle"
  | "Arc"
  | "Rectangle"
  | "Polygon"
  | "Nurbs"
  | "Helix";

export interface CurveData {
  /** A DXF ARC whose affine placement no longer preserves circularity. */
  cadNonCircularArc?: true;
  bakeSource?: import("../core/blueprint/bakeOwnership").BakeSource;
  id?: string;
  name?: string;
  layer?: string;
  color?: [number, number, number];
  points: Vec3[];
  closed: boolean;
  kind: CurveKind;
}

export interface HeatmapMetadata {
  title: string;
  unit: string;
  minValue: number;
  maxValue: number;
  palette?: "depthmapx" | "turbo" | "viridis" | string;
}

export interface TriMeshData {
  /** Transient exact gesture only: trailing display vertices drawn as point markers, never faces. */
  previewPointCount?: number;
  bakeSource?: import("../core/blueprint/bakeOwnership").BakeSource;
  id: string;
  name: string;
  layer: string;
  color: [number, number, number];
  positions: [number, number, number][];
  normals: [number, number, number][];
  indices: number[];
  edges: [number, number, number][];
  /** PBR opacity authored by the Rust `TriMesh` (`0.02..1.0`, default `1.0`); < 0.99 renders translucent glass in WebGL. */
  opacity?: number;
  /** PBR roughness authored by the Rust `TriMesh` (`0..1`, default `0.55`). */
  roughness?: number;
  /** PBR metalness authored by the Rust `TriMesh` (`0..1`, default `0.0`). */
  metalness?: number;
  /** Optional per-vertex RGB colors [0..255] matching `positions.length`. */
  vertexColors?: [number, number, number][];
  /** Optional scientific heatmap metadata (drives the Viewport3D legend). */
  heatmapMeta?: HeatmapMetadata;
}

export type PinType =
  | "Exec"
  | "Float"
  | "Int"
  | "Bool"
  | "String"
  | "Vec3"
  | "Plane"
  | "Curve"
  | "Geometry"
  | "Brep"
  | "BrepList"
  | "NurbsCurve"
  | "NurbsSurface"
  | "FloatList"
  | "BoolList"
  | "Interval"
  | "CurveList"
  | "GeometryList"
  | "Vec3List"
  | "FloatTree"
  | "BoolTree"
  | "Vec3Tree"
  | "PhysicsGoals"
  | "EdgeRefs" | "FaceRefs" | "VertexRefs";

export type PinDirection = "Input" | "Output";

/** Oriented numeric domain; start and end are never sorted. */
export type BlueprintInterval = { start: number; end: number };

export type BlueprintTreeBranch<T> = { path: number[]; items: T[] };
export type BlueprintTreeRange = Readonly<{ path: readonly number[]; start: number; count: number }>;
export type BlueprintTreeReceipt = Readonly<{ node: string; port: string; branches: readonly BlueprintTreeRange[] }>;

/** Goals are supplied by Rust; the editor only carries this value over typed wires. */
export type BlueprintPhysicsGoal =
  | {kind:"clamp_length";particles:[number,number];min_length:number|null;max_length:number|null;stiffness:number}
  | {kind:"equalize_lengths";edges:[number,number][];stiffness:number}
  | { kind: "on_plane"; particles: number[]; origin: Vec3; normal: Vec3; stiffness: number }
  | { kind: "direction_angle"; particles: [number, number, number, number]; rest_radians: number | null; stiffness: number }
  | { kind: "hinge"; particles: [number, number, number, number]; rest_radians: number | null; stiffness: number }
  | { kind: "sphere_collision"; particles: number[]; radii: number[]; stiffness: number }
  | { kind: "anchor"; particle: number; target: Vec3 | null }
  | { kind: "spring"; particles: [number, number]; rest_length: number | null; stiffness: number }
  | { kind: "load"; particle: number; force: Vec3 }
  | { kind: "angle"; particles: [number, number, number]; rest_radians: number | null; stiffness: number }
  | { kind: "planarize"; particles: number[]; stiffness: number };

/** Native opaque topology identities; the editor only transports typed references. */
export type BlueprintTopologyRef = {source_node:string;source_port:string;item:number;topology_id:string};

export type PinValue =
  | { kind: "Exec" }
  | { kind: "Float"; value: number }
  | { kind: "Int"; value: number }
  | { kind: "Bool"; value: boolean }
  | { kind: "String"; value: string }
  | { kind: "Vec3"; value: Vec3 }
  | { kind: "Plane"; value: Plane }
  | { kind: "Curve"; value: CurveData }
  | { kind: "Geometry"; value: TriMeshData }
  | { kind: "FloatList"; value: number[] }
  | { kind: "BoolList"; value: boolean[] }
  | { kind: "Interval"; value: BlueprintInterval }
  | { kind: "CurveList"; value: CurveData[] }
  | { kind: "GeometryList"; value: TriMeshData[] }
  | { kind: "Vec3List"; value: Vec3[] }
  | { kind: "FloatTree"; value: BlueprintTreeBranch<number>[] }
  | { kind: "BoolTree"; value: BlueprintTreeBranch<boolean>[] }
  | { kind: "Vec3Tree"; value: BlueprintTreeBranch<Vec3>[] }
  | { kind: "PhysicsGoals"; value: BlueprintPhysicsGoal[] }
  | { kind: "EdgeRefs" | "FaceRefs" | "VertexRefs"; value: BlueprintTopologyRef[] };

export interface PinDef {
  id: string;
  name: string;
  pin_type: PinType;
  direction: PinDirection;
  default_value?: PinValue | null;
}

export type NodeCategory =
  | "Event"
  | "Input"
  | "Math"
  | "Flow"
  | "Curve"
  | "Solid"
  | "Transform"
  | "Output"
  | "List"
  | "SubD";

export interface NodeSpec {
  kind: string;
  title: string;
  category: NodeCategory;
  is_pure: boolean;
  description: string;
  inputs: PinDef[];
  outputs: PinDef[];
}

export interface NodeInstance {
  id: string;
  kind: string;
  position: [number, number];
  params: Record<string, PinValue>;
  label?: string | null;
  /** Grasshopper-style live viewport preview flag (default true; false mutes preview). */
  preview?: boolean;
}

export interface Wire {
  id: string;
  from_node: string;
  from_pin: string;
  to_node: string;
  to_pin: string;
}

export type NativeWallThicknessBindingV1 = Readonly<{
  definition:string; object:string; body:string;
  negative_face:string; positive_face:string; axis:"x"|"y"; center_local_mm:number;
}>;

/** Editor-side cluster interfaces point to authoritative flat graph endpoints. */
export interface BlueprintClusterPort {
  id: string;
  name: string;
  direction: PinDirection;
  pinType: PinType;
  nodeId: string;
  pinId: string;
}

export interface BlueprintCluster {
  id: string;
  name: string;
  position: [number, number];
  nodeIds: string[];
  ports: BlueprintClusterPort[];
}

/** A public parameter is metadata pointing to the canonical flat graph value. */
export type BlueprintParameterScalar = Extract<PinValue,{kind:"Float"|"Int"|"Bool"|"String"}>;
export type BlueprintParameterUnit = "m"|"mm"|"deg"|"rad"|"ratio"|"percent"|"unitless";
export type BlueprintParameterControl = "slider"|"number"|"toggle"|"text"|"enum";
export type BlueprintPublicParameter = {
  id:string;key:string;label:string;group?:string;order?:number;
  scope:"global"|"cluster";clusterId?:string;
  target:{nodeId:string;paramKey:string;pinDirection:PinDirection};
  pinType:BlueprintParameterScalar["kind"];control:BlueprintParameterControl;
  storageUnit?:BlueprintParameterUnit;displayUnit?:BlueprintParameterUnit;
  min?:number;max?:number;step?:number;defaultValue?:BlueprintParameterScalar;
  options?:{label:string;value:BlueprintParameterScalar}[];
};
export interface BlueprintParameterSurface {
  schema:"tomo.blueprint.parameter-surface/1";
  parameters:BlueprintPublicParameter[];
}

export interface BlueprintGraph {
  version: string;
  name: string;
  description: string;
  nodes: NodeInstance[];
  wires: Wire[];
  /** Presentation and interface only: native evaluation always sees the flat graph. */
  clusters?: BlueprintCluster[];
  /** Future/malformed package metadata round-trips; only public authoring validates it. */
  parameterSurface?: unknown;
  /** Immutable native output relations. Current values are read from the native owner. */
  nativeWallControls?: NativeWallThicknessBindingV1[];
}

export interface EvalDiagnostic {
  node_id?: string | null;
  severity: string;
  message: string;
}

export interface NodeTiming {
  node_id: string;
  duration_us: number;
}

export interface EvaluationResult {
  blueprintVisuals?: readonly import("./blueprintPreviewVisual").BlueprintPreviewVisual[];
  /** Correlates the authored graph to previewable Rust ports; not geometry authority. */
  exactBlueprint?: Readonly<{
    pins:readonly Readonly<{node:string;port:string;status:"ready"|"failed";memberCount?:number;aliases?:readonly string[]}>[];
    complete:boolean;
    trees?:readonly BlueprintTreeReceipt[];
    physicsReports?:readonly import("./blueprintPhysicsReport").PhysicsSolveReport[];
    massPropertiesReports?:readonly import("../core/blueprint/massPropertiesReport").MassPropertiesReport[];
    visuals?:readonly Readonly<{entityId:string;node:string;port:string}>[];
  }>;
  meshes: TriMeshData[];
  curves: CurveData[];
  diagnostics: EvalDiagnostic[];
  timings: NodeTiming[];
  total_duration_ms: number;
  freecad_sync_requested: boolean;
  step_export_path?: string | null;
}

export type DisplayMode =
  | "shaded"
  | "wireframe"
  | "ghosted"
  | "xray"
  | "rendered"
  | "arctic"
  | "technical"
  | "pen"
  | "zebra"
  | "curvature-gaussian"
  | "curvature-mean"
  | "curvature-minimum"
  | "curvature-maximum"
  | "emap"
  | "draftangle"
  | "artistic"
  | "monochrome"
  | "concept";
export type CameraPreset =
  | "perspective"
  | "top"
  | "front"
  | "right"
  | "bottom"
  | "back"
  | "left"
  | "isometric";
export type ViewportLayout = "single" | "4view";
export type GumballMode = "translate" | "rotate" | "scale";
export type BooleanOp = "Union" | "Difference" | "Intersection";

export type ArchCategory =
  | "Generic"
  | "Wall"
  | "Slab"
  | "Column"
  | "Beam"
  | "CurtainWall"
  | "Roof"
  | "Mass"
  | "Site"
  | "Furniture";

export type ArchPhase = "Existing" | "New Construction" | "Demolished";

export type ArchMaterialId =
  | "steel"
  | "white-concrete"
  | "default"
  | "concrete"
  | "timber"
  | "glass"
  | "aluminum"
  | "corten"
  | "travertine"
  | "plaster"
  | "brick"
  | "water";

export interface ArchMaterialDef {
  id: ArchMaterialId;
  name: string;
  nameZh: string;
  color: string;
  roughness: number;
  metalness: number;
  opacity: number;
  transparent?: boolean;
}

export interface ArchObjectProps {
  category: ArchCategory;
  level: string;
  baseOffset: number;
  topOffset: number;
  mark: string;
  /** Legacy field, kept for backwards compatibility only; never rendered in the UI. */
  phase?: ArchPhase;
  comments: string;
  materialId: ArchMaterialId;
  customMaterialName?: string;
  customColor?: string;
  customRoughness?: number;
  customMetalness?: number;
  customOpacity?: number;
}

export interface ArchLevelDef {
  id: string;
  name: string;
  elevation: number;
  storyHeight: number;
}

export type SubObjectKind = "face" | "edge" | "vertex";

export type SubDComponent = { kind: "face" | "vertex"; index: number } | { kind: "edge"; vertices: [number, number] };
export type SubDSelectionMode = SubObjectKind | "auto";
export interface SubObjectSelection {
  meshId: string;
  kind: SubObjectKind;
  triangleIndices: number[];
  vertexIndices: number[];
  normal: [number, number, number];
  centroid: [number, number, number];
  area: number;
  edgeSegment?: [[number, number, number], [number, number, number]];
  controlComponent?: SubDComponent;
  chainSeed?: boolean; // transient highlight during SelEdgeLoop / SelEdgeRing
  controlPath?: [number, number, number][];
  /** Directed cage fraction on box-mode edge hits only. */
  controlEdgeParameter?: number;
}

export type RhinoUnitSystem = "mm" | "cm" | "m" | "ft" | "in";

export interface RhinoOptionsState {
  units: RhinoUnitSystem;
  displayPrecision: number;
  grid: {
    count: number;
    minorSpacing: number;
    majorEvery: number;
    showAxes: boolean;
    showGrid: boolean;
  };
  appearance: {
    language: "en" | "zh-CN";
    theme: "rhino-dark" | "rhino-light";
    viewportBgTop: string;
    viewportBgBottom: string;
    selectionColor: string;
    subObjectColor: string;
    accentColor: string;
  };
  render: {
    sunElevationDeg: number;
    sunAzimuthDeg: number;
    sunIntensity: number;
    ambientIntensity: number;
    shadowsEnabled: boolean;
    groundShadowPlane: boolean;
    exposure: number;
    envStyle: "studio" | "sky" | "overcast";
    sketchUpEnvironmentPreset?: string;
    sketchUpEnvironmentBackground?: string;
    sketchUpEnvironmentLightStyle?: "studio" | "sky" | "overcast";
    sketchUpSunForShading?: boolean;
    sketchUpTimeOffsetMinutes?: number;
  };
  displayOverrides: {
    showEdges: boolean;
    showIsocurves: boolean;
    edgeOpacity: number;
    arcticAmbientStrength: number;
    penPaperColor: string;
    technicalBgColor: string;
  };
  modelingAids: {
    gridSnapStep: number;
    orthoAngleDeg: number;
    osnapRadiusPx: number;
    gumballSize: number;
    pushPullMode: "extrude" | "extend";
    precisionGuard: boolean;
    precisionGuardAngleDeg: number;
  };
  customAliases: Record<string, string>;
}

export type OsnapKind =
  | "End"
  | "Near"
  | "Point"
  | "Mid"
  | "Cen"
  | "Int"
  | "Perp"
  | "Tan"
  | "Quad"
  | "Node"
  | "Vertex"
  | "Grid";

/** One key per OsnapKind. All keys are optional so older saved states stay valid; missing keys fall back to DEFAULT_OSNAP_FILTERS. */
export interface OsnapFilters {
  end?: boolean;
  near?: boolean;
  point?: boolean;
  mid?: boolean;
  cen?: boolean;
  int?: boolean;
  perp?: boolean;
  tan?: boolean;
  quad?: boolean;
  node?: boolean;
  vertex?: boolean;
  grid?: boolean;
}

/** Rhino defaults: End/Near/Point/Mid/Cen/Grid on; Int/Perp/Tan/Quad off. */
export const DEFAULT_OSNAP_FILTERS: Required<OsnapFilters> = {
  end: true,
  near: true,
  point: true,
  mid: true,
  cen: true,
  int: false,
  perp: false,
  tan: false,
  quad: false,
  node: false,
  vertex: false,
  grid: true,
};

/** A transient, certified authored edge hit from the final Pencil pointer pick. */
export type PencilEdgeReceipt = Readonly<{
  curve: CurveData;
  segmentIndex: number;
  point: [number, number, number];
}>;

/** A separate native surface rim, certified from a visible render resident. */
export type PencilSurfaceRimHit = Readonly<{
  source:TriMeshData;edgeId:string;t:number;point:[number,number,number];
}>;
export interface SnapHit {
  /** Original acquired geometry point when Project changes the committed point. */
  sourcePoint?: [number, number, number];
  sourceScreen?: { x: number; y: number };
  pencilEdge?: PencilEdgeReceipt;
  pencilRim?: PencilSurfaceRimHit;
  point: [number, number, number];
  kind: OsnapKind;
  screenX?: number;
  screenY?: number;
}

export type PickConstraint =
  | { kind: "cplane" }
  | { kind: "height"; basePoint: [number, number, number] }
  | { kind: "surface-distance"; basePoint: [number, number, number]; axis: [number, number, number] };

export interface InteractivePreview {
  exactCopyGhost?: import("../viewport/exactCopyGhostPreview").ExactCopyGhostPreview;
  protectedObjects?: import("../app/protectedObjectPick").ProtectedObjectPreview;
  curves: CurveData[];
  meshes: TriMeshData[];
  guideLines: Array<{
    from: [number, number, number];
    to: [number, number, number];
    color?: string;
    dashed?: boolean;
  }>;
  markers: [number, number, number][];
  textAnnotation?: import("../viewport/textAnnotation").TextAnnotationPreview;
  dimensionLabel?: string;
  dimensionAnchor?: [number, number, number];
}

type ControlPoint = [number, number, number];
export type ComponentDelta =
  | { translate: ControlPoint }
  | { scalePoint: (point: ControlPoint) => ControlPoint; copy?: boolean };

export type InteractiveViewportPointFrame = Readonly<{
  plane: import("../viewport/cplane").CPlaneState;
  preset: CameraPreset;
  /** Allow picking across any model viewport pane (Top/Front/Right/4View/Perspective). */
  anyPane?: true;
  /** Original document CPlane captured at start when `plane` was adapted to an elevation view. */
  basePlane?: import("../viewport/cplane").CPlaneState;
}>;
export type InteractiveViewportPointSource = Readonly<{session:InteractiveSessionState;frame?:InteractiveViewportPointFrame;generation:number;pane?:CameraPreset}>;

export interface InteractiveSessionState {
  textAnnotationContent?: import("../viewport/textAnnotation").TextAnnotationContent;
  protectedObjectPick?: import("../app/protectedObjectPick").ProtectedObjectPick;
  exactCurveConstruction?: import("../app/exactCurveConstructionV2").ExactCurveConstructionCaptureV2;
  /** Render-only cache for a leased native transform, never a commit target. */
  exactGhostMesh?: TriMeshData;
  /** Native selected topology for command-local staged Copy snaps. */
  exactCopySnapSource?: import("../viewport/stagedCopySnaps").ExactCopySnapSource;
  /** Revocable ownership of the native whole-object transform selection step. */
  exactTransformPostSelect?: () => boolean;
  /** Revocable ownership of an ordered native edge or face pick. */
  exactComponentPostSelect?: () => boolean;
  exactDocumentFinish?: () => void;
  exactDocumentText?: (raw:string) => boolean;
  exactDocumentPoint?: (point:[number,number,number], source?:InteractiveViewportPointSource) => void;
  exactPencilDrag?: (start:[number,number,number],end:[number,number,number])=>Promise<void>;
  pencilInstance?: string;
  pencilDirectionReady?:boolean;
  pencilSurfaceMode?: "slopesplit"|"direction"|"ring"|"project"|"onsurface"|"splitface";
  exactPencilReset?: () => boolean;
  exactDocumentCancel?: () => void;
  editDotId?: string;
  dimensionChainPlacing?:boolean;
  dimensionEdit?:{id:string;geometry:import("../viewport/dimensionStyle").DimensionChainGeometry};
  dimensionPlane?:import("../viewport/cplane").CPlaneState;
  dimensionStyle?:import("../viewport/dimensionStyle").DimensionStyle;
  viewportPointFrame?: InteractiveViewportPointFrame;
  /** Frozen chart for native oriented Box; its ghost is a kernel preview, never a TS mesh. */
  exactBoxPlane?: import("../viewport/cplane").CPlaneState;
  /** SketchUp keeps its existing dimensionless Scale input after a reference. */
  scaleLengthMode?: "factor";
  /** SketchUp Pencil: each confirmed edge seeds the next pick. */
  sketchPencil?: boolean;
  /** Captured for a two-corner Rectangle on an explicitly set CPlane. */
  rectanglePlane?: import("../viewport/cplane").CPlaneState;
  /** Bare Rhino Rectangle may default at its captured workplane, not the catalog's world origin. */
  rhinoRectanglePlaneDefault?: true;
  /** Frozen work plane for center-first arc preview, snaps, and commit. */
  centerArcPlane?: import("../viewport/cplane").CPlaneState;
  /** SU-only: the confirmed rectangle births a face in this document/layer. */
  sketchRectangleFace?: { session: object; revision: number; layer: string };
  sketchCircleFace?: InteractiveSessionState["sketchRectangleFace"];
  /** Ephemeral, held only until this Polyline command ends. */
  facePlane?: import("../rhino/facePlane").FacePlane;
  chamferPick?: { first?: CurveData; values: { a:number; b:number; trim:boolean } };
  chamferCorner?: { lines: [CurveData, CurveData]; picks: [Vec3, Vec3]; values: { a: number; b: number; trim: boolean } };
  polarNormal?: [number,number,number];
  cellPostSelect?: boolean; // Started without a selection; Esc clears temporary picks.
  unitCell?: import('../rhino/unitCell').UnitCell;
  exactArray?: import('../app/exactArrayToolV2').ExactArrayGestureV2;
  filletPick?: { first?: CurveData };
  filletLines?: [CurveData, CurveData];
  /** Session-only adapter: the command owns points, the cage owns geometry. */
  componentTransform?: {
    preview: (delta: ComponentDelta) => TriMeshData[];
    finish: (delta: ComponentDelta) => void;
  };
  commandName: string;
  stepIndex: number;
  prompt: string;
  options: Record<string, string>;
  pickedPoints: [number, number, number][];
  pickConstraint: PickConstraint;
  canFinishWithEnter: boolean;
  selectedTargetIds: string[];
  sourceCurve?: CurveData | null;
}

export interface ModelingAids {
  gridSnap: boolean;
  gridSnapStep: number;
  ortho: boolean;
  planar: boolean;
  osnap: boolean;
  /** Keep acquisition on the object but land the picked point on the active CPlane. */
  osnapProject?: boolean;
  osnapFilters?: OsnapFilters;
  smartTrack: boolean;
  gumball: boolean;
  gumballMode: GumballMode;
  showGrid: boolean;
  recordHistory: boolean;
}

export interface GumballTransformDelta {
  mode: GumballMode;
  translate: [number, number, number];
  rotateDeg: [number, number, number];
  scale: [number, number, number];
  /** Row-major 3x3 R*diag(scale)*R^T (R = start orientation); replaces simple scale when present. */
  scaleMatrix?: number[];
  pivot: [number, number, number];
  copy?: boolean;
}

export interface CommandLogEntry {
  id: string;
  time: string;
  kind: "command" | "info" | "result" | "error";
  warnings?: readonly string[];
  text: string;
}
