// Pure declarative toolbar configuration for the Rhino ribbon and the
// 18-slot left sidebar flyouts. This module holds data and lookup tables
// only — no JSX and no React rendering state. Lucide icon components are
// referenced here as plain data (`LucideIcon` values) so that
// `components/RhinoToolbars.tsx` stays a thin renderer consuming them.

import {
  ArrowUpDown,
  Axis3d,
  Ban,
  Box,
  Bug,
  Camera,
  Circle,
  CircleDot,
  Command,
  Cone,
  Contrast,
  Copy,
  Cylinder,
  Dna,
  Donut,
  Download,
  DraftingCompass,
  Eye,
  EyeOff,
  FlipHorizontal2,
  Ghost,
  Hammer,
  Hexagon,
  History,
  Info,
  Layers,
  LayoutDashboard,
  LayoutGrid,
  LifeBuoy,
  Link,
  Lock,
  LockOpen,
  Magnet,
  Maximize,
  Minimize2,
  Minus,
  Monitor,
  MousePointer2,
  Move,
  Orbit,
  Pentagon,
  PenTool,
  Plus,
  RectangleHorizontal,
  Redo2,
  RefreshCw,
  Rotate3d,
  RotateCw,
  Ruler,
  Scaling,
  Scan,
  Scissors,
  Settings,
  Shuffle,
  Snowflake,
  SquareDashed,
  Spline,
  Sun,
  Torus,
  Trash2,
  Undo2,
  Upload,
  Waypoints,
  Zap,
  ZoomIn,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { DisplayMode } from "../types/blueprint";

// Authentic Rhino 9 ribbon: the 14 workspace tabs, in Rhino order.
export type RibbonTabId =
  | "Standard"
  | "Curve"
  | "Surface"
  | "Solid"
  | "SubD"
  | "Mesh"
  | "Transform"
  | "Drafting"
  | "Analysis"
  | "Render"
  | "Display"
  | "New in V9"
  | "FreeCAD"
  | "Blueprint";

export interface RibbonTabSpec {
  id: RibbonTabId;
  icon: LucideIcon;
}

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

/** Pure command-name → icon lookup used by ribbon buttons and flyout items. */
export function iconForCommand(name: string): LucideIcon {
  switch (name) {
    case "Line":
      return Minus;
    case "Polyline":
      return Waypoints;
    case "Circle":
    case "Sphere":
      return Circle;
    case "Arc":
      return DraftingCompass;
    case "Rectangle":
      return RectangleHorizontal;
    case "Polygon":
      return Pentagon;
    case "Helix":
      return Dna;
    case "InterpCrv":
      return PenTool;
    case "Box":
      return Box;
    case "Cylinder":
      return Cylinder;
    case "Cone":
      return Cone;
    case "Torus":
      return Torus;
    case "Plane":
      return SquareDashed;
    case "ExtrudeCrv":
      return Box;
    case "Revolve":
      return RefreshCw;
    case "Loft":
      return Layers;
    case "Pipe":
      return Donut;
    case "PushPull":
      return ArrowUpDown;
    case "Inset":
      return Minimize2;
    case "SubDBox":
    case "ToSubD":
      return Box;
    case "SubDSphere":
    case "NurbsSphere":
      return Circle;
    case "SubDCylinder":
      return Cylinder;
    case "SubDTorus":
    case "NurbsTorus":
      return Torus;
    case "SubDPlane":
      return SquareDashed;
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
      return LayoutGrid;
    case "PointsOn":
      return Waypoints;
    case "PointsOff":
      return EyeOff;
    case "Options":
      return Settings;
    case "ViewCaptureToFile":
      return Camera;
    case "Sun":
      return Sun;
    case "Move":
      return Move;
    case "Copy":
      return Copy;
    case "Rotate":
      return RotateCw;
    case "Scale":
    case "Scale1D":
      return Scaling;
    case "Mirror":
      return FlipHorizontal2;
    case "Twist":
      return Rotate3d;
    case "ArrayLinear":
      return LayoutGrid;
    case "ArrayPolar":
      return Orbit;
    case "Join":
      return Link;
    case "Delete":
      return Trash2;
    case "Undo":
      return Undo2;
    case "Redo":
      return Redo2;
    case "BooleanUnion":
      return Plus;
    case "BooleanDifference":
      return Scissors;
    case "BooleanIntersection":
      return CircleDot;
    case "SyncFreeCAD":
      return RefreshCw;
    case "Import":
      return Download;
    case "ExportSTEP":
    case "ExportIGES":
    case "ExportOBJ":
    case "ExportSTL":
      return Upload;
    case "SelAll":
      return MousePointer2;
    case "SelNone":
      return Ban;
    case "SelLast":
      return History;
    case "Invert":
      return Shuffle;
    case "Hide":
      return EyeOff;
    case "Show":
      return Eye;
    case "Isolate":
      return Scan;
    case "Lock":
      return Lock;
    case "Unlock":
      return LockOpen;
    case "What":
      return Info;
    case "Distance":
      return Ruler;
    case "BoundingBox":
      return SquareDashed;
    case "Volume":
      return Box;
    case "Area":
      return LayoutGrid;
    case "Help":
      return LifeBuoy;
    case "ZoomExtents":
      return Maximize;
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
      return Contrast;
    case "Wireframe":
      return Hexagon;
    case "Ghosted":
      return Ghost;
    case "XRay":
      return Zap;
    case "Rendered":
      return Camera;
    case "Arctic":
      return Snowflake;
    case "Technical":
      return DraftingCompass;
    case "Pen":
      return PenTool;
    case "Grid":
      return LayoutGrid;
    case "Ortho":
      return Plus;
    case "Osnap":
      return Magnet;
    case "Gumball":
      return Axis3d;
    case "Build":
      return Hammer;
    case "Grasshopper":
      return Bug;
    case "Point":
    case "CircleDiameter":
      return CircleDot;
    case "Points":
      return Waypoints;
    case "SelCrv":
      return PenTool;
    case "SelSrf":
      return SquareDashed;
    case "SelPolysrf":
      return Box;
    case "Circle3Pt":
      return Circle;
    case "RectCenter":
      return RectangleHorizontal;
    case "Explode":
      return Scissors;
    default:
      return Command;
  }
}

export const RIBBON_TABS: RibbonTabSpec[] = [
  { id: "Standard", icon: Command },
  { id: "Curve", icon: Spline },
  { id: "Surface", icon: SquareDashed },
  { id: "Solid", icon: Box },
  { id: "SubD", icon: Layers },
  { id: "Mesh", icon: LayoutGrid },
  { id: "Transform", icon: Move },
  { id: "Drafting", icon: PenTool },
  { id: "Analysis", icon: Scan },
  { id: "Render", icon: Camera },
  { id: "Display", icon: Eye },
  { id: "New in V9", icon: Zap },
  { id: "FreeCAD", icon: SquareDashed },
  { id: "Blueprint", icon: DraftingCompass },
];

// Every command referenced here MUST resolve in RHINO_COMMANDS
// (RHINO_COMMAND_CATALOG in commands.ts) — enforced by toolbarParity.test.ts.
export const RIBBON_GROUPS: Record<RibbonTabId, RibbonGroup[]> = {
  Standard: [
    { label: "Create", commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"] },
    { label: "Curve", commands: ["Line", "Polyline", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "Select", commands: ["SelAll", "SelNone", "SelLast", "Invert"] },
    { label: "Edit", commands: ["Undo", "Redo", "Delete", "Join"] },
    { label: "Analyze", commands: ["What", "Distance", "BoundingBox", "Volume", "Area", "Help"] },
    { label: "File & Options", commands: ["Options", "ViewCaptureToFile", "Import", "ExportSTEP", "RhinoAI"] },
  ],
  Curve: [
    { label: "Draw", commands: ["Line", "Polyline", "InterpCrv", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "More", commands: ["Helix", "Ellipse", "Spiral", "InflateCrv", "StretchCrv"] },
    { label: "Solid From Curve", commands: ["ExtrudeCrv", "Pipe", "Revolve", "Loft"] },
  ],
  Surface: [
    { label: "Create", commands: ["Plane", "SrfPt", "SrfPtGrid", "ExtrudeSrf"] },
    { label: "Build", commands: ["Loft", "ExtrudeCrv", "Revolve", "Pipe", "DevLoft"] },
    { label: "Edit Surface", commands: ["MatchSrf", "FitSrf", "FlattenSrf", "MergeSrf", "CreateSolid", "Cap"] },
    { label: "Edge", commands: ["FilletEdge", "ChamferEdge", "BlendEdge", "Shell"] },
  ],
  Solid: [
    { label: "Primitives", commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"] },
    { label: "Build", commands: ["ExtrudeCrv", "Revolve", "Loft", "Pipe"] },
    { label: "Sub-Object", commands: ["PushPull", "Inset"] },
    { label: "Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection"] },
    { label: "ShrinkWrap", commands: ["ShrinkWrap"] },
  ],
  SubD: [
    { label: "Create", commands: ["SubDBox", "SubDSphere", "SubDCylinder", "SubDTorus", "SubDPlane", "SubDCone", "NurbsSphere", "NurbsTorus"] },
    { label: "Edit", commands: ["SubDExtrude", "SubDInset", "SubDBevel", "SubDReflect", "SubDTab"] },
    { label: "Convert", commands: ["ToNURBS", "ToSubD", "ToMesh", "PointsOn", "PointsOff"] },
    { label: "Rhino 9", commands: ["Elmo", "FillSubD", "SoftTransformSrf", "QuadRemesh", "SubDCrease", "InsertEdge", "Knife", "Bridge"] },
  ],
  Mesh: [
    { label: "Create Mesh", commands: ["MeshBox", "MeshSphere", "MeshCylinder", "MeshCone", "MeshTorus", "MeshPlane", "MeshFromPoints"] },
    { label: "Convert", commands: ["ToMesh", "QuadRemesh", "ShrinkWrap", "ExtrudeMesh"] },
    { label: "Repair", commands: ["MeshRepair", "FillMeshHoles", "ReduceMesh", "Weld", "Unweld", "MergeFaces"] },
    { label: "Export", commands: ["ExportOBJ", "ExportSTL", "ExportPLY"] },
  ],
  Transform: [
    { label: "Transform", commands: ["Move", "Copy", "Rotate", "Scale", "Scale1D", "Mirror", "Twist"] },
    { label: "Array", commands: ["ArrayLinear", "ArrayPolar"] },
    { label: "Edit", commands: ["Join", "Delete", "Undo", "Redo"] },
  ],
  Drafting: [
    { label: "Dimension", commands: ["Dim", "DimAligned", "DimRotated", "DimAngle", "DimRadius", "DimDiameter", "DimOrdinate", "DimCurveLength"] },
    { label: "Annotate", commands: ["Leader", "Text", "Dot", "Hatch", "HatchScale", "Centermark", "RevCloud"] },
    { label: "Drawing", commands: ["Make2D", "Contour", "Section", "Silhouette", "ClippingDrawings", "ExtractClippingSections", "ExtractClippingSlices"] },
    { label: "Layout", commands: ["Layout", "Detail", "LayoutProperties", "PrintPreview", "ClearAnnotations"] },
  ],
  Analysis: [
    { label: "Measure", commands: ["What", "Distance", "Length", "Angle", "Area", "Volume", "BoundingBox", "Diameter"] },
    { label: "Surface Analysis", commands: ["AreaCentroid", "VolumeCentroid", "Check", "ClosestPt", "EvaluatePt", "Zebra", "EMap", "DraftAngle", "CurvatureGraph", "Dir"] },
    { label: "Continuity", commands: ["GlobalEdgeContinuity", "GCon", "ShowEdges", "Audit", "CheckNewObjects"] },
  ],
  Render: [
    { label: "Lights", commands: ["PointLight", "Spotlight", "DirectionalLight", "LinearLight", "RectangularLight", "Lights", "Sun"] },
    { label: "Material & Mapping", commands: ["SetMaterial", "ApplyBoxMapping", "ApplyPlanarMapping", "ApplyCylindricalMapping", "ApplySphericalMapping", "ApplySurfaceMapping", "ClearMapping"] },
    { label: "Capture", commands: ["Concept", "RhinoAI", "BatchRenderNamedViews", "ViewCaptureToFile"] },
  ],
  Display: [
    { label: "View", commands: ["ZoomExtents", "ZoomSelected", "4View", "Top", "Front", "Right", "Perspective"] },
    { label: "Display Mode", commands: ["Shaded", "Wireframe", "Ghosted", "XRay", "Rendered", "Arctic", "Technical", "Pen", "Concept", "Artistic", "Monochrome"] },
    { label: "Render & Capture", commands: ["Sun", "ViewCaptureToFile", "Options"] },
    { label: "Aids", commands: ["Grid", "Ortho", "Osnap", "Gumball"] },
  ],
  "New in V9": [
    { label: "RhinoAI", commands: ["RhinoAI", "Concept", "BatchRenderNamedViews", "Turntable", "NamedView"] },
    { label: "Modeling", commands: ["Elmo", "InflateCrv", "StretchCrv", "FillSubD", "SoftTransformSrf", "QuadRemesh", "ShrinkWrap"] },
    { label: "Analysis & Drafting", commands: ["GlobalEdgeContinuity", "AutoCPlane", "ClippingSections", "ClippingDrawings"] },
  ],
  FreeCAD: [
    { label: "FreeCAD Bridge", commands: ["SyncFreeCAD", "Import", "ExportSTEP", "ExportIGES", "ExportOBJ", "ExportSTL"] },
    { label: "Exact Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection"] },
  ],
  Blueprint: [
    { label: "Graph", commands: ["Build", "Grasshopper", "SyncFreeCAD", "ExportSTEP"] },
    { label: "Analyze", commands: ["What", "Distance", "BoundingBox", "Volume", "Area"] },
  ],
};

export const DISPLAY_MODES: DisplayModeSpec[] = [
  { mode: "shaded", command: "Shaded", icon: Contrast },
  { mode: "wireframe", command: "Wireframe", icon: Hexagon },
  { mode: "ghosted", command: "Ghosted", icon: Ghost },
  { mode: "xray", command: "XRay", icon: Zap },
  { mode: "rendered", command: "Rendered", icon: Camera },
  { mode: "arctic", command: "Arctic", icon: Snowflake },
  { mode: "technical", command: "Technical", icon: DraftingCompass },
  { mode: "pen", command: "Pen", icon: PenTool },
];

export const SIDEBAR_SLOTS: SidebarSlot[] = [
  { id: "select", primary: "SelAll", labelKey: "sidebar.select", fallback: "Select", icon: MousePointer2, subcommands: ["SelAll", "SelNone", "SelLast", "Invert", "SelCrv", "SelSrf", "SelPolysrf"] },
  { id: "point", primary: "Point", labelKey: "sidebar.point", fallback: "Point", icon: Waypoints, subcommands: ["Point", "Points", "BoundingBox"] },
  { id: "line", primary: "Line", labelKey: "sidebar.line", fallback: "Line", icon: Minus, subcommands: ["Line", "Polyline", "Rectangle"] },
  { id: "curve", primary: "InterpCrv", labelKey: "sidebar.curve", fallback: "Curve", icon: Spline, subcommands: ["InterpCrv", "Helix"] },
  { id: "circle", primary: "Circle", labelKey: "sidebar.circle", fallback: "Circle", icon: Circle, subcommands: ["Circle", "Circle3Pt", "CircleDiameter"] },
  { id: "arc", primary: "Arc", labelKey: "sidebar.arc", fallback: "Arc", icon: DraftingCompass, subcommands: ["Arc"] },
  { id: "rectangle", primary: "Rectangle", labelKey: "sidebar.rectangle", fallback: "Rectangle", icon: RectangleHorizontal, subcommands: ["Rectangle", "RectCenter"] },
  { id: "polygon", primary: "Polygon", labelKey: "sidebar.polygon", fallback: "Polygon", icon: Pentagon, subcommands: ["Polygon"] },
  { id: "surface", primary: "Plane", labelKey: "sidebar.surface", fallback: "Surface", icon: Layers, subcommands: ["Plane", "Loft", "ExtrudeCrv", "Revolve"] },
  { id: "solid", primary: "Box", labelKey: "sidebar.solid", fallback: "Solid", icon: Box, subcommands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Pipe", "PushPull", "Inset", "SubDBox", "SubDSphere", "SubDCylinder", "SubDTorus", "SubDPlane", "SubDExtrude", "SubDInset", "SubDBevel", "SubDReflect", "SubDTab", "ToNURBS", "PointsOn", "PointsOff", "NurbsSphere", "NurbsTorus", "Elmo", "QuadRemesh", "ShrinkWrap"] },
  { id: "boolean", primary: "BooleanUnion", labelKey: "sidebar.boolean", fallback: "Boolean", icon: Plus, subcommands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection", "PushPull", "Inset"] },
  { id: "editJoin", primary: "Join", labelKey: "sidebar.editJoin", fallback: "Edit/Join", icon: Link, subcommands: ["Join", "Explode", "Delete"] },
  { id: "move", primary: "Move", labelKey: "sidebar.move", fallback: "Move", icon: Move, subcommands: ["Move", "Copy"] },
  { id: "rotate", primary: "Rotate", labelKey: "sidebar.rotate", fallback: "Rotate", icon: RotateCw, subcommands: ["Rotate", "Twist"] },
  { id: "scale", primary: "Scale", labelKey: "sidebar.scale", fallback: "Scale", icon: Scaling, subcommands: ["Scale", "Scale1D"] },
  { id: "mirrorArray", primary: "Mirror", labelKey: "sidebar.mirrorArray", fallback: "Mirror/Array", icon: FlipHorizontal2, subcommands: ["Mirror", "ArrayLinear", "ArrayPolar"] },
  { id: "visibility", primary: "Hide", labelKey: "sidebar.visibility", fallback: "Visibility", icon: Eye, subcommands: ["Hide", "Show", "Isolate", "Lock", "Unlock"] },
  { id: "viewAnalyze", primary: "ZoomExtents", labelKey: "sidebar.viewAnalyze", fallback: "View/Analyze", icon: Scan, subcommands: ["ZoomExtents", "ZoomSelected", "4View", "Distance", "Area", "Volume", "What", "ViewCaptureToFile"] },
];
