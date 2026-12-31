// Pure declarative toolbar configuration for the Rhino ribbon and the
// 18-slot left sidebar flyouts. This module holds data and lookup tables
// only — no JSX and no React rendering state. Lucide icon components are
// referenced here as plain data (`LucideIcon` values) so that
// `components/RhinoToolbars.tsx` stays a thin renderer consuming them.

import {
  Activity,
  AlignJustify,
  ArrowUpDown,
  Axis3d,
  Ban,
  Bookmark,
  Box,
  Camera,
  Circle,
  CircleDot,
  Command,
  Compass,
  Cone,
  Copy,
  Cylinder,
  Dna,
  Donut,
  DraftingCompass,
  Eye,
  EyeOff,
  FlipHorizontal2,
  Globe,
  Hexagon,
  History,
  Info,
  Layers,
  LayoutDashboard,
  LayoutGrid,
  Link,
  Lock,
  Minimize2,
  Minus,
  Monitor,
  MousePointer2,
  Move,
  Orbit,
  Package,
  Pentagon,
  PenTool,
  Plus,
  RectangleHorizontal,
  RefreshCw,
  Rotate3d,
  Ruler,
  Scaling,
  Scan,
  Scissors,
  Shuffle,
  Sparkles,
  SquareDashed,
  Spline,
  Sun,
  Torus,
  Triangle,
  Wand2,
  Waypoints,
  Zap,
  ZoomIn,
} from "lucide-react";
import { cadTool, type CadGlyph } from "../components/CadIcon";
import type { LucideIcon } from "lucide-react";
import type { AppLanguage } from "../i18n/index";
import type { DisplayMode } from "../types/blueprint";

// Native Rhino 9 toolbar order, after merging the former V9 tab.
export const RIBBON_TABS = [
  { id: "Standard", icon: Command, en: "Standard", zh: "标准" },
  { id: "CPlane", icon: Axis3d, en: "CPlanes", zh: "工作平面" },
  { id: "SetView", icon: Orbit, en: "Set View", zh: "设置视图" },
  { id: "Display", icon: Eye, en: "Display", zh: "显示" },
  { id: "Selection", icon: MousePointer2, en: "Selection", zh: "选择" },
  { id: "ViewportLayout", icon: LayoutDashboard, en: "Viewport Layout", zh: "工作视窗配置" },
  { id: "Visibility", icon: EyeOff, en: "Visibility", zh: "可见性" },
  { id: "Transform", icon: Move, en: "Transform", zh: "变动" },
  { id: "Curve", icon: Spline, en: "Curve Tools", zh: "曲线工具" },
  { id: "Surface", icon: SquareDashed, en: "Surface Tools", zh: "曲面工具" },
  { id: "Solid", icon: Box, en: "Solid Tools", zh: "实体工具" },
  { id: "SubD", icon: Layers, en: "SubD Tools", zh: "细分工具" },
  { id: "Mesh", icon: LayoutGrid, en: "Mesh Tools", zh: "网格工具" },
  { id: "Render", icon: Camera, en: "Render Tools", zh: "渲染工具" },
  { id: "Drafting", icon: PenTool, en: "Drafting", zh: "出图" },
] as const;

export type RibbonTabId = (typeof RIBBON_TABS)[number]["id"];

export interface RibbonGroup {
  label: string;
  commands: string[];
}

export interface DisplayModeSpec {
  mode: DisplayMode;
  command: string;
  icon: LucideIcon;
}

// Authentic Rhino 8/9 left sidebar: 18 primary slots in a 2-column grid.
// Left-click runs the primary command; the corner triangle (◢), a right-click
// or a 300ms long-press opens the cascading flyout sub-toolbar beside it.
export interface SidebarSlot {
  id: string;
  primary: string;
  labelKey: string;
  fallback: string;
  icon: LucideIcon;
  subcommands: string[];
}

const cad = {
  Shaded: cadTool("shaded"),
  Wireframe: cadTool("wireframe"),
  Ghosted: cadTool("ghosted"),
  XRay: cadTool("xray"),
  Rendered: cadTool("rendered"),
  Arctic: cadTool("arctic"),
  Technical: cadTool("technical"),
  Pen: cadTool("pen"),
  Concept: cadTool("concept"),
  Artistic: cadTool("artistic"),
  Monochrome: cadTool("monochrome"),
  Rotate: cadTool("rotate"),
  Scale: cadTool("scale"),
  Undo: cadTool("undo"),
  Redo: cadTool("redo"),
  ZoomExtents: cadTool("zoomExtents"),
  Import: cadTool("importFile"),
  Export: cadTool("exportFile"),
  Split: cadTool("split"),
  ClippingDrawings: cadTool("clippingDrawing"),
  ExtractClippingSections: cadTool("clippingCurves"),
  ExtractClippingSlices: cadTool("clippingSlices"),
  Line: cadTool("line"),
  Polyline: cadTool("polyline"),
  Rectangle: cadTool("rectangle"),
  Arc: cadTool("arc"),
  Box: cadTool("box"),
  Plane: cadTool("plane"),
  SrfPt: cadTool("surfacePoints"),
  SrfPtGrid: cadTool("surfaceGrid"),
  PlanarSrf: cadTool("planarFace"),
  ExtrudeSrf: cadTool("extrudeFace"),
  PushPull: cadTool("pushPull"),
  Offset: cadTool("offsetCurve"),
  OffsetSrf: cadTool("offsetSurface"),
  Inset: cadTool("insetFace"),
  Cap: cadTool("cap"),
  ExtrudeCrv: cadTool("extrude"),
  Move: cadTool("move"),
  SelAll: cadTool("select"),
  ChangeLayer: cadTool("moveLayer"),
  LayerStateManager: cadTool("layerStates"),
  New: cadTool("newDoc"),
  Open: cadTool("openFolder"),
  Save: cadTool("saveDisk"),
  Grasshopper: cadTool("blueprintGh"),
  Build: cadTool("buildRun"),
  ImportCAD: cadTool("dxfImport"),
  ExportDXF: cadTool("dxfExport"),
  Hide: cadTool("hideEye"),
  Show: cadTool("showEye"),
  Lock: cadTool("lockPad"),
  Unlock: cadTool("unlockPad"),
  Options: cadTool("optionsGear"),
  Help: cadTool("helpBadge"),
  Circle: cadTool("circleTool"),
  Polygon: cadTool("polygonTool"),
  InterpCrv: cadTool("interpCurve"),
  Sphere: cadTool("sphereSolid"),
  Cylinder: cadTool("cylinderSolid"),
  Cone: cadTool("coneSolid"),
  Torus: cadTool("torusSolid"),
  Pipe: cadTool("pipeSolid"),
  Loft: cadTool("loftSrf"),
  Revolve: cadTool("revolveSrf"),
  SweepSrf: cadTool("sweepSrf"),
  Shell: cadTool("shellSolid"),
  BooleanUnion: cadTool("booleanUnion"),
  BooleanDifference: cadTool("booleanDiff"),
  BooleanIntersection: cadTool("booleanInter"),
  Fillet: cadTool("filletCrv"),
  Chamfer: cadTool("chamferCrv"),
  Trim: cadTool("trimTool"),
  Join: cadTool("joinTool"),
  Explode: cadTool("explodeTool"),
  Copy: cadTool("copyTool"),
  Mirror: cadTool("mirrorTool"),
  ArrayLinear: cadTool("arrayLinear"),
  ArrayPolar: cadTool("arrayPolar"),
  SubDBox: cadTool("subdBox"),
  SubDSphere: cadTool("subdSphere"),
  SubDCylinder: cadTool("subdCylinder"),
  SubDPlane: cadTool("subdPlane"),
  MeshGrid: cadTool("meshGrid"),
  Distance: cadTool("measureRuler"),
  Make2D: cadTool("make2dTool"),
  Sun: cadTool("sunTool"),
  Clouds: cadTool("cloudTool"),
  Wind: cadTool("windTool"),
  ViewCaptureToFile: cadTool("cameraRender"),
  PointsOn: cadTool("pointsOn"),
  PointsOff: cadTool("pointsOff"),
  CPlaneAxis: cadTool("cplaneAxis"),
  Delete: cadTool("deleteTrash"),
  Group: cadTool("groupTool"),
  Block: cadTool("blockTool"),
  Osnap: cadTool("osnapMagnet"),
};

/**
 * Every command on all 15 ribbon tabs resolves to a bespoke multi-tone
 * CadIcon glyph here, so no ribbon button ever falls back to a monochrome
 * Lucide line icon. Sidebar-only commands keep their existing routing.
 */
const RIBBON_COMMAND_GLYPHS: Record<string, CadGlyph> = {
  // Standard
  Box: "box", Cylinder: "cylinderSolid", Sphere: "sphereSolid", Cone: "coneSolid", Torus: "torusSolid", Plane: "plane",
  Line: "line", Polyline: "polyline", Circle: "circleTool", Arc: "arc", Rectangle: "rectangle", Polygon: "polygonTool",
  SelAll: "select", SelNone: "selNone", SelLast: "selLast", Invert: "selInvert",
  Undo: "undo", Redo: "redo", Delete: "deleteTrash", Join: "joinTool",
  What: "infoWhat", Distance: "measureRuler", BoundingBox: "bboxTool", Volume: "volumeTool", Area: "areaTool", Help: "helpBadge",
  Options: "optionsGear", ViewCaptureToFile: "cameraRender", Import: "importFile", ExportSTEP: "exportFile", TomoAI: "tomoAi",
  // CPlane
  CPlane: "cplaneAxis", NamedCPlane: "cplaneNamed", AutoAlignCPlane: "cplaneAxis",
  // SetView
  Top: "viewTop", Front: "viewFront", Right: "viewRight", Perspective: "viewPersp",
  NamedView: "namedViewTool", Turntable: "turntableTool", ZoomExtents: "zoomExtents", ZoomSelected: "zoomSelected",
  // Selection
  SelCrv: "selCrv", SelSrf: "selSrf", SelMesh: "selMesh", SelSubD: "selSubd", SelGroup: "selGroup", SelBlockInstance: "selBlock",
  // Viewport layout
  "4View": "fourView", Layout: "layoutSheet", Detail: "detailView",
  // Visibility
  Hide: "hideEye", Show: "showEye", ShowSelected: "showEye", Lock: "lockPad", Unlock: "unlockPad", Isolate: "isolateTool", Unisolate: "showEye",
  // Curve
  InterpCrv: "interpCurve", Helix: "helixCrv", Ellipse: "ellipseCrv", Spiral: "spiralCrv", Parabola: "parabolaCrv", Catenary: "catenaryCrv",
  BlendCrv: "blendCrv", Rebuild: "rebuildTool", Elmo: "elmoTool", InflateCrv: "inflateCrv", StretchCrv: "stretchCrv",
  Offset: "offsetCurve", Fillet: "filletCrv", Chamfer: "chamferCrv", Extend: "extendCrv", Divide: "divideCrv",
  Project: "projectCrv", Pull: "pullCrv", DupEdge: "dupEdge", DupBorder: "dupBorder",
  ExtrudeCrv: "extrude", Pipe: "pipeSolid", Revolve: "revolveSrf", Loft: "loftSrf",
  // Surface
  SrfPt: "surfacePoints", SrfPtGrid: "surfaceGrid", PlanarSrf: "planarFace", ExtrudeSrf: "extrudeFace",
  DevLoft: "loftSrf", Sweep1: "sweepSrf", Sweep2: "sweepSrf", NetworkSrf: "networkSrf", Patch: "patchSrf",
  MatchSrf: "matchSrf", FitSrf: "fitSrf", FlattenSrf: "flattenSrf", MergeSrf: "mergeSrf", SoftTransformSrf: "softTransform",
  OffsetSrf: "offsetSurface", FilletSrf: "filletSrf", BlendSrf: "blendSrf", UnrollSrf: "unrollSrf", CreateSolid: "createSolid", Cap: "cap",
  FilletEdge: "filletEdge", ChamferEdge: "chamferEdge", BlendEdge: "blendEdge", Shell: "shellSolid", GlobalEdgeContinuity: "edgeContinuity",
  // Solid
  Ellipsoid: "ellipsoidSolid", Pyramid: "pyramidSolid", Tube: "pipeSolid", PushPull: "pushPull", Inset: "insetFace",
  WireCut: "wireCut", MergeAllCoplanarFaces: "mergeCoplanar",
  BooleanUnion: "booleanUnion", BooleanDifference: "booleanDiff", BooleanIntersection: "booleanInter", BooleanSplit: "booleanSplit",
  // SubD
  SubDBox: "subdBox", SubDSphere: "subdSphere", SubDCylinder: "subdCylinder", SubDTorus: "subdTorus", SubDPlane: "subdPlane",
  SubDCone: "subdCone", NurbsSphere: "sphereSolid", NurbsTorus: "torusSolid",
  SubDExtrude: "subdExtrude", SubDInset: "subdInset", SubDBevel: "subdBevel", SubDReflect: "subdReflect", SubDTab: "subdTab",
  ToNURBS: "toNurbs", ToSubD: "subdBox", ToMesh: "meshGrid", PointsOn: "pointsOn", PointsOff: "pointsOff",
  FillSubD: "fillSubd", SubDCrease: "subdCrease", InsertEdge: "insertEdge", Knife: "knifeTool", Bridge: "bridgeTool",
  // Mesh
  MeshBox: "meshBox", MeshSphere: "meshSphere", MeshCylinder: "meshCylinder", MeshCone: "meshCone", MeshTorus: "meshTorus",
  MeshPlane: "meshPlane", MeshFromPoints: "meshFromPts", QuadRemesh: "meshGrid", ShrinkWrap: "shrinkWrap", ExtrudeMesh: "extrudeMesh",
  MeshRepair: "meshRepair", FillMeshHoles: "fillHoles", ReduceMesh: "reduceMesh", Weld: "weldTool", Unweld: "unweldTool", MergeFaces: "mergeFaces",
  ExportOBJ: "exportFile", ExportSTL: "exportFile", ExportPLY: "exportFile",
  // Transform
  Move: "move", Copy: "copyTool", Rotate: "rotate", Rotate3D: "rotate3dTool", Scale: "scale",
  Scale1D: "scale1dTool", Scale2D: "scale2dTool", ScaleNU: "scaleNuTool", Mirror: "mirrorTool",
  Orient: "orientTool", Align: "alignTool", Distribute: "distributeTool", SetPt: "setPtTool",
  Twist: "twistTool", Bend: "bendTool", Taper: "taperTool", Stretch: "stretchTool", FlowAlongSrf: "flowSrfTool",
  Array: "arrayGrid", ArrayLinear: "arrayLinear", ArrayPolar: "arrayPolar", ArrayCrv: "arrayCrvTool",
  Trim: "trimTool", Split: "split", Group: "groupTool", Ungroup: "groupTool", Block: "blockTool", Insert: "blockTool",
  // Drafting
  DimStyle:"optionsGear",DimContinue:"dimLinear", Dim: "dimLinear", DimAligned: "dimAligned", DimRotated: "dimLinear", DimAngle: "dimAngle", DimRadius: "dimRadius",
  DimDiameter: "dimDiameter", DimOrdinate: "dimLinear", DimCurveLength: "dimAligned",
  Leader: "leaderTool", Text: "textTool", Dot: "dotTool", Hatch: "hatchTool", HatchScale: "hatchTool",
  Centermark: "centermarkTool", RevCloud: "revCloud",
  Make2D: "make2dTool", Contour: "contourTool", Section: "sectionTool", Silhouette: "silhouetteTool",
  ClippingSections: "clippingSection", ClippingDrawings: "clippingDrawing",
  ExtractClippingSections: "clippingCurves", ExtractClippingSlices: "clippingSlices",
  LayoutProperties: "layoutSheet", PrintPreview: "printPreview", ClearAnnotations: "clearAnnot",
  // Render
  PointLight: "pointLight", Spotlight: "spotLight", DirectionalLight: "dirLight", LinearLight: "linearLight",
  RectangularLight: "rectLight", Lights: "pointLight", Sun: "sunTool", Clouds: "cloudTool", Wind: "windTool",
  SetMaterial: "setMaterial", ApplyBoxMapping: "uvMapping", ApplyPlanarMapping: "uvMapping",
  ApplyCylindricalMapping: "uvMapping", ApplySphericalMapping: "uvMapping", ApplySurfaceMapping: "uvMapping",
  ClearMapping: "uvMapping", BatchRenderNamedViews: "batchRender",
  // Display
  Shaded: "shaded", Wireframe: "wireframe", Ghosted: "ghosted", XRay: "xray", Rendered: "rendered",
  Arctic: "arctic", Technical: "technical", Pen: "pen", Concept: "concept", Artistic: "artistic", Monochrome: "monochrome",
  Grid: "gridToggle", Ortho: "orthoToggle", Osnap: "osnapMagnet", Gumball: "gumball",
  // Exact-only and newly surfaced ribbon entries
  Curve: "interpCurve", CloseCrv: "joinTool", FilletCorners: "filletCrv", EdgeSrf: "surfacePoints",
  Plane3Point: "plane", PlaneVertical: "plane", ExtrudeCrvSolid: "extrude",
  OffsetFace: "offsetSurface", MoveEdge: "move", CutOpening: "wireCut", OffsetSolid: "offsetSurface",
  NurbsCurve: "interpCurve", Offset2D: "offsetCurve", Trim2D: "trimTool", Fillet2D: "filletCrv",
  Chamfer2D: "chamferCrv", JoinCurves: "joinTool", FilletEdgeChain: "filletEdge", VariableFilletEdge: "filletEdge",
  ShellWithOpenings: "shellSolid", SplitHeightfieldByPlane: "split", DoorwayDifference: "booleanDiff",
  Make2DSVG: "make2dTool", Make2DDXF: "dxfExport", ExportNative3DM: "exportFile",
};
const ribbonCommandIcons: Record<string, LucideIcon> = Object.fromEntries(
  Object.entries(RIBBON_COMMAND_GLYPHS).map(([command, glyph]) => [command, cadTool(glyph)]),
);

/** Pure command-name → icon lookup used by ribbon buttons and flyout items. */
export function iconForCommand(name: string): LucideIcon {
  const ribbonIcon = ribbonCommandIcons[name];
  if (ribbonIcon) return ribbonIcon;
  switch (name) {
    case "New":
      return cad.New;
    case "Open":
      return cad.Open;
    case "Save":
      return cad.Save;
    case "Line":
      return cad.Line;
    case "Polyline":
      return cad.Polyline;
    case "Circle":
      return cad.Circle;
    case "Sphere":
      return cad.Sphere;
    case "Arc":
      return cad.Arc;
    case "Rectangle":
      return cad.Rectangle;
    case "Polygon":
      return cad.Polygon;
    case "Helix":
      return Dna;
    case "InterpCrv":
      return cad.InterpCrv;
    case "Box":
      return cad.Box;
    case "Cylinder":
      return cad.Cylinder;
    case "Cone":
      return cad.Cone;
    case "Torus":
      return cad.Torus;
    case "Plane":
    case "SrfPt":
    case "SrfPtGrid":
    case "PlanarSrf":
    case "ExtrudeSrf":
    case "PushPull":
    case "Offset":
    case "OffsetSrf":
    case "Inset":
    case "Cap":
      return cad[name];
    case "ExtrudeCrv":
      return cad.ExtrudeCrv;
    case "Revolve":
      return cad.Revolve;
    case "Loft":
      return cad.Loft;
    case "Pipe":
      return cad.Pipe;
    case "SubDBox":
    case "ToSubD":
      return cad.SubDBox;
    case "SubDSphere":
      return cad.SubDSphere;
    case "NurbsSphere":
      return cad.Sphere;
    case "SubDCylinder":
      return cad.SubDCylinder;
    case "SubDTorus":
      return Torus;
    case "NurbsTorus":
      return cad.Torus;
    case "SubDPlane":
      return cad.SubDPlane;
    case "SubDExtrude":
      return ArrowUpDown;
    case "SubDInset":
      return Minimize2;
    case "SubDBevel":
      return Pentagon;
    case "SubDReflect":
      return FlipHorizontal2;
    case "SubDTab":
      return Orbit;
    case "ToNURBS":
      return Spline;
    case "ToMesh":
      return cad.MeshGrid;
    case "PointsOn":
      return cad.PointsOn;
    case "PointsOff":
      return cad.PointsOff;
    case "Options":
      return cad.Options;
    case "ViewCaptureToFile":
      return cad.ViewCaptureToFile;
    case "Clouds":return cad.Clouds;
    case "Wind":return cad.Wind;
    case "Sun":
      return cad.Sun;
    case "Move":
      return cad.Move;
    case "Copy":
      return cad.Copy;
    case "Rotate":
      return cad.Rotate;
    case "Scale":
      return cad.Scale;
    case "Scale1D":
      return Scaling;
    case "Mirror":
      return cad.Mirror;
    case "Twist":
      return Rotate3d;
    case "ArrayLinear":
      return cad.ArrayLinear;
    case "ArrayPolar":
      return cad.ArrayPolar;
    case "Join":
      return cad.Join;
    case "Delete":
      return cad.Delete;
    case "Undo":
      return cad.Undo;
    case "Redo":
      return cad.Redo;
    case "BooleanUnion":
      return cad.BooleanUnion;
    case "BooleanDifference":
      return cad.BooleanDifference;
    case "BooleanIntersection":
      return cad.BooleanIntersection;
    case "ImportCAD":
      return cad.ImportCAD;
    case "Import":
      return cad.Import;
    case "ExportDXF":
      return cad.ExportDXF;
    case "ExportSTEP":
    case "ExportIGES":
    case "ExportOBJ":
    case "ExportSTL":
      return cad.Export;
    case "SelAll":
      return cad.SelAll;
    case "SelNone":
      return Ban;
    case "SelLast":
      return History;
    case "Invert":
      return Shuffle;
    case "Hide":
      return cad.Hide;
    case "Show":
      return cad.Show;
    case "Isolate":
      return Scan;
    case "Lock":
      return cad.Lock;
    case "Unlock":
      return cad.Unlock;
    case "What":
      return Info;
    case "Distance":
      return cad.Distance;
    case "BoundingBox":
      return SquareDashed;
    case "Volume":
      return Box;
    case "Area":
      return LayoutGrid;
    case "Help":
      return cad.Help;
    case "ZoomExtents":
      return cad.ZoomExtents;
    case "ZoomSelected":
      return ZoomIn;
    case "4View":
      return LayoutDashboard;
    case "Top":
    case "Front":
    case "Right":
      return Monitor;
    case "Perspective":
      return Orbit;
    case "Shaded":
      return cad.Shaded;
    case "Wireframe":
      return cad.Wireframe;
    case "Ghosted":
      return cad.Ghosted;
    case "XRay":
      return cad.XRay;
    case "Rendered":
      return cad.Rendered;
    case "Arctic":
      return cad.Arctic;
    case "Technical":
      return cad.Technical;
    case "Pen":
      return cad.Pen;
    case "Grid":
      return LayoutGrid;
    case "Ortho":
      return Plus;
    case "Osnap":
      return cad.Osnap;
    case "Gumball":
      return Axis3d;
    case "Build":
      return cad.Build;
    case "Grasshopper":
      return cad.Grasshopper;
    case "Point":
      return CircleDot;
    case "CircleDiameter":
      return cad.Circle;
    case "Points":
      return Waypoints;
    case "SelCrv":
      return PenTool;
    case "SelSrf":
      return SquareDashed;
    case "SelPolysrf":
      return Box;
    case "Circle3Pt":
      return cad.Circle;
    case "RectCenter":
      return RectangleHorizontal;
    case "Explode":
      return cad.Explode;
    // Rhino 9 / AI & Lab
    case "TomoAI":
      return Sparkles;
    case "Artistic":
      return cad.Artistic;
    case "Monochrome":
      return cad.Monochrome;
    case "Concept":
      return cad.Concept;
    case "Turntable":
      return Orbit;
    case "NamedView":
      return Bookmark;
    case "BatchRenderNamedViews":
      return Camera;
    case "Elmo":
      return Wand2;
    case "QuadRemesh":
      return cad.MeshGrid;
    case "ShrinkWrap":
      return Package;
    case "AutoAlignCPlane":
    case "AutoCPlane":
      return cad.CPlaneAxis;
    case "GlobalEdgeContinuity":
      return Link;
    case "Zebra":
      return AlignJustify;
    case "EMap":
      return Globe;
    case "DraftAngle":
      return Triangle;
    case "CurvatureGraph":
      return Activity;
    case "Make2D":
      return cad.Make2D;
    // Research Lab quick buttons
    case "SolarCourtyard":
      return Sun;
    case "TowerCorePlan":
      return Box;
    case "FunicularVault":
      return Spline;
    case "ConcertHall":
      return Activity;
    case "TodMasterplan":
      return LayoutGrid;
    case "KineticOrigamiFacade":
      return FlipHorizontal2;
    case "TransitConcourse":
      return Waypoints;
    // Core geometry
    case "Ellipse":
      return Circle;
    case "Ellipsoid":
      return Circle;
    case "Spiral":
      return Dna;
    case "Catenary":
    case "Parabola":
    case "Hyperbola":
    case "Conic":
      return Spline;
    case "Rebuild":
      return RefreshCw;
    case "Sweep1":
    case "Sweep2":
      return cad.SweepSrf;
    case "NetworkSrf":
    case "Patch":
      return SquareDashed;
    case "UnrollSrf":
      return Layers;
    case "Shell":
      return cad.Shell;
    case "WireCut":
      return Scissors;
    case "Tube":
      return cad.Pipe;
    case "Pyramid":
    case "TruncatedPyramid":
    case "Paraboloid":
      return Cone;
    case "Align":
    case "Stretch":
      return Move;
    case "Distribute":
      return LayoutGrid;
    case "SetPt":
      return CircleDot;
    case "Bend":
      return Rotate3d;
    case "Taper":
      return Triangle;
    case "FlowAlongSrf":
      return Spline;
    case "Group":
    case "Ungroup":
      return cad.Group;
    case "Block":
    case "Insert":
      return cad.Block;
    case "Fillet":
      return cad.Fillet;
    case "Chamfer":
      return cad.Chamfer;
    case "Trim":
      return cad.Trim;
    case "Split":
      return cad.Split;
    // Sidebar flyout extras
    case "Lasso":
      return MousePointer2;
    case "Divide":
      return LayoutGrid;
    case "ClosestPt":
    case "MarkFoci":
      return CircleDot;
    case "CrvStart":
    case "CrvEnd":
      return Waypoints;
    case "AreaCentroid":
    case "VolumeCentroid":
      return CircleDot;
    case "Lines":
      return Minus;
    case "PolylineOnMesh":
      return Waypoints;
    case "InsertLineIntoCrv":
    case "ContinueCurve":
    case "ContinueInterpCrv":
      return Minus;
    case "SubCrv":
      return Spline;
    case "Connect":
      return Link;
    case "Fair":
      return Wand2;
    case "SimplifyCrv":
    case "CrvSeam":
      return Spline;
    case "DupFaceBorder":
    case "ExtractWireframe":
      return Layers;
    case "CreateSolid":
      return Box;
    case "MergeAllCoplanarFaces":
    case "MergeFaces":
      return Layers;
    case "CutOpening":
    case "RoundHole":
    case "MakeHole":
      return CircleDot;
    case "MultiPipe":
      return Donut;
    case "Bridge":
      return Link;
    case "InsertEdge":
      return Plus;
    case "Knife":
    case "SlicePlane":
    case "CutPlane":
      return Scissors;
    case "ClippingDrawings":
    case "ExtractClippingSections":
    case "ExtractClippingSlices":
      return cad[name];
    case "ClippingPlane":
      return Scissors;
    case "JoinCopy":
      return cad.Join;
    case "AddToGroup":
    case "RemoveFromGroup":
      return Layers;
    case "ExplodeBlock":
    case "BlockEdit":
      return Package;
    case "BoxEdit":
      return Box;
    case "Maelstrom":
      return RefreshCw;
    case "SoftMove":
    case "SoftEditCrv":
    case "SoftEditSrf":
      return Spline;
    case "CageEdit":
      return Box;
    case "Symmetry":
      return FlipHorizontal2;
    case "ShowSelected":
    case "Unisolate":
      return cad.Show;
    case "HideSwap":
      return cad.Hide;
    case "UnlockSelected":
      return cad.Unlock;
    case "LockSwap":
      return cad.Lock;
    case "LayerStateManager":
      return cad.LayerStateManager;
    case "ChangeLayer":
      return cad.ChangeLayer;
    case "ZoomTarget":
      return ZoomIn;
    case "Radius":
    case "Diameter":
      return CircleDot;
    case "GCon":
      return Link;
    case "ShowEdges":
      return SquareDashed;
  }

  // Category-aware fallbacks: every toolbar button stays on a meaningful
  // icon, so no command ever falls back to the generic Command glyph.
  if (name.startsWith("Sel")) return MousePointer2;
  if (name.startsWith("Dim")) return Ruler;
  if (name.startsWith("Array")) return LayoutGrid;
  if (name.startsWith("Scale")) return Scaling;
  if (name.startsWith("Extrude")) return ArrowUpDown;
  if (name.startsWith("Boolean") || name.startsWith("MeshBoolean") || name.startsWith("Planar")) return Plus;
  if (name.startsWith("Apply")) return Layers;
  if (name.startsWith("SubD")) return Box;
  if (name.startsWith("Mesh")) return LayoutGrid;
  if (name.startsWith("Clipping") || name.startsWith("ExtractClipping")) return Scissors;
  if (name.includes("Light")) return Sun;
  if (name.startsWith("Orient")) return Compass;
  if (name.startsWith("Fillet") || name.startsWith("Blend")) return Spline;
  if (name.startsWith("Chamfer")) return Hexagon;
  if (name.startsWith("Offset")) return Copy;
  if (name.startsWith("Dup") || name.startsWith("Extract")) return Layers;
  if (name.startsWith("Hide") || name.startsWith("Show") || name.startsWith("Isolate") || name.startsWith("Unisolate")) return Eye;
  if (name.startsWith("Lock") || name.startsWith("Unlock")) return Lock;
  if (name.startsWith("Block") || name.includes("Block")) return Package;
  if (name.includes("Group")) return Layers;
  if (name.startsWith("Point")) return CircleDot;
  if (name.endsWith("Centroid")) return CircleDot;
  if (name.startsWith("Crv")) return Spline;
  if (name.includes("Crv") || name.includes("Curve")) return Spline;
  if (name.startsWith("Continue")) return Minus;
  if (name.includes("Line")) return Minus;
  if (name.startsWith("Poly")) return Waypoints;
  if (name.startsWith("Arc")) return DraftingCompass;
  if (name.startsWith("Circle")) return Circle;
  if (name.startsWith("Zoom")) return ZoomIn;
  if (name.startsWith("To")) return RefreshCw;
  if (name.startsWith("Soft")) return Spline;
  if (name.includes("Srf") || name.endsWith("Surfaces")) return SquareDashed;
  if (name.endsWith("Pyramid") || name === "Paraboloid") return Cone;
  return SquareDashed;
}

// Crisp, non-ambiguous short labels for ribbon buttons and sidebar flyouts.
const SHORT_LABELS_EN: Record<string, string> = {
  DimStyle:"Dim style",DimContinue:"Dim chain",
  TomoAI: "AI",
  Concept: "Concept",
  BatchRenderNamedViews: "Batch",
  Turntable: "Turntable",
  NamedView: "Views",
  Elmo: "Elmo",
  InflateCrv: "Inflate",
  StretchCrv: "Stretch",
  FillSubD: "FillSubD",
  SoftTransformSrf: "SoftMove",
  QuadRemesh: "QuadMesh",
  ShrinkWrap: "Wrap",
  GlobalEdgeContinuity: "EdgeGCon",
  AutoCPlane: "AutoCP",
  ClippingSections: "ClipSec",
  ClippingDrawings: "Clip2D",
  ExtractClippingSections: "ExtSec",
  ExtractClippingSlices: "ExtSlice",
  // Exact-only ribbon entries
  Curve: "Curve",
  Plane3Point: "Plane3Pt",
  PlaneVertical: "PlaneVert",
  ExtrudeCrvSolid: "ExtrSolid",
  OffsetSolid: "OffSolid",
};

const SHORT_LABELS_ZH: Record<string, string> = {
  DimStyle:"\u6807\u6ce8\u8bbe\u7f6e",DimContinue:"\u8fde\u7eed\u6807\u6ce8",
  Clouds:"云",Wind:"风",
  // AI & Lab
  TomoAI: "AI助手",
  Concept: "概念模式",
  BatchRenderNamedViews: "批量渲染",
  Turntable: "转盘",
  NamedView: "命名视图",
  Elmo: "曲线重建",
  InflateCrv: "曲线膨胀",
  StretchCrv: "曲线拉伸",
  FillSubD: "SubD补洞",
  SoftTransformSrf: "曲面软变",
  QuadRemesh: "四边重构",
  ShrinkWrap: "网格裹覆",
  GlobalEdgeContinuity: "边缘连续",
  AutoCPlane: "自动平面",
  ClippingSections: "剖切面",
  ClippingDrawings: "剖切图",
  ExtractClippingSections: "提剖面",
  ExtractClippingSlices: "提切片",
  // Research Lab
  SolarCourtyard: "微气候",
  TowerCorePlan: "规范核",
  FunicularVault: "推力拱",
  ConcertHall: "音乐厅",
  TodMasterplan: "15分城",
  KineticOrigamiFacade: "折纸幕",
  TransitConcourse: "人流站",
  // Primitives
  Box: "方体",
  Cylinder: "圆柱",
  Sphere: "球体",
  Cone: "圆锥",
  Torus: "圆环",
  Plane: "平面",
  Ellipsoid: "椭球",
  Pyramid: "棱锥",
  TCone: "圆台",
  Tube: "圆管",
  Pipe: "圆管扫掠",
  Slab: "厚板",
  Boss: "凸台",
  Rib: "加强筋",
  // Lines
  Line: "直线",
  Lines: "连续线",
  Polyline: "多段线",
  LineThroughPt: "拟合线",
  Catenary: "悬链线",
  ContinueCurve: "续画线",
  SubCrv: "子曲线",
  // Curves
  InterpCrv: "插值线",
  CurveThroughPt: "过点线",
  HandleCurve: "贝塞尔",
  Conic: "圆锥线",
  Parabola: "抛物线",
  Hyperbola: "双曲线",
  Helix: "螺旋线",
  Spiral: "涡线",
  TweenCurves: "过渡线",
  BlendCrv: "混接",
  Rebuild: "重建",
  Fair: "光顺",
  FitCrv: "拟合",
  // Circles & arcs
  Circle: "圆",
  Circle3Pt: "三点圆",
  CircleDiameter: "直径圆",
  Ellipse: "椭圆",
  Arc: "圆弧",
  ArcBlend: "弧混接",
  Rectangle: "矩形",
  RectCenter: "中心矩",
  Polygon: "多边形",
  // Curve editing
  Offset: "偏移",
  Fillet: "圆角",
  Chamfer: "斜角",
  FilletCorners: "全圆角",
  Extend: "延伸",
  Divide: "等分",
  CloseCrv: "闭合",
  Project: "投影",
  Pull: "拉回",
  DupEdge: "复制边",
  DupBorder: "复制框",
  ExtractIsoCurve: "等参线",
  // Surfaces
  SrfPt: "点成面",
  EdgeSrf: "边成面",
  SrfPtGrid: "点阵成面",
  PlanarSrf: "轮廓成面",
  PushPull: "推拉",
  Inset: "面内缩",
  Loft: "放样",
  Sweep1: "单轨",
  Sweep2: "双轨",
  NetworkSrf: "网面",
  Patch: "嵌面",
  Revolve: "旋转面",
  ExtrudeCrv: "曲线挤出",
  ExtrudeSrf: "面挤出",
  OffsetSrf: "偏移面",
  FilletSrf: "面圆角",
  BlendSrf: "混接面",
  MatchSrf: "衔接面",
  MergeSrf: "合并面",
  UnrollSrf: "展开面",
  Cap: "加盖",
  Shell: "抽壳",
  FilletEdge: "边圆角",
  ChamferEdge: "边斜角",
  BlendEdge: "边混接",
  // Booleans
  BooleanUnion: "并集",
  BooleanDifference: "差集",
  BooleanIntersection: "交集",
  BooleanSplit: "布尔切",
  Boolean2Objects: "双体布尔",
  CurveBoolean: "曲线布尔",
  WireCut: "线切割",
  // Transforms
  Move: "移动",
  Copy: "复制",
  Rotate: "旋转",
  Rotate3D: "3D旋转",
  Scale: "缩放",
  Scale1D: "单轴缩",
  Scale2D: "二维缩",
  ScaleNU: "非均缩",
  Mirror: "镜像",
  Orient: "定位",
  Orient3Pt: "三点定",
  Align: "对齐",
  Distribute: "分布",
  SetPt: "设坐标",
  Twist: "扭转",
  Bend: "弯曲",
  Taper: "锥化",
  Stretch: "拉伸",
  Shear: "倾斜",
  Flow: "流动",
  FlowAlongSrf: "沿面流",
  CageEdit: "变形框",
  // Arrays
  Array: "阵列",
  ArrayLinear: "线性阵",
  ArrayPolar: "环形阵",
  ArrayCrv: "曲线阵",
  ArraySrf: "曲面阵",
  // Edit
  Join: "组合",
  Explode: "炸开",
  Trim: "修剪",
  Split: "分割",
  Group: "编组",
  Ungroup: "解组",
  Block: "成块",
  Insert: "插块",
  BlockManager: "块管理",
  Undo: "撤销",
  Redo: "重做",
  Delete: "删除",
  // Select
  SelAll: "全选",
  SelNone: "取消",
  SelLast: "选上次",
  Invert: "反选",
  SelWindow: "窗选",
  Lasso: "套索",
  SelCrv: "选曲线",
  SelSrf: "选曲面",
  SelPolysrf: "选实体",
  SelMesh: "选网格",
  SelSubD: "选细分",
  SelGroup: "选编组",
  SelBlockInstance: "选图块",
  // Visibility
  Hide: "隐藏",
  Show: "显示",
  Isolate: "孤立",
  Lock: "锁定",
  Unlock: "解锁",
  // Analyze & file
  What: "详情",
  Distance: "距离",
  Length: "长度",
  Angle: "角度",
  Area: "面积",
  Volume: "体积",
  BoundingBox: "包围盒",
  Make2D: "转2D",
  ViewCaptureToFile: "截图",
  Options: "选项",
  Import: "导入",
  ExportSTEP: "导STEP",
  Help: "帮助",
  // Exact-only ribbon entries
  Curve: "控制点线",
  Plane3Point: "三点面",
  PlaneVertical: "垂直面",
  ExtrudeCrvSolid: "实体挤出",
  OffsetSolid: "偏移体",
};

/**
 * Short button label for a Rhino command, localized for the given UI language.
 * Falls back to the command name (trimmed to 9 characters when long).
 */
export function shortLabelForCommand(name: string, lang: AppLanguage = "en"): string {
  const localized = lang === "zh-CN" ? SHORT_LABELS_ZH[name] : SHORT_LABELS_EN[name];
  if (localized) return localized;
  return name.length > 10 ? name.slice(0, 9) : name;
}

// Every command referenced here MUST resolve in RHINO_COMMANDS
// (RHINO_COMMAND_CATALOG in commands.ts) — enforced by toolbarParity.test.ts.
export const RIBBON_GROUPS: Record<RibbonTabId, RibbonGroup[]> = {
  Standard: [
    { label: "Create", commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"] },
    { label: "Curve", commands: ["Line", "Polyline", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "Select", commands: ["SelAll", "SelNone", "SelLast", "Invert"] },
    { label: "Edit", commands: ["Undo", "Redo", "Delete", "Join"] },
    { label: "Analyze", commands: ["What", "Distance", "BoundingBox", "Volume", "Area", "Help"] },
    { label: "File & Options", commands: ["Options", "ViewCaptureToFile", "Import", "ExportSTEP", "TomoAI"] },
  ],
  CPlane: [
    { label: "Construction Plane", commands: ["CPlane", "NamedCPlane", "AutoAlignCPlane"] },
  ],
  SetView: [
    { label: "View", commands: ["Top", "Front", "Right", "Perspective", "NamedView", "Turntable", "ZoomExtents", "ZoomSelected"] },
  ],
  Selection: [
    { label: "Select", commands: ["SelAll", "SelNone", "SelLast", "Invert", "SelCrv", "SelSrf", "SelMesh", "SelSubD", "SelGroup", "SelBlockInstance"] },
  ],
  ViewportLayout: [
    { label: "Viewport Layout", commands: ["4View", "Perspective", "Layout", "Detail"] },
  ],
  Visibility: [
    { label: "Visibility", commands: ["Hide", "Show", "ShowSelected", "Lock", "Unlock", "Isolate", "Unisolate"] },
  ],
  Curve: [
    { label: "Draw", commands: ["Line", "Polyline", "InterpCrv", "Curve", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "More", commands: ["Helix", "Ellipse", "Spiral", "Parabola", "Catenary", "BlendCrv", "Rebuild", "Elmo", "InflateCrv", "StretchCrv"] },
    { label: "Curve Edit", commands: ["Offset", "Fillet", "Chamfer", "Extend", "Divide", "CloseCrv", "FilletCorners", "Project", "Pull", "DupEdge", "DupBorder"] },
    { label: "Solid From Curve", commands: ["ExtrudeCrv", "Pipe", "Revolve", "Loft"] },
  ],
  Surface: [
    { label: "Create", commands: ["Plane", "SrfPt", "SrfPtGrid", "PlanarSrf", "EdgeSrf", "ExtrudeSrf"] },
    { label: "Build", commands: ["Loft", "ExtrudeCrv", "Revolve", "Pipe", "DevLoft", "Sweep1", "Sweep2", "NetworkSrf", "Patch"] },
    { label: "Edit Surface", commands: ["MatchSrf", "FitSrf", "FlattenSrf", "MergeSrf", "SoftTransformSrf", "OffsetSrf", "FilletSrf", "BlendSrf", "UnrollSrf", "CreateSolid", "Split", "Cap"] },
    { label: "Edge", commands: ["FilletEdge", "ChamferEdge", "BlendEdge", "Shell", "GlobalEdgeContinuity"] },
  ],
  Solid: [
    { label: "Primitives", commands: ["Box", "Cylinder", "Sphere", "Ellipsoid", "Cone", "Torus", "Pyramid", "Tube", "Plane"] },
    { label: "Build", commands: ["ExtrudeCrv", "Revolve", "Loft", "Pipe"] },
    { label: "Sub-Object", commands: ["PushPull", "Inset", "FilletEdge", "ChamferEdge", "Shell", "WireCut", "MergeAllCoplanarFaces"] },
    { label: "Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection", "BooleanSplit"] },
  ],
  SubD: [
    { label: "Create", commands: ["SubDBox", "SubDSphere", "SubDCylinder", "SubDTorus", "SubDPlane", "SubDCone", "NurbsSphere", "NurbsTorus"] },
    { label: "Edit", commands: ["SubDExtrude", "SubDInset", "SubDBevel", "SubDReflect", "SubDTab"] },
    { label: "Convert", commands: ["ToNURBS", "ToSubD", "ToMesh", "PointsOn", "PointsOff"] },
    { label: "Topology", commands: ["FillSubD", "SubDCrease", "InsertEdge", "Knife", "Bridge"] },
  ],
  Mesh: [
    { label: "Create Mesh", commands: ["MeshBox", "MeshSphere", "MeshCylinder", "MeshCone", "MeshTorus", "MeshPlane", "MeshFromPoints"] },
    { label: "Convert", commands: ["ToMesh", "QuadRemesh", "ShrinkWrap", "ExtrudeMesh"] },
    { label: "Repair", commands: ["MeshRepair", "FillMeshHoles", "ReduceMesh", "Weld", "Unweld", "MergeFaces"] },
    { label: "Export", commands: ["ExportOBJ", "ExportSTL", "ExportPLY"] },
  ],
  Transform: [
    { label: "Transform", commands: ["Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "ScaleNU", "Mirror", "Orient", "Align", "Distribute", "SetPt", "Twist", "Bend", "Taper", "Stretch", "FlowAlongSrf"] },
    { label: "Array", commands: ["Array", "ArrayLinear", "ArrayPolar", "ArrayCrv"] },
    { label: "Edit", commands: ["Join", "Trim", "Split", "Group", "Ungroup", "Block", "Insert", "Delete", "Undo", "Redo"] },
  ],
  Drafting: [
    { label: "Dimension", commands: ["DimStyle","DimContinue","Dim", "DimAligned", "DimRotated", "DimAngle", "DimRadius", "DimDiameter", "DimOrdinate", "DimCurveLength"] },
    { label: "Annotate", commands: ["Leader", "Text", "Dot", "Hatch", "HatchScale", "Centermark", "RevCloud"] },
    { label: "Drawing", commands: ["Make2D", "Contour", "Section", "Silhouette", "ClippingSections", "ClippingDrawings", "ExtractClippingSections", "ExtractClippingSlices"] },
    { label: "Layout", commands: ["Layout", "Detail", "LayoutProperties", "PrintPreview", "ClearAnnotations"] },
  ],
  Render: [
    { label: "Lights", commands: ["PointLight", "Spotlight", "DirectionalLight", "LinearLight", "RectangularLight", "Lights", "Sun", "Clouds", "Wind"] },
    { label: "Material & Mapping", commands: ["SetMaterial", "ApplyBoxMapping", "ApplyPlanarMapping", "ApplyCylindricalMapping", "ApplySphericalMapping", "ApplySurfaceMapping", "ClearMapping"] },
    { label: "Capture", commands: ["BatchRenderNamedViews", "ViewCaptureToFile"] },
  ],
  Display: [
    { label: "Display Mode", commands: ["Shaded", "Wireframe", "Ghosted", "XRay", "Rendered", "Arctic", "Technical", "Pen", "Concept", "Artistic", "Monochrome"] },
    { label: "Render & Capture", commands: ["Sun", "Clouds", "Wind", "ViewCaptureToFile", "Options"] },
    { label: "Aids", commands: ["Grid", "Ortho", "Osnap", "Gumball"] },
  ],

};

export const DISPLAY_MODES: DisplayModeSpec[] = [
  { mode: "shaded", command: "Shaded", icon: cad.Shaded },
  { mode: "wireframe", command: "Wireframe", icon: cad.Wireframe },
  { mode: "ghosted", command: "Ghosted", icon: cad.Ghosted },
  { mode: "xray", command: "XRay", icon: cad.XRay },
  { mode: "rendered", command: "Rendered", icon: cad.Rendered },
  { mode: "arctic", command: "Arctic", icon: cad.Arctic },
  { mode: "technical", command: "Technical", icon: cad.Technical },
  { mode: "pen", command: "Pen", icon: cad.Pen },
  { mode: "concept", command: "Concept", icon: cad.Concept },
  { mode: "artistic", command: "Artistic", icon: cad.Artistic },
  { mode: "monochrome", command: "Monochrome", icon: cad.Monochrome },
];

export const SIDEBAR_SLOTS: SidebarSlot[] = [
  { id: "select", primary: "SelAll", labelKey: "sidebar.select", fallback: "Select", icon: cad.SelAll, subcommands: ["SelAll", "SelNone", "SelLast", "SelPrev", "Invert", "SelWindow", "Lasso", "SelPt", "SelCrv", "SelLine", "SelPolyline", "SelOpenCrv", "SelClosedCrv", "SelSrf", "SelPolysrf", "SelOpenPolysrf", "SelClosedPolysrf", "SelMesh", "SelSubD", "SelGroup", "SelBlockInstance", "SelLayer", "SelColor", "SelDup", "SelBadObjects"] },
  { id: "point", primary: "Point", labelKey: "sidebar.point", fallback: "Point", icon: Waypoints, subcommands: ["Point", "Points", "PointGrid", "PointCloud", "Divide", "ClosestPt", "ExtractPt", "PointsOn", "PointsOff", "CrvStart", "CrvEnd", "AreaCentroid", "VolumeCentroid", "BoundingBox"] },
  { id: "line", primary: "Line", labelKey: "sidebar.line", fallback: "Line", icon: cad.Line, subcommands: ["Line", "Lines", "Polyline", "PolylineOnMesh", "LineThroughPt", "InsertLineIntoCrv", "ContinueCurve", "ContinueInterpCrv", "Catenary", "SubCrv"] },
  { id: "curve", primary: "InterpCrv", labelKey: "sidebar.curve", fallback: "Curve", icon: Spline, subcommands: ["InterpCrv", "CurveThroughPt", "CurveThroughPolyline", "HandleCurve", "InterpcrvOnSrf", "Conic", "Parabola", "Parabola3Pt", "Hyperbola", "Helix", "Spiral", "TweenCurves", "BlendCrv", "Connect", "Fair", "FitCrv", "Rebuild", "SimplifyCrv", "Elmo", "InflateCrv", "StretchCrv", "Offset", "Fillet", "Chamfer", "FilletCorners", "Extend", "CloseCrv", "CrvSeam", "Project", "Pull", "DupEdge", "DupBorder", "DupFaceBorder", "ExtractIsoCurve", "ExtractWireframe"] },
  { id: "circle", primary: "Circle", labelKey: "sidebar.circle", fallback: "Circle", icon: Circle, subcommands: ["Circle", "CircleDiameter", "Circle3Pt", "Ellipse", "MarkFoci"] },
  { id: "arc", primary: "Arc", labelKey: "sidebar.arc", fallback: "Arc", icon: cad.Arc, subcommands: ["Arc", "ArcBlend", "Connect", "Fillet", "Chamfer"] },
  { id: "rectangle", primary: "Rectangle", labelKey: "sidebar.rectangle", fallback: "Rectangle", icon: cad.Rectangle, subcommands: ["Rectangle", "RectCenter", "FilletCorners", "Offset"] },
  { id: "polygon", primary: "Polygon", labelKey: "sidebar.polygon", fallback: "Polygon", icon: Pentagon, subcommands: ["Polygon", "Offset", "FilletCorners", "CloseCrv"] },
  { id: "surface", primary: "Plane", labelKey: "sidebar.surface", fallback: "Surface", icon: Layers, subcommands: ["Plane", "SrfPt", "SrfPtGrid", "SrfControlPtGrid", "EdgeSrf", "PlanarSrf", "Loft", "DevLoft", "Sweep1", "Sweep2", "NetworkSrf", "Patch", "Revolve", "RailRevolve", "ExtrudeCrv", "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "ExtrudeCrvAlongCrv", "Drape", "Ribbon", "OffsetSrf", "FilletSrf", "ChamferSrf", "BlendSrf", "MatchSrf", "MergeSrf", "FitSrf", "FlattenSrf", "ExtendSrf", "UnrollSrf", "Untrim", "ShrinkTrimmedSrf", "TweenSurfaces", "Cap"] },
  { id: "solid", primary: "Box", labelKey: "sidebar.solid", fallback: "Solid", icon: cad.Box, subcommands: ["Box", "Cylinder", "Sphere", "Ellipsoid", "Cone", "TCone", "Pyramid", "TruncatedPyramid", "Paraboloid", "Torus", "Tube", "Pipe", "ExtrudeSrf", "Slab", "Boss", "Rib", "CreateSolid", "PushPull", "Inset", "FilletEdge", "ChamferEdge", "BlendEdge", "Shell", "WireCut", "Cap", "MergeAllCoplanarFaces", "RoundHole", "MakeHole", "SubDBox", "SubDSphere", "SubDCylinder", "SubDTorus", "SubDPlane", "SubDCone", "SubDLoft", "SubDSweep1", "MultiPipe", "SubDExtrude", "SubDInset", "SubDBevel", "SubDReflect", "SubDCrease", "FillSubD", "Bridge", "InsertEdge", "Knife", "ToSubD", "ToNURBS", "ToMesh", "QuadRemesh", "ShrinkWrap"] },
  { id: "boolean", primary: "BooleanUnion", labelKey: "sidebar.boolean", fallback: "Boolean", icon: Plus, subcommands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection", "BooleanSplit", "Boolean2Objects", "CurveBoolean", "PlanarUnion", "PlanarDifference", "PlanarIntersection", "MeshBooleanUnion", "MeshBooleanDifference", "MeshBooleanIntersection", "MeshBooleanSplit", "SlicePlane", "CutPlane", "WireCut"] },
  { id: "editJoin", primary: "Join", labelKey: "sidebar.editJoin", fallback: "Edit/Join", icon: Link, subcommands: ["Join", "JoinCopy", "Explode", "Trim", "Split", "Group", "Ungroup", "AddToGroup", "RemoveFromGroup", "Block", "Insert", "BlockManager", "ExplodeBlock", "BlockEdit", "Offset", "Fillet", "Chamfer", "Extend", "Delete"] },
  { id: "move", primary: "Move", labelKey: "sidebar.move", fallback: "Move", icon: cad.Move, subcommands: ["Move", "Copy", "Orient", "Orient3Pt", "OrientOnSrf", "OrientOncrv", "OrientCrvToEdge", "Align", "Distribute", "SetPt", "ProjectToCPlane", "RemapCPlane", "BoxEdit"] },
  { id: "rotate", primary: "Rotate", labelKey: "sidebar.rotate", fallback: "Rotate", icon: cad.Rotate, subcommands: ["Rotate", "Rotate3D", "Twist", "Bend", "Taper", "Stretch", "Shear", "Flow", "FlowAlongSrf", "Maelstrom", "SoftMove", "SoftEditCrv", "SoftEditSrf", "SoftTransformSrf", "CageEdit"] },
  { id: "scale", primary: "Scale", labelKey: "sidebar.scale", fallback: "Scale", icon: cad.Scale, subcommands: ["Scale", "Scale1D", "Scale2D", "ScaleNU", "ScaleByPlane", "ScalePositions", "ScaleEach"] },
  { id: "mirrorArray", primary: "Mirror", labelKey: "sidebar.mirrorArray", fallback: "Mirror/Array", icon: FlipHorizontal2, subcommands: ["Mirror", "Symmetry", "Array", "ArrayLinear", "ArrayPolar", "ArrayCrv", "ArraySrf", "ArrayCrvOnSrf", "ArrayHole", "ArrayHolePolar"] },
  { id: "visibility", primary: "Hide", labelKey: "sidebar.visibility", fallback: "Visibility", icon: Eye, subcommands: ["Hide", "Show", "ShowSelected", "Isolate", "Unisolate", "HideSwap", "Lock", "Unlock", "UnlockSelected", "LockSwap", "LayerStateManager", "ChangeLayer"] },
  { id: "viewAnalyze", primary: "ZoomExtents", labelKey: "sidebar.viewAnalyze", fallback: "View/Analyze", icon: cad.ZoomExtents, subcommands: ["ZoomExtents", "ZoomSelected", "ZoomTarget", "4View", "NamedView", "Turntable", "ClippingPlane", "ClippingSections", "ClippingDrawings", "Make2D", "Distance", "Length", "Angle", "Area", "Volume", "Radius", "Diameter", "What", "Zebra", "EMap", "DraftAngle", "CurvatureGraph", "GCon", "GlobalEdgeContinuity", "ShowEdges", "ViewCaptureToFile"] },
];
