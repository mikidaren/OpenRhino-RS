import type { InteractionProfile } from "../viewport/interactionProfile";
import type { ViewportCameraActionPort } from "../viewport/viewportCameraActions";

// Authentic Rhino 8/9 command catalog, aliases, interactive options and a
// smart `Cmd Key=Val ...` / positional-argument parser for TOMO3D.

export type RhinoCommandCategory =
  | "Curve"
  | "Solid"
  | "Transform"
  | "Boolean"
  | "Select"
  | "Visibility"
  | "Group"
  | "Block"
  | "CPlane"
  | "View"
  | "Display"
  | "Analysis"
  | "Drafting"
  | "File"
  | "Blueprint"
  | "Edit"
  | "Render"
  | "AI"
  | "SubD";

export interface CommandOptionSpec {
  key: string;
  label: string;
  kind: "number" | "vec3" | "bool" | "string";
  defaultValue: string;
  /** Show the option label, but never supply a value the user did not type. */
  explicitOnly?: boolean;
}

/** Computed from document ownership by the caller, never inferred from text. */
export type RhinoCommandContext = Readonly<{authority:"ordinary"|"exactV2"}>;

/** Synchronous command identity, completion and grammar. No description required. */
export interface CommandEntry {
  name: string;
  aliases: string[];
  category: RhinoCommandCategory;
  options?: CommandOptionSpec[];
  shortcut?: string;
  interactive?: boolean;
  /** Prefer this built-in on shared name prefixes only; never an alias. */
  suggestionBase?: string;
}

export interface RhinoCommandSpec extends CommandEntry {
  readonly summary: string;
  readonly prompt: string;
}

export interface ParsedCommand {
  spec: RhinoCommandSpec;
  rawArgs: string;
  options: Record<string, string>;
  hasExplicitArgs: boolean;
  /** Parsed user-supplied options only; options also contains catalog defaults. */
  explicitOptions?: ReadonlySet<string>;
  inMacro?: boolean;
  scriptedText?: true;
  /** ZEA / ZSA target every viewport; the base commands target the active one. */
  allZoomPanes?: true;
}

function opt(
  key: string,
  kind: CommandOptionSpec["kind"],
  defaultValue: string,
  label: string = key,
): CommandOptionSpec {
  return { key, label, kind, defaultValue };
}

type CommandCopy = readonly [summary:string,prompt:string];
let descriptions: ReadonlyMap<string, CommandCopy> | undefined;
let descriptionLoad: Promise<void> | undefined;
const descriptionListeners = new Set<() => void>();

// This is a demand signal, not a startup preload. Parsing and completion
// can run before the copy has downloaded, even if a chunk request fails.
export function loadRhinoCommandCopy(): Promise<void> {
  return descriptionLoad ??= import("./commandCopy").then(({ COMMAND_COPY }) => {
    descriptions = new Map<string, CommandCopy>(COMMAND_COPY.map(([name, summary, prompt]) => [name, [summary, prompt]]));
    for (const notify of descriptionListeners) notify();
  }, error => {
    descriptionLoad = undefined;
    throw error;
  });
}

export function subscribeRhinoCommandCopy(notify: () => void): () => void {
  descriptionListeners.add(notify);
  return () => { descriptionListeners.delete(notify); };
}
export function rhinoCommandCopyReady(): boolean { return descriptions !== undefined; }

function c(spec: CommandEntry & Partial<Pick<RhinoCommandSpec,"summary"|"prompt">>): RhinoCommandSpec {
  // Phrases that explain a documented refusal, or are part of interactive
  // exact guidance, can be explicit and need not wait for an optional chunk.
  if (typeof spec.summary === "string" && typeof spec.prompt === "string") return spec as RhinoCommandSpec;
  const { name } = spec;
  return Object.defineProperties(spec, {
    summary: { enumerable: true, get: () => descriptions?.get(name)?.[0] ?? "" },
    prompt: { enumerable: true, get: () => descriptions?.get(name)?.[1] ?? (name + " — enter options.") },
  }) as RhinoCommandSpec;
}

export const RHINO_COMMAND_CATALOG: RhinoCommandSpec[] = [
  // ---- Curves ----
  c({
    name: "Point", aliases: ["Pt"], category: "Curve",
    options: [opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Points", aliases: [], category: "Curve",
    interactive: true,
  }),
  c({
    name: "Line", aliases: ["L"], category: "Curve",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({ name: "LineBothSides", aliases: [], category: "Curve", interactive: true }),
  c({ name: "LineVertical", aliases: [], category: "Curve", interactive: true }),
  c({ name: "LineAngled", aliases: [], category: "Curve", interactive: true }),
  c({ name: "LineBisector", aliases: [], category: "Curve", interactive: true }),
  c({ name: "LineFourPoint", aliases: [], category: "Curve", interactive: true }),
  c({
    name: "Polyline", aliases: ["PL"], category: "Curve",
    interactive: true,
  }),
  c({
    name: "Circle", aliases: ["Ci", "Cir"], category: "Curve",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Circle3Pt", aliases: ["Circle3P"], category: "Curve",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "CircleDiameter", aliases: ["CircleDia"], category: "Curve",
    options: [opt("Diameter", "number", "10"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Arc", aliases: ["A"], category: "Curve",
    options: [
      opt("Radius", "number", "5"),
      opt("Center", "vec3", "0,0,0"),
      opt("Angle", "number", "180"),
    ],
    interactive: true,
  }),
  c({
    name: "ArcCenter", aliases: ["CenterArc"], category: "Curve",
    options: [opt("Direction", "string", "CCW")],
  }),
  c({
    name: "Pie", aliases: ["PieArc", "Sector"], category: "Curve",
    options: [opt("Direction", "string", "CCW")],
  }),
  c({
    name: "Rectangle", aliases: ["Rec", "Rect"], category: "Curve",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "RectCenter", aliases: ["RectC"], category: "Curve",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Polygon", aliases: ["Pol"], category: "Curve",
    options: [
      opt("Sides", "number", "6"),
      opt("Radius", "number", "5"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Helix", aliases: [], category: "Curve",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "20"),
      opt("Turns", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Curve", aliases: ["Crv"], category: "Curve", interactive: true,
  }),
  c({
    name: "InterpCrv", aliases: ["InterpCurve", "IC"], category: "Curve",
    interactive: true,
  }),
  c({
    name: "Ellipse", aliases: [], category: "Curve",
    options: [
      opt("RadiusU", "number", "8"),
      opt("RadiusV", "number", "5"),
      opt("Rotation", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Spiral", aliases: ["SpiralCrv"], category: "Curve",
    options: [
      opt("StartRadius", "number", "1"),
      opt("EndRadius", "number", "10"),
      opt("Turns", "number", "3"),
      opt("StartAngle", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Chamfer", aliases: ["ChamferCrv"], category: "Curve",
    options: [opt("DistanceA", "number", "2m"), opt("DistanceB", "number", "2m"), opt("Trim", "bool", "Yes")],
  }),
  c({
    name: "Fillet", aliases: ["FilletCrv"], category: "Curve",
    options: [opt("Radius", "number", "2m"), opt("Trim", "bool", "Yes")],
  }),
  c({
    name: "Offset", aliases: ["OffsetCrv"], category: "Curve",
    options: [opt("Distance", "string", "")],
  }),
  c({
    name: "Extend", aliases: ["ExtendCrv", "et", "EXD"], category: "Curve",
    options: [opt("Length", "number", "5"), opt("AtEnd", "bool", "true")],
  }),
  c({
    name: "Divide", aliases: ["DivideCrv"], category: "Curve",
    options: [opt("Count", "number", "4"), opt("SegmentLength", "number", "0")],
  }),
  c({
    name: "CloseCrv", aliases: [], category: "Curve",
  }),
  c({
    name: "Flip", aliases: ["FlipCrv", "Reverse"], category: "Curve",
  }),

  // ---- Solids ----
  c({
    name: "Box", aliases: [], category: "Solid",
    options: [
      opt("Width", "number", "10"),
      opt("Depth", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "BoxBatch", aliases: [], category: "Solid",
  }),
  c({
    name: "Cylinder", aliases: ["Cyl"], category: "Solid",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "Sphere", aliases: ["Sph"], category: "Solid",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Cone", aliases: [], category: "Solid",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "Torus", aliases: ["Tor"], category: "Solid",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Plane", aliases: ["sr"], category: "Solid",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "ExtrudeContour", aliases: [], category: "Solid",
  }),
  c({
    name: "ExtrudeCrv", aliases: ["Ext", "Extrude"], category: "Solid",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Both", "bool", "false"),
    ],
    interactive: true,
  }),
  c({
    name: "Revolve", aliases: ["Rev"], category: "Solid",
    options: [
      opt("Angle", "number", "360"),
      opt("Axis", "vec3", "0,0,1"),
      opt("Center", "vec3", "0,0,0"),
      opt("Output", "string", "Surface"),
      opt("AxisStart", "vec3", ""),
      opt("AxisEnd", "vec3", ""),
      opt("StartAngle", "number", "0"),
      opt("SegmentCount", "number", "12"),
      opt("FullCircle", "bool", "false"),
    ],
  }),
  c({
    name: "Loft", aliases: [], category: "Solid",
  }),
  c({
    name: "Pipe", aliases: ["PipeCrv"], category: "Solid",
    options: [opt("Radius", "number", "1")],
    interactive: true,
  }),
  c({
    name: "PushPull", aliases: ["PP", "qq"], category: "Solid",
    options: [
      opt("Distance", "number", "3.0"),
      opt("Mode", "string", "Extrude"),
    ],
    interactive: true,
  }),
  c({
    name: "Inset", aliases: ["InsetFace"], category: "Solid",
    options: [opt("Ratio", "number", "0.2")],
  }),
  c({
    name: "Ellipsoid", aliases: [], category: "Solid",
    options: [
      opt("RadiusX", "number", "8"),
      opt("RadiusY", "number", "5"),
      opt("RadiusZ", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "TCone", aliases: ["Frustum", "TruncatedCone"], category: "Solid",
    options: [
      opt("Radius1", "number", "8"),
      opt("Radius2", "number", "3"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Pyramid", aliases: [], category: "Solid",
    options: [
      opt("Sides", "number", "4"),
      opt("Radius", "number", "8"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Tube", aliases: [], category: "Solid",
    options: [
      opt("Radius", "number", "3"),
      opt("InnerRadius", "number", "2"),
      opt("Height", "number", "12"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SrfPt", aliases: [], category: "Solid",
    options: [
      opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"),
      opt("Rows", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Cap", aliases: ["CapHoles"], category: "Solid",
  }),
  c({
    name: "BooleanSplit", aliases: [], category: "Boolean",
    summary: "Legacy solid split; no verified closed result is available",
    prompt: "BooleanSplit is unavailable. No geometry changes.",
    options: [],
  }),
  c({
    name: "FilletEdge", aliases: ["FilletEdges"], category: "Solid",
    options: [opt("Radius", "number", "1"), opt("Segments", "number", "3")],
  }),
  c({
    name: "ChamferEdge", aliases: ["ChamferEdges"], category: "Solid",
    options: [opt("Distance", "number", "1")],
  }),
  c({
    name: "Shell", aliases: [], category: "Solid",
    options: [opt("Thickness", "number", "0.5")],
  }),
  c({
    name: "WireCut", aliases: [], category: "Solid",
  }),
  c({
    name: "MergeAllCoplanarFaces", aliases: [], category: "Solid",
  }),

  // ---- Rhino 9 SubD & NURBS ----
  c({
    name: "SubDBox", aliases: [], category: "SubD",
    options: [
      opt("Width", "number", "10"),
      opt("Depth", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDSphere", aliases: [], category: "SubD",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "SubDCylinder", aliases: [], category: "SubD",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
  }),
  c({
    name: "SubDTorus", aliases: [], category: "SubD",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDPlane", aliases: [], category: "SubD",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDExtrude", aliases: ["SubDExt"], category: "SubD",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Both", "bool", "false"),
    ],
  }),
  c({
    name: "SubDInset", aliases: [], category: "SubD",
    options: [opt("Ratio", "number", "0.2")],
  }),
  c({
    name: "SubDBevel", aliases: [], category: "SubD",
    options: [opt("Distance", "number", "1"), opt("Ratio", "number", "0.15")],
  }),
  c({
    name: "SubDReflect", aliases: ["SubDMirror"], category: "SubD",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "SubDTab", aliases: ["TabSmooth", "Tab"], category: "SubD",
    options: [opt("Level", "number", "1")],
  }),
  c({
    name: "ToNURBS", aliases: ["ToNurbs", "ConvertToNURBS"], category: "SubD",
  }),
  c({
    name: "ToSubD", aliases: ["ConvertToSubD"], category: "SubD",
  }),
  c({
    name: "ToMesh", aliases: ["ConvertToMesh"], category: "SubD",
  }),
  c({
    name: "PointsOn", aliases: ["pton", "f10", "controlpoints", "POn"], category: "Edit",
  }),
  c({
    name: "PointsOff", aliases: ["ptoff", "f11", "POff"], category: "Edit",
  }),
  c({
    name: "NurbsSphere", aliases: ["NurbsSph"], category: "SubD",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "NurbsTorus", aliases: ["NurbsTor"], category: "SubD",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),

  // ---- Rhino 7/9 SubD suite & QuadRemesh (R7-1B) ----
  c({
    name: "SubDCone", aliases: ["SubDConeCage"], category: "SubD",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Segments", "number", "12"),
      opt("TopRadius", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({name:"SubDRevolve",aliases:["RevolveSubD"],category:"SubD",options:[opt("StartAngle","number","0"),opt("Sweep","number","360"),opt("ProfileCount","number","8"),opt("RadialCount","number","12")]}),
  c({
    name: "SubDLoft", aliases: ["LoftSubD"], category: "SubD",
    options: [
      opt("Capped", "bool", "true"),
      opt("Resample", "bool", "false"),
      opt("CreaseRails", "bool", "false"),
    ],
  }),
  c({
    name: "MoveSubDGuarded", aliases: [], category: "SubD", suggestionBase: "Move",
    summary: "TOMO: move a control edge only if a protected display boundary stays within tolerance",
    prompt: "Select one SubD. MoveSubDGuarded Delta=0,0,450mm then pick moving edge and protected boundary, Enter. Or add Edge=284:303 Protect=304..322 [Tolerance=1e-8m] [CheckOnly=Yes]",
  }),
  c({
    name: "RefreshSubD", aliases: [], category: "SubD",
  }),
  c({
    name: "SubDSeams", aliases: [], category: "SubD",
    options: [opt("BoundaryOnly", "bool", "false")],
  }),
  c({
    name: "RecessedRamp", aliases: [], category: "Solid",
    summary: "TOMO: straight sloped surface between two closed landing polylines",
    prompt: "Select landings A then B; specify facing edges numbered from 1: RecessedRamp EdgeA=1 EdgeB=1",
    options: [opt("EdgeA","number",""), opt("EdgeB","number","")],
  }),
  c({
    name: "RecessedSite", aliases: [], category: "Solid",
    options: [opt("Depth", "number", "1"), opt("FloorZ", "number", "")],
  }),
  c({
    name: "CheckSubDCurtain", aliases: [], category: "SubD",
    summary: "Read-only: compare an open Panels curtain head against matching displayed roof edges",
    prompt: "CheckSubDCurtain: select only one standalone SubD roof and one open Panels curtain. No arguments.",
  }),
  c({
    name: "SubDCurtain", aliases: [], category: "SubD",
    options: [opt("BaseZ", "number", ""), opt("Mode", "string", "Panels")],
  }),
  c({
    name: "SubDSweep1", aliases: ["SweepSubD", "SubDSweep"], category: "SubD",
    options: [
      opt("Radius", "number", "2"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "MultiPipe", aliases: ["MultiPipes"], category: "SubD",
    options: [
      opt("Radius", "number", "1"),
      opt("Segments", "number", "8"),
    ],
  }),
  c({
    name: "ExtrudeSubD", aliases: [], category: "SubD",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Bevel", aliases: ["SubDBevelFace"], category: "SubD",
    options: [opt("Distance", "number", "1"), opt("Ratio", "number", "0.15")],
  }),
  c({
    name: "Bridge", aliases: ["SubDBridge"], category: "SubD",
    options: [opt("Segments", "number", "1"), opt("Join", "bool", "Yes")],
  }),
  c({
    name: "Crease", aliases: ["SubDHardCrease"], category: "SubD",
    options: [],
  }),
  c({
    name: "RemoveCrease", aliases: ["RemoveCreases"], category: "SubD",
    options: [],
  }),
  c({
    name: "InsertEdge", aliases: ["InsertSubDEdge"], category: "SubD",
    options: [
      opt("Type", "string", "Ring"), opt("Mode", "string", "Full"),
      opt("OffsetMode", "string", "Proportional"), opt("Offset", "number", ""),
    ],
  }),
  c({
    name: "Slide", aliases: ["SubDSlide"], category: "SubD",
    options: [
      opt("Distance", "number", ""),
      opt("OffsetMode", "string", "Proportional"),
      opt("Direction", "string", "Across"),
      opt("Smoothness", "number", "0"),
    ],
  }),
  c({
    name: "Stitch", aliases: ["SubDStitch"], category: "SubD",
    options: [opt("Location", "string", "Average")],
  }),
  c({
    name: "Reflect", aliases: ["SubDReflectFace"], category: "SubD",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "1,0,0")],
  }),
  c({
    name: "OffsetSubD", aliases: ["SubDOffset"], category: "SubD",
    interactive: false,
  }),
  c({
    name: "ToggleSubDDisplay", aliases: ["SubDDisplayToggle", "SubDBoxSmooth"], category: "SubD",
    options: [opt("Mode", "string", "toggle")],
  }),
  c({
    name: "QuadRemesh", aliases: ["QuadRemesher", "RemeshQuad"], category: "SubD",
    options: [opt("TargetFaces", "number", "200")],
  }),
  c({
    name: "Knife", aliases: ["SubDKnife"], category: "SubD",
    options: [],
  }),
  c({
    name: "MatchSubD", aliases: [], category: "SubD",
    options: [],
  }),
  c({
    name: "SoftTransform", aliases: [], category: "SubD",
    options: [
      opt("Center", "vec3", "0,0,5"),
      opt("Delta", "vec3", "0,0,5"),
      opt("Radius", "number", "10"),
    ],
  }),
  c({
    name: "SelSubD", aliases: ["SelectSubD", "SelSubDs"], category: "SubD",
  }),
  // ---- Transform ----
  c({
    name: "Move", aliases: ["M"], category: "Transform",
    options: [opt("Delta", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({
    name: "Copy", aliases: ["C", "CO", "Cp"], category: "Transform",
    options: [opt("Delta", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({
    name: "Rotate", aliases: ["RO"], category: "Transform",
    options: [
      opt("Angle", "number", "45"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "Scale", aliases: ["sc3"], category: "Transform",
    options: [opt("Factor", "number", "1.5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Scale1D", aliases: ["S1", "sc", "sc1"], category: "Transform",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "1,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Mirror", aliases: ["MI", "Mi3"], category: "Transform",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
    interactive: true,
  }),
  c({
    name: "Twist", aliases: [], category: "Transform",
    options: [
      opt("Angle", "number", "90"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "ArrayLinear", aliases: ["LinearArray", "arrl"], category: "Transform",
    options: [opt("Count", "number", "3"), opt("Step", "vec3", "15,0,0")],
    interactive: true,
  }),
  c({
    name: "ArrayPolar", aliases: ["PolarArray"], category: "Transform",
    options: [
      opt("Count", "number", "6"),
      opt("Center", "vec3", "0,0,0"),
      opt("Angle", "number", "360"),
    ],
    interactive: true,
  }),
  c({
    name: "Scale2D", aliases: ["S2", "sc2"], category: "Transform",
    options: [opt("Copy", "bool", "No")],
    interactive: true,
  }),
  c({
    name: "ScaleNU", aliases: [], category: "Transform",
    options: [opt("Factors", "vec3", "2,1,1"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "Rotate3D", aliases: ["ro3"], category: "Transform",
    options: [
      opt("Angle", "number", "45"),
      opt("Axis", "vec3", "0,0,1"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Bend", aliases: [], category: "Transform",
    options: [opt("Angle", "number", "90")],
  }),
  c({
    name: "Taper", aliases: [], category: "Transform",
    options: [opt("TopScale", "number", "0.5")],
  }),
  c({
    name: "Stretch", aliases: [], category: "Transform",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Axis", "vec3", "1,0,0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Shear", aliases: [], category: "Transform",
    options: [opt("ShearX", "number", "0.2"), opt("ShearY", "number", "0")],
  }),
  c({
    name: "Align", aliases: [], category: "Transform",
    options: [opt("Point", "vec3", "0,0,0")],
  }),
  c({
    name: "Distribute", aliases: [], category: "Transform",
    options: [opt("Start", "vec3", "0,0,0"), opt("End", "vec3", "30,0,0")],
  }),
  c({
    name: "ProjectToCPlane", aliases: ["ProjectToPlane"], category: "Transform",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "SetPt", aliases: ["xyz"], category: "Transform",
    options: [
      opt("Point", "vec3", "0,0,0"),
      opt("SetX", "bool", "true"),
      opt("SetY", "bool", "true"),
      opt("SetZ", "bool", "true"),
    ],
  }),
  c({
    name: "Join", aliases: ["J"], category: "Solid",
  }),
  c({
    name: "Explode", aliases: ["Expl", "ex", "X"], category: "Transform",
  }),
  c({
    name: "Delete", aliases: ["Del"], category: "Transform",
  }),
  c({
    name: "Undo", aliases: ["U"], category: "Transform",
    shortcut: "Ctrl+Z",
  }),
  c({
    name: "Redo", aliases: [], category: "Transform",
    shortcut: "Ctrl+Y",
  }),

  // ---- Boolean ----
  c({
    name: "BooleanUnion", aliases: ["BU", "Union"], category: "Boolean",
    summary: "Boolean union of exactly two independent solids",
    prompt: "BooleanUnion — select two solids, press Enter/Space",
  }),
  c({
    name: "BooleanDifference", aliases: ["BD", "Difference"], category: "Boolean",
    summary: "Boolean difference: subtract the second solid from the first",
    prompt: "BooleanDifference — select two solids, press Enter/Space",
  }),
  c({
    name: "BooleanIntersection", aliases: ["BI", "Intersection"], category: "Boolean",
    summary: "Boolean intersection of two solids",
    prompt: "BooleanIntersection — select two solids, press Enter/Space",
  }),
  c({
    name: "SlicePlane", aliases: ["splitplane", "slice"], category: "Solid",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),

  // ---- File ----
  c({
    name: "Import", aliases: ["Imp"], category: "File",
  }),
  c({
    name: "ExportSTEP", aliases: ["Export"], category: "File",
  }),
  c({name:"ExportSelected",aliases:[],category:"File",summary:"Export selected native model objects"
  }),
  c({name:"ExportIFC",aliases:["ExportIFC4"],category:"File",summary:"Export native IFC4 geometry"
  }),
  c({
    name: "ExportIGES", aliases: ["ExportIges"], category: "File",
  }),
  c({
    name: "ExportOBJ", aliases: [], category: "File",
  }),
  c({
    name: "ExportSTL", aliases: [], category: "File",
  }),
  c({
    name: "ExportDXF", aliases: ["ExportDxf"], category: "File",
  }),
  c({
    name: "ExportCAD", aliases: ["ExportDXF", "CADExport", "DXFExport", "导出CAD"], category: "File",
  }),
  c({
    name: "ExportSKP", aliases: ["ExportSketchUp", "SKPExport", "导出SKP"], category: "File",
    options: [opt("Format", "string", "vff"), opt("SelectedOnly", "bool", "false"), opt("TessellateExact", "bool", "false")],
  }),
  c({
    name: "ExportGLTF", aliases: ["ExportGltf"], category: "File",
  }),
  c({
    name: "ExportGLB", aliases: ["ExportGlb"], category: "File",
  }),
  c({
    name: "ExportPLY", aliases: ["ExportPly"], category: "File",
  }),
  c({
    name: "ExportSVG", aliases: ["ExportSvg"], category: "File",
  }),
  c({
    name: "ExportPDF", aliases: ["ExportPdf"], category: "File",
  }),
  c({
    name: "Export3DM", aliases: ["Export3dm"], category: "File",
  }),
  c({
    name: "ImportDXF", aliases: ["ImportDxf"], category: "File",
  }),
  c({
    name: "ImportCAD", aliases: ["ImportDXF", "CADImport", "DXFImport", "导入CAD"], category: "File",
  }),
  c({
    name: "ImportSKP", aliases: ["ImportSketchUp", "SKPImport", "导入SKP"], category: "File",
  }),
  c({
    name: "ImportPLY", aliases: ["ImportPly"], category: "File",
  }),
  c({
    name: "Options", aliases: ["Opt", "Preferences", "Settings", "op", "Graphics", "高级显示"], category: "File",
    shortcut: "Ctrl+,",
  }),
  c({
    name: "ViewCaptureToFile", aliases: ["Capture", "Screenshot", "RenderPNG"], category: "File",
  }),

  // ---- Selection & Visibility ----
  c({
    name: "SelAll", aliases: ["Sel"], category: "Select",
  }),
  c({
    name: "SelNone", aliases: [], category: "Select",
  }),
  c({
    name: "SelLast", aliases: ["ss"], category: "Select",
  }),
  c({
    name: "InvertSubObjects", aliases: [], category: "Select",
  }),
  c({
    name: "Invert", aliases: ["Inv"], category: "Select",
  }),
  c({
    name: "SelCrv", aliases: [], category: "Select",
  }),
  c({
    name: "SelSrf", aliases: [], category: "Select",
  }),
  c({
    name: "SelPolysrf", aliases: ["SelPsrf", "选取多重曲面"], category: "Select",
  }),
  c({
    name: "Hide", aliases: ["H"], category: "Visibility",
  }),
  c({
    name: "Show", aliases: [], category: "Visibility",
  }),
  c({
    name: "Isolate", aliases: ["Iso"], category: "Visibility",
  }),
  c({
    name: "Lock", aliases: [], category: "Visibility",
  }),
  c({
    name: "Unlock", aliases: ["UnlockAll"], category: "Visibility",
  }),
  c({
    name: "ShowSelected", aliases: ["shows"], category: "Visibility",
  }),
  c({
    name: "Unisolate", aliases: [], category: "Visibility",
  }),
  c({
    name: "LayIso", aliases: ["IsolateLayer", "LayerIsolate", "隔离图层"], category: "Visibility",
  }),
  c({
    name: "LayUniso", aliases: ["UnisolateLayer", "LayerUnisolate", "取消隔离"], category: "Visibility",
  }),
  c({
    name: "UnlockSelected", aliases: ["unls"], category: "Visibility",
  }),
  c({
    name: "HideSwap", aliases: [], category: "Visibility",
  }),
  c({
    name: "LockSwap", aliases: [], category: "Visibility",
  }),

  // ---- Rhino 6 selection filters ----
  c({
    name: "SelPrev", aliases: ["SelPrevious"], category: "Select",
  }),
  c({
    name: "SelPt", aliases: ["SelPoint"], category: "Select",
  }),
  c({
    name: "SelOpenCrv", aliases: ["SelOpenCurve"], category: "Select",
  }),
  c({
    name: "SelClosedCrv", aliases: ["SelClosedCurve"], category: "Select",
  }),
  c({
    name: "SelLine", aliases: [], category: "Select",
  }),
  c({
    name: "SelPolyline", aliases: [], category: "Select",
  }),
  c({
    name: "SelOpenPolysrf", aliases: ["SelOpenPsrf"], category: "Select",
  }),
  c({
    name: "SelClosedPolysrf", aliases: ["SelClosedPsrf"], category: "Select",
  }),
  c({
    name: "SelMesh", aliases: [], category: "Select",
  }),
  c({
    name: "SelLayer", aliases: ["选择图层"], category: "Select",
    options: [opt("Layer", "string", "Default")],
  }),
  c({
    name: "SelColor", aliases: [], category: "Select",
    options: [opt("r", "number", "170"), opt("g", "number", "175"), opt("b", "number", "182")],
  }),
  c({
    name: "SelName", aliases: [], category: "Select",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelDup", aliases: ["SelDuplicate"], category: "Select",
  }),
  c({
    name: "SelShortCrv", aliases: ["SelShortCurve"], category: "Select",
    options: [opt("Length", "number", "5")],
  }),
  c({
    name: "SelSmall", aliases: [], category: "Select",
    options: [opt("Size", "number", "5")],
  }),
  c({
    name: "SelVisible", aliases: [], category: "Select",
  }),

  // ---- Groups ----
  c({
    name: "Group", aliases: ["G", "gg"], category: "Group",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "Ungroup", aliases: ["UG"], category: "Group",
  }),
  c({
    name: "AddToGroup", aliases: [], category: "Group",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "RemoveFromGroup", aliases: [], category: "Group",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelGroup", aliases: [], category: "Group",
    options: [opt("Name", "string", "")],
  }),

  // ---- Block instances ----
  c({
    name: "Block", aliases: ["BlockDefine"], category: "Block",
    options: [opt("Name", "string", ""), opt("BasePoint", "vec3", "0,0,0")],
  }),
  c({
    name: "Insert", aliases: ["InsertBlock"], category: "Block",
    options: [
      opt("Name", "string", ""),
      opt("Point", "vec3", "0,0,0"),
      opt("Scale", "number", "1"),
      opt("Members", "string", "Separate", "Linked instance members"),
      opt("Angle", "number", "0"),
    ],
  }),
  c({
    name: "ExplodeBlock", aliases: [], category: "Block",
  }),
  c({
    name: "BlockManager", aliases: ["Blocks"], category: "Block",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelBlockInstance", aliases: ["SelBlock"], category: "Block",
  }),

  // ---- Construction plane (CPlane) ----
  c({
    name: "CPlaneWorldTop", aliases: ["CPlaneTop"], category: "CPlane",
  }),
  c({
    name: "CPlaneWorldFront", aliases: ["CPlaneFront"], category: "CPlane",
  }),
  c({
    name: "CPlaneWorldRight", aliases: ["CPlaneRight"], category: "CPlane",
  }),
  c({
    name: "CPlane3Pt", aliases: ["CPlane3Points"], category: "CPlane",
    options: [opt("Origin", "vec3", "0,0,0"), opt("XPoint", "vec3", "1,0,0"), opt("YPoint", "vec3", "0,1,0")],
  }),
  c({
    name: "CPlaneOrigin", aliases: [], category: "CPlane",
    options: [opt("Point", "vec3", "0,0,0")],
  }),
  c({
    name: "CPlaneObject", aliases: [], category: "CPlane",
  }),
  c({
    name: "CPlanePrevious", aliases: ["CPlanePrev"], category: "CPlane",
  }),
  c({
    name: "CPlaneNext", aliases: [], category: "CPlane",
  }),
  c({
    name: "NamedCPlane", aliases: ["NCPlane"], category: "CPlane",
    options: [opt("Name", "string", ""), opt("Action", "string", "")],
  }),

  // ---- History ----
  c({
    name: "RecordHistory", aliases: ["History"],
    category: "Edit",
  }),
  c({
    name: "PurgeHistory", aliases: [],
    category: "Edit",
  }),

  // ---- Analysis ----
  c({
    name: "What", aliases: [], category: "Analysis",
  }),
  c({
    name: "Distance", aliases: ["Dist"], category: "Analysis",
  }),
  c({
    name: "BoundingBox", aliases: ["BBox"], category: "Analysis",
  }),
  c({
    name: "Volume", aliases: ["Vol"], category: "Analysis",
  }),
  c({
    name: "Area", aliases: [], category: "Analysis",
  }),
  c({
    name: "Length", aliases: ["Len"], category: "Analysis",
  }),
  c({
    name: "Angle", aliases: [], category: "Analysis",
  }),
  c({
    name: "AreaCentroid", aliases: [], category: "Analysis",
  }),
  c({
    name: "VolumeCentroid", aliases: [], category: "Analysis",
  }),
  c({
    name: "Check", aliases: [], category: "Analysis",
  }),
  c({
    name: "ShowEdges", aliases: [], category: "Analysis",
    options: [opt("Mode", "string", "toggle")],
  }),
  c({
    name: "Zebra", aliases: [], category: "Analysis",
    summary:"Inspect reflected stripes on visible surfaces",options:[],
  }),
  c({
    name: "EMap", aliases: [], category: "Analysis",
    options: [opt("Grid", "number", "24")],
  }),
  c({
    name: "DraftAngle", aliases: [], category: "Analysis",
    options: [opt("Direction", "vec3", "0,0,1"), opt("MinAngle", "number", "-10"), opt("MaxAngle", "number", "10")],
  }),
  c({
    name: "CurvatureGraph", aliases: ["COn"], category: "Analysis",
    options: [opt("Scale", "number", "1")],
  }),
  c({
    name: "Dir", aliases: [], category: "Analysis",
    options: [opt("Flip", "bool", "false")],
  }),
  c({
    name: "Weld", aliases: [], category: "Edit",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "Unweld", aliases: [], category: "Edit",
  }),
  c({
    name: "ReduceMesh", aliases: [], category: "Edit",
    options: [opt("Percentage", "number", "50")],
  }),
  c({
    name: "FillMeshHoles", aliases: ["FillHole"], category: "Edit",
    options: [opt("MaxEdges", "number", "1024")],
  }),
  c({
    name: "RepairMesh", aliases: [], category: "Edit",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "Help", aliases: [], category: "Analysis",
  }),

  // ---- View ----
  c({
    name: "ZoomExtents", aliases: ["ZE", "ZEA"], category: "View",
  }),
  c({
    name: "ZoomSelected", aliases: ["ZS", "ZSA", "zz"], category: "View",
  }),
  c({
    name: "Zoom",
    aliases: ["Z"],
    category: "View",
  }),
  c({
    name: "ZoomTarget",
    aliases: ["ZT"],
    category: "View",
  }),
  c({
    name: "DisplayModes",
    aliases: ["DisplayAttrsMgr"],
    category: "Display",
  }),
  c({
    name: "Planar",
    aliases: ["P"],
    category: "Edit",
  }),
  c({
    name: "Snap",
    aliases: ["S"],
    category: "Display",
  }),
  c({
    name: "SelWindow",
    aliases: ["W"],
    category: "Select",
  }),
  c({
    name: "4View", aliases: ["FourView"], category: "View",
  }),
  c({
    name: "Top", aliases: [], category: "View",
  }),
  c({
    name: "Front", aliases: [], category: "View",
  }),
  c({
    name: "Right", aliases: [], category: "View",
  }),
  c({
    name: "Perspective", aliases: [], category: "View",
  }),
  c({
    name: "Bottom", aliases: [], category: "View",
  }),
  c({
    name: "Back", aliases: [], category: "View",
  }),
  c({
    name: "Left", aliases: [], category: "View",
  }),
  c({
    name: "Isometric", aliases: [], category: "View",
  }),
  c({
    name: "ClippingPlane", aliases: ["clip", "sectioncut"], category: "View",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  // ---- Rhino 8 ClippingSections / ClippingDrawings & AutoCPlane (R8-1B) ----
  c({
    name: "ShrinkWrap", aliases: ["Shrinkwrap"], category: "Solid",
    options: [opt("EdgeLength", "number", "0"), opt("Offset", "number", "0")],
  }),
  c({
    name: "ClippingSections", aliases: ["ClippingSection"], category: "View",
    options: [
      opt("Origin", "vec3", "0,0,0"),
      opt("Point", "vec3", "0,0,0"),
      opt("Normal", "vec3", "0,0,1"),
      opt("Axis", "string", "z"),
      opt("Position", "number", "0"),
      opt("Flip", "bool", "false"),
      opt("Name", "string", ""),
    ],
  }),
  c({
    name: "ClippingDrawings", aliases: ["ClippingDrawing"], category: "Drafting",
  }),
  c({
    name: "ExtractClippingSections", aliases: ["ExtractClippingSection"], category: "Drafting",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "ExtractClippingSlices", aliases: ["ExtractClippingSlice"], category: "Drafting",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "UpdateClippingDrawings", aliases: ["UpdateClippingDrawing"], category: "Drafting",
  }),
  c({
    name: "ClearClippingSections", aliases: ["ClearClippingSection"], category: "View",
  }),
  c({
    name: "SaveClippingSectionViews", aliases: ["SaveClippingSectionView"], category: "View",
  }),
  c({
    name: "SaveClippingSectionCPlanes", aliases: ["SaveClippingSectionCPlane"], category: "CPlane",
  }),
  c({
    name: "ViewClippingSections", aliases: ["ViewClippingSection"], category: "View",
    options: [opt("Name", "string", ""), opt("Visible", "string", "")],
  }),
  c({
    name: "AutoCPlane", aliases: ["AutoCPl"], category: "CPlane",
    options: [opt("FaceIndex", "number", "-1")],
  }),
  c({
    name: "SelClippingPlane", aliases: ["SelClippingSections", "SelSection"], category: "Select",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "Turntable", aliases: ["orbit", "spin"], category: "View",
    options: [opt("Speed", "number", "30")],
  }),
  c({
    name: "NamedView", aliases: ["nv", "views", "bookmark"], category: "View",
  }),

  // ---- Display & modeling aids ----
  c({
    name: "Shaded", aliases: [], category: "Display",
  }),
  c({
    name: "Wireframe", aliases: [], category: "Display",
  }),
  c({
    name: "Ghosted", aliases: [], category: "Display",
  }),
  c({
    name: "XRay", aliases: [], category: "Display",
  }),
  c({
    name: "Rendered", aliases: [], category: "Display",
  }),
  c({
    name: "Arctic", aliases: ["WhiteModel"], category: "Display",
  }),
  c({
    name: "Technical", aliases: ["Tech"], category: "Display",
  }),
  c({
    name: "Pen", aliases: ["Sketch"], category: "Display",
  }),
  c({
    name: "Artistic", aliases: ["ArtisticModel"], category: "Display",
  }),
  c({
    name: "Monochrome", aliases: ["Mono"], category: "Display",
  }),

  // ---- Wave R9-1B: Rhino 9 Concept / TomoAI / V9 commands ----
  c({
    name: "Concept", aliases: ["ConceptModel"], category: "Display",
  }),
  c({
    name: "GlobalEdgeContinuity", aliases: ["EdgeContinuity"], category: "Analysis",
    options: [opt("Angle", "number", "30"), opt("Tolerance", "number", "0.5")],
  }),
  c({
    name: "Elmo", aliases: ["ElmoEdgeLoop"], category: "SubD",
    options: [opt("FaceIndex", "number", "-1"), opt("Delta", "vec3", "0,0,1"), opt("Distance", "number", "1")],
  }),
  c({
    name: "InflateCrv", aliases: ["InflateCurve"], category: "Curve",
    options: [opt("Distance", "number", "1"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "StretchCrv", aliases: ["StretchCurve"], category: "Curve",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Axis", "vec3", "1,0,0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "BatchRenderNamedViews", aliases: ["BatchRender"], category: "Render",
    options: [opt("Prefix", "string", "tomo3d"), opt("Scale", "number", "1")],
  }),
  c({
    name: "TomoAI", aliases: ["AI", "Tomo3DAI", "Tomo", "图谋AI"], category: "AI",
    options: [opt("Prompt", "string", "")],
  }),
  c({
    name: "FillSubD", aliases: ["FillSubDs"], category: "SubD",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "SoftTransformSrf", aliases: ["SoftTransformSurface"], category: "SubD",
    options: [
      opt("Center", "vec3", "0,0,5"),
      opt("Delta", "vec3", "0,0,5"),
      opt("Radius", "number", "10"),
    ],
  }),
  // ---- Rhino 6 scene lights ----
  c({
    name: "PointLight", aliases: ["PtLight"], category: "Render",
    options: [
      opt("Position", "vec3", "0,0,30"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "1.2"),
      opt("Distance", "number", "0"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "false"),
      opt("Name", "string", ""),
    ],
    interactive: true,
  }),
  c({
    name: "Spotlight", aliases: ["Spot"], category: "Render",
    options: [
      opt("Position", "vec3", "0,-20,40"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#fff2df"),
      opt("Intensity", "number", "2"),
      opt("Distance", "number", "0"),
      opt("Angle", "number", "35"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "true"),
      opt("Name", "string", ""),
    ],
    interactive: true,
  }),
  c({
    name: "DirectionalLight", aliases: ["DirLight", "SunLight"], category: "Render",
    options: [
      opt("Position", "vec3", "40,-30,60"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "2.2"),
      opt("Distance", "number", "0"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "true"),
      opt("Name", "string", ""),
    ],
    interactive: true,
  }),
  c({
    name: "LinearLight", aliases: ["LineLight"], category: "Render",
    options: [
      opt("Position", "vec3", "0,-15,35"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "2"),
      opt("Distance", "number", "24"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "false"),
      { ...opt("Width", "number", ""), explicitOnly: true },
      { ...opt("Height", "number", ""), explicitOnly: true },
      { ...opt("Up", "vec3", ""), explicitOnly: true },
      opt("Name", "string", ""),
    ],
    interactive: true,
  }),
  c({
    name: "RectangularLight", aliases: ["RectLight", "AreaLight"], category: "Render",
    options: [
      opt("Position", "vec3", "0,-15,35"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "2"),
      opt("Distance", "number", "24"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "false"),
      { ...opt("Width", "number", ""), explicitOnly: true },
      { ...opt("Height", "number", ""), explicitOnly: true },
      { ...opt("Up", "vec3", ""), explicitOnly: true },
      opt("Name", "string", ""),
    ],
    interactive: true,
  }),
  c({
    name: "Lights", aliases: ["LightList"], category: "Render",
  }),
  c({
    name: "SelLight", aliases: ["SelectLight"], category: "Render",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "ClearLights", aliases: ["DeleteLights"], category: "Render",
  }),
  ...["ShowLights","UnlockLights"].map(name=>c({name,aliases:[],category:"Render",options:[opt("Name","string","")]})),
  // ---- Rhino 6 UV texture mapping ----
  c({
    name: "ApplyBoxMapping", aliases: ["BoxMapping"], category: "Render",
  }),
  c({
    name: "ApplyPlanarMapping", aliases: ["PlanarMapping"], category: "Render",
  }),
  c({
    name: "ApplyCylindricalMapping", aliases: ["CylindricalMapping"], category: "Render",
  }),
  c({
    name: "ApplySphericalMapping", aliases: ["SphericalMapping"], category: "Render",
  }),
  c({
    name: "ApplySurfaceMapping", aliases: ["SurfaceMapping"], category: "Render",
  }),
  c({
    name: "MappingWidget", aliases: ["ShowMappingWidget"], category: "Render",
  }),
  c({
    name: "MappingWidgetOff", aliases: ["HideMappingWidget"], category: "Render",
  }),
  c({
    name: "ClearMapping", aliases: ["RemoveMapping"], category: "Render",
  }),
  c({
    name: "Sun", aliases: ["SunStudy", "RenderSettings"], category: "Display",
  }),
  c({name:"Clouds",aliases:["CloudSettings"],category:"Render",summary:"Set procedural cloud cover, height and appearance.",prompt:"Clouds: adjust the sky settings."}),
  c({name:"Wind",aliases:["WindSettings"],category:"Render",summary:"Set cloud motion speed and direction.",prompt:"Wind: adjust cloud movement."}),
  c({
    name: "Grid", aliases: [], category: "Display",
  }),
  c({
    name: "Ortho", aliases: ["O"], category: "Display",
  }),
  c({
    name: "Osnap", aliases: [], category: "Display",
  }),
  c({
    name: "Gumball", aliases: [], category: "Display",
  }),
  c({
    name: "SetMaterial", aliases: ["pbr", "material"], category: "Render",
    options: [
      opt("r", "number", "0.8"),
      opt("g", "number", "0.8"),
      opt("b", "number", "0.8"),
      opt("opacity", "number", "1"),
      opt("roughness", "number", "0.4"),
      opt("metalness", "number", "0"),
    ],
  }),

  // ---- Drafting ----
  c({name:"DimStyle",aliases:["DimensionSettings"],category:"Drafting",options:[]}),
  c({name:"DimContinue",aliases:["ContinuousDimension","DimChain"],category:"Drafting",options:[opt("Direction","string","Auto")],interactive:true}),
  c({
    name: "Dim", aliases: ["Dimension"], category: "Drafting",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0"), opt("Gap", "number", "2")],
    interactive: true,
  }),
  c({
    name: "DimAligned", aliases: ["DimAli"], category: "Drafting",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,5,0"), opt("Gap", "number", "2")],
    interactive: true,
  }),
  c({
    name: "DimRotated", aliases: ["DimRot"], category: "Drafting",
    options: [
      opt("From", "vec3", "0,0,0"),
      opt("To", "vec3", "10,5,0"),
      opt("Angle", "number", "0"),
      opt("Gap", "number", "2"),
    ],
  }),
  c({
    name: "DimAngle", aliases: ["DimAng"], category: "Drafting",
    options: [
      opt("Vertex", "vec3", "0,0,0"),
      opt("Point1", "vec3", "10,0,0"),
      opt("Point2", "vec3", "0,10,0"),
    ],
    interactive: true,
  }),
  c({
    name: "DimRadius", aliases: ["DimRad"], category: "Drafting",
    options: [opt("Center", "vec3", "0,0,0"), opt("Point", "vec3", "5,0,0")],
  }),
  c({
    name: "DimDiameter", aliases: ["DimDia"], category: "Drafting",
    options: [
      opt("Center", "vec3", "0,0,0"),
      opt("Point1", "vec3", "-5,0,0"),
      opt("Point2", "vec3", "5,0,0"),
    ],
  }),
  c({
    name: "DimOrdinate", aliases: ["DimOrd"], category: "Drafting",
    options: [opt("Axis", "string", "x"), opt("Coordinate", "number", "10")],
  }),
  c({
    name: "DimArea", aliases: ["DimA"], category: "Drafting",
  }),
  c({
    name: "DimVolume", aliases: ["DimV"], category: "Drafting",
  }),
  c({
    name: "DimCurveLength", aliases: ["DimLen"], category: "Drafting",
  }),
  c({
    name: "Leader", aliases: ["Ldr"], category: "Drafting",
    options: [opt("Point", "vec3", "0,0,0"), opt("Text", "string", "Note")],
    interactive: true,
  }),
  c({
    name: "Text", aliases: ["Txt"], category: "Drafting",
    options: [
      opt("Point", "vec3", "0,0,0"),
      opt("Text", "string", "Text"),
      opt("Height", "number", "1"),
    ],
    interactive: true,
  }),
  c({
    name: "Dot", aliases: ["Dt"], category: "Drafting",
    options: [{ ...opt("Point", "vec3", ""), explicitOnly: true }, opt("Text", "string", ""), opt("Radius", "number", "0.25")],
    interactive: true,
  }),
  c({
    name: "Hatch", aliases: ["Ht"], category: "Drafting",
    options: [
      opt("Spacing", "number", "1"),
      opt("Angle", "number", "45"),
      opt("Cross", "bool", "false"),
    ],
  }),
  c({
    name: "HatchScale", aliases: ["HS"], category: "Drafting",
    options: [opt("Scale", "number", "2")],
  }),
  c({
    name: "Centermark", aliases: ["Cmark"], category: "Drafting",
    options: [
      opt("Center", "vec3", "0,0,0"),
      opt("Radius", "number", "2"),
      opt("LineLength", "number", "3"),
    ],
  }),
  c({
    name: "RevCloud", aliases: ["RevC"], category: "Drafting",
    options: [
      opt("From", "vec3", "0,0,0"),
      opt("To", "vec3", "20,10,0"),
      opt("Convex", "bool", "true"),
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
    ],
  }),
  c({
    name: "Make2D", aliases: ["M2D"], category: "Drafting",
    options: [opt("View", "string", "top"), opt("IncludeHidden", "bool", "false")],
  }),
  c({
    name: "Contour", aliases: ["Ctr"], category: "Drafting",
    options: [opt("Spacing", "number", "1"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "Section", aliases: ["Sect"], category: "Drafting",
    options: [opt("Origin", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "Silhouette", aliases: ["Sil"], category: "Drafting",
    options: [opt("Direction", "vec3", "0,0,-1")],
  }),
  c({
    name: "Layout", aliases: ["Lay"], category: "Drafting",
    options: [opt("PaperSize", "string", "A3")],
  }),
  c({
    name: "Detail", aliases: ["Det"], category: "Drafting",
    options: [opt("View", "string", "top"), opt("Scale", "number", "100")],
  }),
  c({
    name: "LayoutProperties", aliases: ["LayProps"], category: "Drafting",
  }),
  c({
    name: "PrintPreview", aliases: ["Print"], category: "Drafting",
  }),
  c({
    name: "SelDim", aliases: ["SelDims"], category: "Drafting",
  }),
  c({
    name: "SelDot", aliases: ["SelDots"], category: "Drafting",
  }),
  c({
    name: "SelText", aliases: ["SelTxt"], category: "Drafting",
  }),
  c({
    name: "SelHatch", aliases: ["SelHatches"], category: "Drafting",
  }),
  c({
    name: "SelLeader", aliases: ["SelLeaders"], category: "Drafting",
  }),
  c({
    name: "ClearAnnotations", aliases: ["ClearAnnots"], category: "Drafting",
  }),

  // ---- Blueprint ----
  c({
    name: "Build", aliases: ["Compile", "B"], category: "Blueprint",
    shortcut: "Ctrl+B",
  }),
  c({
    name: "Grasshopper", aliases: ["Blueprint", "gh"], category: "Blueprint",
  }),

  // ---- Wave R6-7B: Rhino 6.0 Curves, Surfaces & Holes (gapFillR67.ts) ----
  c({ name: "Catenary", aliases: [], category: "Curve", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "20,0,0"), opt("Sag", "number", "3"), opt("Segments", "number", "33")] }),
  c({ name: "Parabola", aliases: [], category: "Curve", options: [opt("Center", "vec3", "0,0,0"), opt("Span", "number", "20"), opt("Height", "number", "8"), opt("Axis", "vec3", "1,0,0")] }),
  c({ name: "Parabola3Pt", aliases: [], category: "Curve", options: [opt("Point1", "vec3", "-10,0,0"), opt("Point2", "vec3", "0,0,8"), opt("Point3", "vec3", "10,0,0")] }),
  c({ name: "Hyperbola", aliases: [], category: "Curve", options: [opt("Center", "vec3", "0,0,0"), opt("A", "number", "5"), opt("B", "number", "3"), opt("Axis", "vec3", "1,0,0")] }),
  c({ name: "CurveThroughPt", aliases: ["CrvThroughPt"], category: "Curve", options: [opt("Points", "string", "")] }),
  c({ name: "CurveThroughPolyline", aliases: ["CrvThroughPolyline"], category: "Curve", options: [opt("Points", "string", "")] }),
  c({ name: "ArcBlend", aliases: [], category: "Curve", options: [opt("Radius", "number", "4")] }),
  c({ name: "Connect", aliases: [], category: "Curve", options: [opt("Mode", "string", "smooth"), opt("From", "vec3", "-10,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "ContinueCurve", aliases: [], category: "Curve", options: [opt("Length", "number", "5"), opt("Segments", "number", "8")] }),
  c({ name: "ContinueInterpCrv", aliases: ["ContinueInterpCurve"], category: "Curve", options: [opt("Length", "number", "5"), opt("Segments", "number", "8")] }),
  c({ name: "Fair", aliases: ["FairCrv"], category: "Curve", options: [opt("Iterations", "number", "2")] }),
  c({ name: "FitCrv", aliases: ["FitCurve"], category: "Curve", options: [opt("Count", "number", "24"), opt("Iterations", "number", "1")] }),
  c({ name: "CurveBoolean", aliases: ["CrvBoolean"], category: "Boolean", options: [opt("Operation", "string", "Difference")] }),
  c({ name: "CrvSeam", aliases: [], category: "Curve", options: [opt("Index", "number", "1")] }),
  c({ name: "CrvStart", aliases: [], category: "Curve", options: [] }),
  c({ name: "CrvEnd", aliases: [], category: "Curve", options: [] }),
  c({ name: "ExtractPt", aliases: [], category: "Curve", options: [opt("Index", "number", "0")] }),
  c({ name: "PointCloud", aliases: [], category: "Curve", options: [opt("MaxPoints", "number", "1500"), opt("Size", "number", "0.3")] }),
  c({ name: "PointGrid", aliases: [], category: "Curve", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("CountX", "number", "9"), opt("CountY", "number", "9")] }),
  c({ name: "DupBorder", aliases: [], category: "Curve", options: [] }),
  c({ name: "DupEdge", aliases: [], category: "Curve", options: [opt("EdgeIndex", "number", "0")] }),
  c({ name: "DupFaceBorder", aliases: [], category: "Curve", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "DupMeshEdge", aliases: [], category: "Curve", options: [] }),
  c({ name: "MeshOutline", aliases: [], category: "Curve", options: [] }),
  c({ name: "CreateUVCrv", aliases: ["CreateUVCurve"], category: "Curve", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "ApplyCrv", aliases: ["ApplyCurve"], category: "Curve", options: [] }),
  c({ name: "InsertControlPoint", aliases: [], category: "Curve", options: [opt("Index", "number", "1")] }),
  c({ name: "InsertKink", aliases: [], category: "Curve", options: [opt("Index", "number", "1")] }),
  c({ name: "RemoveKnot", aliases: [], category: "Curve", options: [opt("Index", "number", "1"), opt("Count", "number", "1")] }),
  c({ name: "EndBulge", aliases: [], category: "Curve", options: [opt("Distance", "number", "1"), opt("AtEnd", "bool", "true")] }),
  c({ name: "ConvertToSingleSpans", aliases: [], category: "Curve", options: [opt("SegmentsPerSpan", "number", "4")] }),
  c({ name: "MakeUniform", aliases: [], category: "Curve", options: [opt("Count", "number", "24")] }),
  c({ name: "MakePeriodic", aliases: [], category: "Curve", options: [] }),
  c({ name: "MakeNonPeriodic", aliases: [], category: "Curve", options: [] }),
  c({ name: "MatchCrvDir", aliases: ["MatchCurveDir"], category: "Curve", options: [] }),
  c({ name: "DeleteSubCrv", aliases: ["Break"], category: "Curve", options: [opt("StartIndex", "number", "1"), opt("EndIndex", "number", "2")] }),
  c({ name: "ExtractSubCrv", aliases: [], category: "Curve", options: [opt("Parameter0", "number", "0.25"), opt("Parameter1", "number", "0.75"), opt("Segments", "number", "24")] }),
  c({ name: "Ribbon", aliases: [], category: "Solid", options: [opt("Width", "number", "2"), opt("Segments", "number", "32")] }),
  c({ name: "RibbonOffset", aliases: [], category: "Curve", options: [opt("Distance", "number", "2")] }),
  c({ name: "SrfPtGrid", aliases: [], category: "Solid", options: [opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"), opt("Rows", "number", "0"), opt("Samples", "number", "6")] }),
  c({ name: "SrfControlPtGrid", aliases: [], category: "Solid", options: [opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"), opt("Rows", "number", "0"), opt("Samples", "number", "8")] }),
  c({ name: "DevLoft", aliases: [], category: "Solid", options: [opt("Segments", "number", "32"), opt("Closed", "bool", "false")] }),
  c({ name: "Drape", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Spacing", "number", "2")] }),
  c({ name: "DrapePt", aliases: [], category: "Solid", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Heightfield", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "30"), opt("Depth", "number", "30"), opt("Amplitude", "number", "4"), opt("Resolution", "number", "25")] }),
  c({ name: "Paraboloid", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("RadiusX", "number", "12"), opt("RadiusY", "number", "12"), opt("Height", "number", "6"), opt("Resolution", "number", "24")] }),
  c({ name: "TruncatedPyramid", aliases: ["TruncatedPyr"], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "16"), opt("Depth", "number", "16"), opt("TopWidth", "number", "8"), opt("Height", "number", "10")] }),
  c({ name: "ExtrudeSrf", aliases: [], category: "Solid", }),
  c({ name: "ExtrudeSrfTapered", aliases: [], category: "Solid", options: [opt("Height", "number", "10"), opt("TopScale", "number", "0.5"), opt("Direction", "vec3", "0,0,1"), opt("Steps", "number", "4")] }),
  c({ name: "ExtrudeSrfToPoint", aliases: [], category: "Solid", options: [opt("Point", "vec3", "0,0,20"), opt("Steps", "number", "4")] }),
  c({ name: "ExtrudeSrfAlongCrv", aliases: [], category: "Solid", options: [opt("Height", "number", "10"), opt("Steps", "number", "12")] }),
  c({ name: "ExtrudeCrvAlongCrv", aliases: [], category: "Solid", options: [opt("Steps", "number", "24"), opt("Height", "number", "12")] }),
  c({ name: "ConnectSrf", aliases: [], category: "Solid", options: [opt("Segments", "number", "32")] }),
  c({ name: "MergeSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "MatchSrf", aliases: [], category: "Solid", options: [opt("Strength", "number", "1")] }),
  c({ name: "FitSrf", aliases: [], category: "Solid", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "FlattenSrf", aliases: [], category: "Solid", options: [opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "FilletSrfCrv", aliases: [], category: "Solid", options: [opt("Radius", "number", "1"), opt("Segments", "number", "32")] }),
  c({ name: "FilletSrfToRail", aliases: [], category: "Solid", options: [opt("Radius", "number", "1"), opt("Segments", "number", "32")] }),
  c({ name: "BlendEdge", aliases: [], category: "Solid", options: [opt("Radius", "number", "0.5"), opt("Angle", "number", "35")] }),
  c({ name: "CreateSolid", aliases: [], category: "Solid", options: [] }),
  c({ name: "CutPlane", aliases: [], category: "Solid", options: [opt("Point", "vec3", "0,0,5"), opt("Normal", "vec3", "0,0,1"), opt("KeepSide", "string", "positive")] }),
  c({ name: "RoundHole", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Depth", "number", "10"), opt("Axis", "vec3", "0,0,1")] }),
  c({ name: "PlaceHole", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Depth", "number", "10"), opt("Axis", "vec3", "0,0,1")] }),
  c({ name: "ArrayHole", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Count", "number", "3"), opt("Step", "vec3", "6,0,0"), opt("Depth", "number", "10")] }),
  c({ name: "ArrayHolePolar", aliases: ["ArrayPolarHole"], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Distance", "number", "10"), opt("Count", "number", "6"), opt("Depth", "number", "10")] }),
  c({ name: "MoveHole", aliases: [], category: "Solid", options: [opt("Delta", "vec3", "5,0,0")] }),
  c({ name: "CopyHole", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2")] }),
  c({ name: "RotateHole", aliases: [], category: "Solid", options: [opt("Angle", "number", "45"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "RevolvedHole", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("CounterRadius", "number", "3.2"), opt("CounterDepth", "number", "3"), opt("Depth", "number", "10")] }),
  c({ name: "SplitFace", aliases: [], category: "Solid", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "FoldFace", aliases: [], category: "Solid", options: [opt("Angle", "number", "30"), opt("FaceIndex", "number", "-1")] }),
  c({ name: "MergeCoplanarFace", aliases: [], category: "Solid", options: [opt("Angle", "number", "2")] }),
  c({ name: "MoveEdge", aliases: [], category: "Solid", summary: "Move the longest mesh edge by a delta (Rhino 6)", prompt: "MoveEdge options - Delta or press Enter/Space (select a mesh)", options: [opt("Delta", "vec3", "0,0,2")] }),
  c({ name: "MoveUntrimmedFace", aliases: [], category: "Solid", options: [opt("Delta", "vec3", "0,0,2"), opt("FaceIndex", "number", "-1")] }),
  c({ name: "MoveUntrimmedEdge", aliases: [], category: "Solid", options: [opt("Delta", "vec3", "0,0,2")] }),
  c({ name: "UnjoinEdge", aliases: [], category: "Solid", options: [opt("EdgeIndex", "number", "-1")] }),
  c({ name: "UntrimHoles", aliases: [], category: "Solid", options: [] }),
  c({ name: "ZebraOff", aliases: [], category: "Display", options: [] }),
  c({ name: "EMapOff", aliases: [], category: "Display", options: [] }),
  c({ name: "CurvatureAnalysis", aliases: ["CurvAnalysis"], category: "Analysis", options: [opt("Mode","string","Gaussian")] }),
  c({ name: "CurvatureAnalysisOff", aliases: [], category: "Analysis", options: [] }),
  c({ name: "DraftAngleAnalysis", aliases: [], category: "Analysis", options: [] }),
  c({ name: "DraftAngleAnalysisOff", aliases: [], category: "Analysis", options: [] }),
  c({ name: "ThicknessAnalysis", aliases: [], category: "Analysis", options: [] }),
  c({ name: "ThicknessAnalysisOff", aliases: [], category: "Analysis", options: [] }),
  c({ name: "ShowDir", aliases: [], category: "Analysis", options: [opt("Flip", "bool", "false")] }),
  c({ name: "ShowDirOff", aliases: [], category: "Analysis", options: [] }),
  c({ name: "CurvatureGraphOff", aliases: ["COff"], category: "Analysis", options: [] }),
  c({ name: "GCon", aliases: [], category: "Analysis", options: [opt("Tolerance", "number", "0.01")] }),
  c({ name: "EvaluatePt", aliases: [], category: "Analysis", options: [opt("Parameter", "number", "0.5")] }),
  c({ name: "EvaluateUVPt", aliases: [], category: "Analysis", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "Diameter", aliases: ["Dia"], category: "Analysis", options: [] }),
  c({ name: "ClosestPt", aliases: [], category: "Analysis", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "IntersectSelf", aliases: [], category: "Analysis", options: [opt("Size", "number", "0.3")] }),
  c({ name: "IntersectTwoSets", aliases: [], category: "Analysis", options: [opt("Tolerance", "number", "0.05"), opt("Size", "number", "0.3")] }),
  c({ name: "MarkFoci", aliases: [], category: "Analysis", options: [] }),
  c({ name: "LineThroughPt", aliases: [], category: "Curve", options: [opt("Point", "vec3", "0,0,0"), opt("Direction", "vec3", "1,0,0"), opt("Length", "number", "20")] }),

  // ---- Wave R6-8B: Rhino 6.0 Meshes, UDT & OSnap/Modeling Aids (gapFillR68.ts) ----
  // OSnap & modeling aids
  c({ name: "EndSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NearSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PointSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "MidPoint", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CenterSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "IntersectionSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Perpendicular", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PerpendicularFrom", aliases: [], category: "Edit", options: [opt("From", "vec3", "0,0,0"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Tan", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "TangentFrom", aliases: [], category: "Edit", options: [opt("From", "vec3", "0,0,0"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "QuadrantSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "KnotSnap", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Vertex", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "DisableOsnap", aliases: [], category: "Edit", options: [] }),
  c({ name: "NoSnap", aliases: [], category: "Edit", options: [] }),
  c({ name: "ShowOsnap", aliases: [], category: "Edit", options: [] }),
  c({ name: "ProjectOSnap", aliases: [], category: "Edit", options: [opt("PlanePoint", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "SmartTrack", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "OrthoAngle", aliases: [], category: "Edit", options: [opt("Angle", "number", "90")] }),
  c({ name: "SnapSize", aliases: [], category: "Edit", options: [opt("Size", "number", "5"), opt("RadiusPx", "number", "8")] }),
  c({ name: "SnapToLocked", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "false")] }),
  c({ name: "SnapToMeshObject", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "GumballAlignment", aliases: [], category: "Edit", options: [opt("Alignment", "string", "World")] }),
  c({ name: "GumballAutoReset", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "GumballRelocate", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Between", aliases: [], category: "Edit", options: [opt("Point1", "vec3", "0,0,0"), opt("Point2", "vec3", "10,0,0")] }),
  c({ name: "From", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "AlongLine", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0"), opt("Direction", "vec3", "1,0,0"), opt("Length", "number", "20")] }),
  c({ name: "AlongParallel", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0"), opt("Length", "number", "20")] }),
  c({ name: "OnCurve", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OnSurface", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OnPOlySurface", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnCurve", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnSurface", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnPolysurface", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ModelingAids", aliases: [], category: "Edit", options: [opt("GridSnap", "bool", "true"), opt("Ortho", "bool", "false"), opt("Osnap", "bool", "true"), opt("SmartTrack", "bool", "true"), opt("Planar", "bool", "false"), opt("Gumball", "bool", "true")] }),
  c({ name: "InfinitePlane", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "true"), opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Size", "number", "400")] }),
  // UDT & arrays
  c({ name: "Array", aliases: [], category: "Transform", options: [opt("Count", "number", "3"), opt("Step", "vec3", "10,0,0")], interactive: true }),
  c({ name: "ArrayCrvOld", aliases: [], category: "Transform", options: [opt("Count", "number", "4")] }),
  c({ name: "ArrayCrvOnSrf", aliases: [], category: "Transform", options: [opt("Count", "number", "4")] }),
  c({ name: "ArraySrf", aliases: [], category: "Transform", options: [opt("Count", "number", "4")] }),
  c({ name: "BoxEdit", aliases: [], category: "Transform", options: [opt("Center", "vec3", "0,0,0"), opt("ScaleX", "number", "1"), opt("ScaleY", "number", "1"), opt("ScaleZ", "number", "1")] }),
  c({ name: "FlowAlongSrf", aliases: [], category: "Transform", options: [opt("HeightScale", "number", "1")] }),
  c({ name: "Maelstrom", aliases: [], category: "Transform", options: [opt("Center", "vec3", "0,0,0"), opt("Angle", "number", "90"), opt("Radius", "number", "20")] }),
  c({ name: "SoftMove", aliases: [], category: "Transform", options: [opt("Center", "vec3", "0,0,0"), opt("Delta", "vec3", "0,0,3"), opt("Radius", "number", "12")] }),
  c({ name: "SoftEditCrv", aliases: [], category: "Transform", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "SoftEditSrf", aliases: [], category: "Transform", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "ScalePositions", aliases: [], category: "Transform", options: [opt("Center", "vec3", "0,0,0"), opt("ScaleX", "number", "1"), opt("ScaleY", "number", "1"), opt("ScaleZ", "number", "1")] }),
  c({ name: "ScaleByPlane", aliases: [], category: "Transform", options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Factor", "number", "1.5")] }),
  c({ name: "RemapCPlane", aliases: [], category: "CPlane", options: [opt("Origin", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "OrientOncrv", aliases: [], category: "Transform", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OrientOnSrf", aliases: [], category: "Transform", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OrientCrvToEdge", aliases: [], category: "Transform", options: [] }),
  c({ name: "MoveCrv", aliases: [], category: "Transform", options: [opt("Delta", "vec3", "5,0,0")] }),
  c({ name: "FixedLengthCrvEdit", aliases: [], category: "Transform", options: [opt("Length", "number", "20")] }),
  c({ name: "ReleaseFromCage", aliases: [], category: "Edit", options: [] }),
  c({ name: "ExtractOriginalCaptives", aliases: [], category: "Edit", options: [opt("Size", "number", "0.3")] }),
  c({ name: "SelCaptives", aliases: [], category: "Select", options: [] }),
  c({ name: "SelControls", aliases: [], category: "Select", options: [] }),
  c({ name: "MoveUVN", aliases: [], category: "Transform", options: [opt("U", "vec3", "1,0,0"), opt("V", "vec3", "0,1,0"), opt("N", "vec3", "0,0,1"), opt("UDistance", "number", "0"), opt("VDistance", "number", "0"), opt("NDistance", "number", "2")] }),
  c({ name: "MoveUVNOff", aliases: [], category: "Transform", options: [] }),
  // Meshes & analysis
  c({ name: "MeshBox", aliases: [], category: "Solid", options: [opt("Width", "number", "10"), opt("Depth", "number", "10"), opt("Height", "number", "10"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshSphere", aliases: [], category: "Solid", options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0"), opt("SegmentsU", "number", "24"), opt("SegmentsV", "number", "16")] }),
  c({ name: "MeshCylinder", aliases: [], category: "Solid", options: [opt("Radius", "number", "5"), opt("Height", "number", "10"), opt("Segments", "number", "32"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshCone", aliases: [], category: "Solid", options: [opt("Radius", "number", "5"), opt("Height", "number", "10"), opt("Segments", "number", "32"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshTorus", aliases: [], category: "Solid", options: [opt("MajorRadius", "number", "10"), opt("MinorRadius", "number", "3"), opt("SegmentsU", "number", "32"), opt("SegmentsV", "number", "16"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshPlane", aliases: [], category: "Solid", options: [opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshFromPoints", aliases: [], category: "Solid", options: [opt("Points", "string", ""), opt("Rows", "number", "0"), opt("WrapRows", "bool", "false"), opt("WrapCols", "bool", "false")] }),
  c({ name: "MeshBooleanUnion", aliases: [], category: "Boolean", options: [] }),
  c({ name: "MeshBooleanDifference", aliases: [], category: "Boolean", options: [] }),
  c({ name: "MeshBooleanIntersection", aliases: [], category: "Boolean", options: [] }),
  c({ name: "MeshBooleanSplit", aliases: [], category: "Boolean", summary: "Legacy mesh split; no verified closed result is available", prompt: "MeshBooleanSplit is unavailable. No geometry changes.", options: [] }),
  c({ name: "MeshIntersect", aliases: [], category: "Analysis", options: [] }),
  c({ name: "MeshRepair", aliases: [], category: "Edit", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "ExtrudeMesh", aliases: [], category: "Solid", options: [opt("Height", "number", "5"), opt("Direction", "vec3", "0,0,1")] }),
  c({ name: "DeleteFaces", aliases: [], category: "Edit", options: [opt("FaceIndex", "number", "-1"), opt("Count", "number", "1")] }),
  c({ name: "MergeFaces", aliases: [], category: "Solid", options: [opt("Angle", "number", "2")] }),
  c({ name: "CullDegenerateMeshFaces", aliases: [], category: "Edit", options: [opt("MinArea", "number", "0.00000001")] }),
  c({ name: "FillMeshHole", aliases: [], category: "Edit", options: [] }),
  c({ name: "DupMeshHoleBoundary", aliases: [], category: "Edit", options: [] }),
  c({ name: "PatchSingleFace", aliases: [], category: "Edit", options: [] }),
  c({ name: "AlignVertices", aliases: [], category: "Edit", options: [opt("Tolerance", "number", "0.01")] }),
  c({ name: "MatchMeshEdge", aliases: [], category: "Edit", options: [] }),
  c({ name: "CollapseMeshEdge", aliases: [], category: "Edit", options: [opt("Mode", "string", "Shortest"), opt("EdgeIndex", "number", "0")] }),
  c({ name: "CollapseMeshFace", aliases: [], category: "Edit", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "CollapseMeshFacesByArea", aliases: [], category: "Edit", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshFacesByAspectRatio", aliases: [], category: "Edit", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshFacesByEdgeLength", aliases: [], category: "Edit", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshVertex", aliases: [], category: "Edit", options: [opt("VertexIndex", "number", "0"), opt("Mode", "string", "Centroid")] }),
  c({ name: "ExtractMeshFaces", aliases: [], category: "Edit", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractMeshEdges", aliases: [], category: "Edit", options: [opt("BoundaryOnly", "bool", "false")] }),
  c({ name: "ExtractMeshPart", aliases: [], category: "Edit", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractConnectedMeshFaces", aliases: [], category: "Edit", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractDuplicateMeshFaces", aliases: [], category: "Edit", options: [] }),
  c({ name: "ExtractMeshFacesByArea", aliases: [], category: "Edit", options: [opt("MinArea", "number", "0"), opt("MaxArea", "number", "1000000000")] }),
  c({ name: "ExtractMeshFacesByAspectRatio", aliases: [], category: "Edit", options: [opt("MinAspect", "number", "0"), opt("MaxAspect", "number", "1000000000")] }),
  c({ name: "ExtractMeshFacesByDraftAngle", aliases: [], category: "Edit", options: [opt("Direction", "vec3", "0,0,1"), opt("MinAngle", "number", "-90"), opt("MaxAngle", "number", "90")] }),
  c({ name: "ExtractmeshFacesByEdgeLength", aliases: [], category: "Edit", options: [opt("MinLength", "number", "0"), opt("MaxLength", "number", "1000000")] }),
  c({ name: "ExtractBadSrf", aliases: [], category: "Analysis", options: [opt("MinArea", "number", "0.00000001")] }),
  c({ name: "ExtractControlPolygon", aliases: [], category: "Edit", options: [] }),
  c({ name: "ExtractRenderMesh", aliases: [], category: "Edit", options: [] }),
  c({ name: "WeldEdge", aliases: [], category: "Edit", options: [opt("EdgeIndex", "number", "0"), opt("Tolerance", "number", "0.001")] }),
  c({ name: "WeldVertices", aliases: [], category: "Edit", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "UnweldEdge", aliases: [], category: "Edit", options: [opt("EdgeIndex", "number", "0")] }),
  c({ name: "UnweldVertex", aliases: [], category: "Edit", options: [opt("VertexIndex", "number", "0")] }),
  c({ name: "Clash", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Hydrostatics", aliases: [], category: "Analysis", options: [opt("Draft", "number", "0")] }),
  c({ name: "AreaMoments", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Audit", aliases: [], category: "Analysis", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "CheckNewObjects", aliases: [], category: "Analysis", options: [] }),
  c({ name: "ShowEnds", aliases: [], category: "Analysis", options: [opt("Size", "number", "0.3")] }),
  c({ name: "ShowEndsOff", aliases: [], category: "Analysis", options: [] }),
  c({ name: "JoinCopy", aliases: [], category: "Solid", options: [] }),
  c({ name: "JoinEdge", aliases: [], category: "Edit", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Boolean2Objects", aliases: [], category: "Boolean", summary: "Legacy two-object Boolean; no verified closed result is available", prompt: "Boolean2Objects is unavailable. No geometry changes.", options: [] }),
  c({ name: "FlatShade", aliases: [], category: "Display", options: [] }),

  // ---- Wave R6-9A: Rhino 6.0 Workflow, Viewports, Layers, Blocks & Drafting Order (workflowCommandsR69.ts) ----
  // Layers / blocks / selection / history / tools
  c({ name: "ChangeLayer", aliases: [], category: "Visibility", options: [opt("Layer", "string", "Default")] }),
  c({ name: "ChangeToCurrentLayer", aliases: [], category: "Visibility", options: [] }),
  c({ name: "CopyToLayer", aliases: [], category: "Visibility", options: [opt("Layer", "string", "Default")] }),
  c({ name: "DupLayer", aliases: [], category: "Visibility", options: [opt("Source", "string", "Default"), opt("Name", "string", "")] }),
  c({ name: "MatchLayer", aliases: [], category: "Visibility", options: [opt("Layer", "string", "")] }),
  c({ name: "OneLayerOff", aliases: [], category: "Visibility", options: [opt("Layer", "string", "")] }),
  c({ name: "OneLayerOn", aliases: [], category: "Visibility", options: [opt("Layer", "string", "")] }),
  c({ name: "HighlightObjectLayers", aliases: [], category: "Visibility", options: [opt("Layer", "string", "")] }),
  c({ name: "LayerStateManager", aliases: [], category: "Visibility", options: [opt("Action", "string", "List"), opt("Name", "string", "Default")] }),
  c({ name: "MatchProperties", aliases: [], category: "Edit", options: [] }),
  c({ name: "NamedSelections", aliases: [], category: "Select", options: [opt("Action", "string", "List"), opt("Name", "string", "Selection 1")] }),
  c({ name: "BlockEdit", aliases: [], category: "Block", options: [opt("Name", "string", ""), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "BlockResetScale", aliases: [], category: "Block", options: [] }),
  c({ name: "AddObjectsToBlock", aliases: [], category: "Block", options: [opt("Name", "string", "Block 1"), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "CreateUniqueBlock", aliases: [], category: "Block", options: [opt("Name", "string", "Block 1"), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "ExportLinkedBlocks", aliases: [], category: "Block", options: [] }),
  c({ name: "HistoryUpdate", aliases: [], category: "Edit", options: [] }),
  c({ name: "HistoryPurge", aliases: [], category: "Edit", options: [] }),
  c({ name: "InvertPt", aliases: [], category: "Edit", options: [] }),
  c({ name: "HidePt", aliases: [], category: "Visibility", options: [] }),
  c({ name: "PtOffSelected", aliases: [], category: "Visibility", options: [] }),
  c({ name: "IsolateLock", aliases: [], category: "Visibility", options: [] }),
  c({ name: "ModelBasePoint", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NextU", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "PrevU", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "NextV", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "PrevV", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddNextU", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddPrevU", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddNextV", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddPrevV", aliases: [], category: "Edit", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "DocumentProperties", aliases: [], category: "File", options: [] }),
  c({ name: "DocumentPropertiesPage", aliases: [], category: "File", options: [opt("Page", "string", "General")] }),
  c({ name: "OptionsPage", aliases: [], category: "File", options: [opt("Page", "string", "")] }),
  c({ name: "ClearUndo", aliases: [], category: "Edit", options: [] }),
  c({ name: "ClearAllMeshes", aliases: [], category: "Edit", options: [] }),
  c({ name: "ClearAnalysisMeshes", aliases: [], category: "Edit", options: [] }),
  c({ name: "CommandHistory", aliases: [], category: "Edit", options: [] }),
  c({ name: "CommandHelp", aliases: [], category: "Edit", options: [opt("Command", "string", "")] }),
  c({ name: "Commands", aliases: [], category: "Edit", options: [] }),
  c({ name: "AutoSave", aliases: [], category: "File", options: [] }),
  c({ name: "IncrementalSave", aliases: [], category: "File", options: [] }),
  c({ name: "CopyToClipBoard", aliases: [], category: "Edit", options: [] }),
  c({ name: "Paste", aliases: [], category: "Edit", options: [opt("Offset", "vec3", "10,0,0")] }),
  c({ name: "Cut", aliases: [], category: "Edit", options: [] }),
  c({ name: "ExportWithOrigin", aliases: [], category: "File", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ExportBitmaps", aliases: [], category: "File", options: [opt("Count", "number", "1")] }),
  c({ name: "Calc", aliases: [], category: "Edit", options: [opt("Expression", "string", "")] }),
  c({ name: "CalcRPN", aliases: [], category: "Edit", options: [opt("Expression", "string", "")] }),
  c({ name: "Notes", aliases: [], category: "Edit", options: [opt("Text", "string", "")] }),
  c({ name: "MacroEditor", aliases: [], category: "Edit", options: [] }),
  c({ name: "Macros", aliases: [], category: "Edit", options: [opt("Name", "string", ""), opt("Text", "string", "")] }),
  c({ name: "RunPythonScript", aliases: [], category: "Edit", options: [opt("File", "string", "")] }),
  c({ name: "EditScript", aliases: [], category: "Edit", options: [opt("File", "string", "")] }),
  c({ name: "PackageManager", aliases: [], category: "File", options: [opt("Action", "string", "List"), opt("Name", "string", "")] }),
  c({ name: "GrasshopperPlayer", aliases: [], category: "Blueprint", options: [opt("Definition", "string", ""), opt("Enabled", "bool", "true")] }),
  c({ name: "GrasshopperPlugInList", aliases: [], category: "Blueprint", options: [] }),
  c({ name: "EarthAnchorPoint", aliases: [], category: "Drafting", options: [opt("Point", "vec3", "0,0,0"), opt("Latitude", "string", ""), opt("Longitude", "string", "")] }),
  c({ name: "Picture", aliases: [], category: "Drafting", options: [opt("Point", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Height", "number", "12")] }),
  c({ name: "Hyperlink", aliases: [], category: "Drafting", options: [opt("Url", "string", "")] }),
  // Viewports & display controls
  c({ name: "MaxViewport", aliases: [], category: "View", options: [] }),
  c({ name: "CloseViewport", aliases: [], category: "View", options: [] }),
  c({ name: "NewViewport", aliases: [], category: "View", options: [opt("Name", "string", ""), opt("Preset", "string", "perspective")] }),
  c({ name: "NewFloatingViewport", aliases: [], category: "View", options: [opt("Name", "string", ""), opt("Preset", "string", "perspective")] }),
  c({ name: "ToggleFloatingViewport", aliases: [], category: "View", options: [] }),
  c({ name: "SplitViewportHorizontal", aliases: [], category: "View", options: [] }),
  c({ name: "SplitViewportVertical", aliases: [], category: "View", options: [] }),
  c({ name: "SynchronizeViews", aliases: [], category: "View", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "LockViewport", aliases: [], category: "View", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ViewportProperties", aliases: [], category: "View", options: [] }),
  c({ name: "ViewportTabs", aliases: [], category: "View", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "TabVisibility", aliases: [], category: "View", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "OneView", aliases: [], category: "View", options: [] }),
  c({ name: "Pan", aliases: [], category: "View", options: [opt("Delta", "vec3", "10,0,0")] }),
  c({ name: "DollyZoom", aliases: [], category: "View", options: [opt("Distance", "number", "10")] }),
  c({ name: "Lens", aliases: [], category: "View", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "PerspectiveAngle", aliases: [], category: "View", options: [opt("Angle", "number", "39.6")] }),
  c({ name: "PerspectiveMatch", aliases: [], category: "View", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "MoveTargetToObjects", aliases: [], category: "View", options: [] }),
  c({ name: "OrientCameraToSrf", aliases: [], category: "View", options: [] }),
  c({ name: "EnableClippingPlane", aliases: [], category: "Display", options: [opt("Axis", "string", "z"), opt("Position", "number", "18")] }),
  c({ name: "DisableClippingPlane", aliases: [], category: "Display", options: [] }),
  c({ name: "PrintDisplay", aliases: [], category: "Display", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "SetObjectDisplayMode", aliases: [], category: "Display", options: [opt("Mode", "string", "shaded")] }),
  c({ name: "Shade", aliases: [], category: "Display", options: [] }),
  c({ name: "ShadeSelected", aliases: [], category: "Display", options: [] }),
  c({ name: "ViewCaptureToClipboard", aliases: [], category: "Display", options: [] }),
  c({ name: "BackgroundBitmap", aliases: [], category: "Display", options: [opt("File", "string", "")] }),
  c({ name: "MPlane", aliases: [], category: "CPlane", options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "AutoAlignCPlane", aliases: [], category: "CPlane", options: [] }),
  c({ name: "WalkAbout", aliases: [], category: "View", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ReadViewportsFromFile", aliases: [], category: "View", options: [opt("Data", "string", "")] }),
  c({ name: "Enter", aliases: [], category: "Edit", options: [] }),
  // Drafting order, styles, detail & mapping controls
  c({ name: "Arrowhead", aliases: [], category: "Drafting", options: [opt("Size", "number", "1"), opt("Style", "string", "Filled")] }),
  c({ name: "BringForward", aliases: [], category: "Drafting", options: [] }),
  c({ name: "BringtoFront", aliases: [], category: "Drafting", options: [] }),
  c({ name: "SendBackward", aliases: [], category: "Drafting", options: [] }),
  c({ name: "SendToback", aliases: [], category: "Drafting", options: [] }),
  c({ name: "ClearDrawOrder", aliases: [], category: "Drafting", options: [] }),
  c({ name: "ChangeSpace", aliases: [], category: "Drafting", options: [opt("Space", "string", "Layout")] }),
  c({ name: "ConvertDots", aliases: [], category: "Drafting", options: [] }),
  c({ name: "CopyDetailToViewport", aliases: [], category: "Drafting", options: [] }),
  c({ name: "CopyViewportToDetail", aliases: [], category: "Drafting", options: [] }),
  c({ name: "CopyLayout", aliases: [], category: "Drafting", options: [] }),
  c({ name: "ImportLayout", aliases: [], category: "Drafting", options: [opt("Data", "string", "")] }),
  c({ name: "DimCreaseAngle", aliases: [], category: "Drafting", options: [opt("Tolerance", "number", "5")] }),
  c({ name: "DimRecenterText", aliases: [], category: "Drafting", options: [] }),
  c({ name: "DupAnnotationStyle", aliases: [], category: "Drafting", options: [opt("Source", "string", "Default"), opt("Name", "string", "")] }),
  c({ name: "ImportAnnotationStyles", aliases: [], category: "Drafting", options: [opt("Names", "string", "")] }),
  c({ name: "SetCurrentAnnotationStyle", aliases: [], category: "Drafting", options: [opt("Style", "string", "Default")] }),
  c({ name: "FindText", aliases: [], category: "Drafting", options: [opt("Text", "string", "")] }),
  c({ name: "ScaleTextHeight", aliases: [], category: "Drafting", options: [opt("Factor", "number", "1.5")] }),
  c({ name: "HatchBase", aliases: [], category: "Drafting", options: [opt("Spacing", "number", "2"), opt("Angle", "number", "45"), opt("Cross", "bool", "false")] }),
  c({ name: "HideInDetail", aliases: [], category: "Drafting", options: [] }),
  c({ name: "HideLayersInDetail", aliases: [], category: "Drafting", options: [opt("Layer", "string", "")] }),
  c({ name: "ShowInDetail", aliases: [], category: "Drafting", options: [] }),
  c({ name: "ShowLayersInDetail", aliases: [], category: "Drafting", options: [opt("Layer", "string", "")] }),
  c({ name: "ShowSelectedInDetail", aliases: [], category: "Drafting", options: [] }),
  c({ name: "LineTypes", aliases: [], category: "Drafting", options: [] }),
  c({ name: "LinetypeDisplay", aliases: [], category: "Drafting", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "SetLineType", aliases: [], category: "Drafting", options: [opt("LineType", "string", "Continuous")] }),
  c({ name: "ExtractLineTypeSegments", aliases: [], category: "Drafting", options: [] }),
  c({ name: "NestedClippingDrawing", aliases: [], category: "Drafting", options: [opt("Position", "number", "18"), opt("Axis", "string", "z"), opt("Size", "number", "40")] }),
  c({ name: "ApplyCustomMapping", aliases: [], category: "Render", options: [opt("Mode", "string", "surface")] }),
  c({ name: "ApplyOCSMapping", aliases: [], category: "Render", options: [] }),
  c({ name: "BakeMapping", aliases: [], category: "Render", options: [] }),
  c({ name: "MatchMapping", aliases: [], category: "Render", options: [] }),
  c({ name: "PackTextures", aliases: [], category: "Render", options: [] }),
  c({ name: "ExtractCustomMappingObject", aliases: [], category: "Render", options: [] }),
  c({ name: "EditLightByHighlight", aliases: [], category: "Render", options: [opt("Amount", "number", "0.25")] }),
  c({ name: "EditLightByLooking", aliases: [], category: "Render", options: [opt("Angle", "number", "20")] }),
  c({ name: "DragMode", aliases: [], category: "Edit", options: [opt("Mode", "string", "Free")] }),
  c({ name: "DragStrength", aliases: [], category: "Edit", options: [opt("Strength", "number", "0.5")] }),
  c({ name: "Lasso", aliases: [], category: "Select", options: [opt("Points", "string", ""), opt("Size", "number", "20")] }),
  c({ name: "PointsFromUV", aliases: [], category: "Analysis", options: [opt("U", "number", "4"), opt("V", "number", "4")] }),

  // ---- Wave R6-10B: Promoted 66 partials + Sel* suite + Animation/Render/Camera (gapFillR610.ts) ----
  c({ name: "BlendCrv", aliases: [], category: "Curve", options: [opt("Radius", "number", "2")] }),
  c({ name: "Match", aliases: ["MatchCrv"], category: "Curve", options: [opt("Continuity", "string", "G1"), opt("Average", "bool", "false")] }),
  c({ name: "Reverse", aliases: ["ReverseCrv", "FlipCurve"], category: "Curve", options: [] }),
  c({ name: "BlendSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "Boss", aliases: [], category: "Solid", options: [opt("Radius", "number", "3"), opt("Height", "number", "4"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Cage", aliases: [], category: "Solid", options: [opt("Margin", "number", "2"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Height", "number", "12")] }),
  c({ name: "CageEdit", aliases: [], category: "Solid", options: [opt("Delta", "vec3", "0,0,2"), opt("Distance", "number", "2"), opt("Radius", "number", "15")] }),
  c({ name: "ChamferSrf", aliases: [], category: "Solid", options: [opt("Distance", "number", "0.6")] }),
  c({ name: "ChangeDegree", aliases: [], category: "Curve", options: [opt("Degree", "number", "3")] }),
  c({ name: "Conic", aliases: [], category: "Curve", options: [opt("Type", "string", "Ellipse"), opt("Radius", "number", "6"), opt("Eccentricity", "number", "0.6"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Convert", aliases: [], category: "Edit", options: [opt("Width", "number", "0.4")] }),
  c({ name: "CPlane", aliases: [], category: "CPlane", options: [opt("Name", "string", "Top"), opt("Normal", "vec3", "0,0,1"), opt("Origin", "vec3", "0,0,0")] }),
  c({ name: "Crv2View", aliases: [], category: "Curve", options: [opt("View", "string", "Top")] }),
  c({ name: "CrvDeviation", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Curvature", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Domain", aliases: [], category: "Curve", options: [opt("Count", "number", "0")] }),
  c({ name: "EdgeSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "ExtendSrf", aliases: [], category: "Solid", options: [opt("Length", "number", "3")] }),
  c({ name: "ExtractIsoCurve", aliases: [], category: "Curve", options: [opt("U", "number", "0.5")] }),
  c({ name: "ExtractSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "ExtractWireframe", aliases: [], category: "Curve", options: [opt("Limit", "number", "400")] }),
  c({ name: "ExtrudeCrvTapered", aliases: [], category: "Solid", options: [opt("Height", "number", "12"), opt("Taper", "number", "0.6")] }),
  c({ name: "ExtrudeCrvToPoint", aliases: [], category: "Solid", options: [opt("Point", "vec3", "0,0,15"), opt("Height", "number", "15")] }),
  c({ name: "File", aliases: [], category: "File", options: [opt("Action", "string", "Info"), opt("File", "string", "")] }),
  c({ name: "FilletSrf", aliases: [], category: "Solid", options: [opt("Radius", "number", "1"), opt("Iterations", "number", "2")] }),
  c({ name: "Fin", aliases: [], category: "Solid", options: [opt("Height", "number", "8"), opt("Thickness", "number", "0.6"), opt("Width", "number", "16")] }),
  c({ name: "Flat", aliases: [], category: "Edit", options: [] }),
  c({ name: "Flow", aliases: [], category: "Transform", options: [] }),
  c({ name: "InsertKnot", aliases: [], category: "Curve", options: [opt("U", "number", "0.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "InsertPoint", aliases: [], category: "Curve", options: [opt("U", "number", "0.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Intersect", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Lines", aliases: [], category: "Curve", options: [opt("Count", "number", "5"), opt("Size", "number", "20")] }),
  c({ name: "List", aliases: [], category: "File", options: [] }),
  c({ name: "MakeHole", aliases: [], category: "Solid", summary: "Preview a rectangular mesh through-opening; round and blind cuts unavailable", prompt: "Preselect one vertical box wall and a closed rectangle inside its face. Both layers must be visible and unlocked. Model unchanged until Confirm.", options: [] }),
  c({ name: "MeshTrim", aliases: [], category: "Solid", options: [opt("Size", "number", "10"), opt("Keep", "string", "Outside")] }),
  c({ name: "MoveFace", aliases: [], category: "Edit", options: [opt("Distance", "number", "2"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NetworkSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "New", aliases: [], category: "File", options: [] }),
  c({ name: "OffsetMesh", aliases: [], category: "Solid", options: [opt("Distance", "number", "1")] }),
  c({ name: "OffsetSrf", aliases: [], category: "Solid", options: [opt("Distance", "number", "1")] }),
  c({ name: "On", aliases: [], category: "Visibility", options: [opt("Target", "string", "")] }),
  c({ name: "Orient", aliases: [], category: "Transform", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Orient3Pt", aliases: [], category: "Transform", options: [opt("Point", "vec3", "0,0,0"), opt("To2", "vec3", "0,0,0")] }),
  c({ name: "Plan", aliases: [], category: "Edit", options: [] }),
  c({ name: "PlanarSrf", aliases: ["srf"], category: "Solid", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "PointDeviation", aliases: [], category: "Analysis", options: [] }),
  c({ name: "Project", aliases: [], category: "Curve", options: [opt("View", "string", ""), opt("Direction", "string", "")] }),
  c({ name: "Projection", aliases: [], category: "Drafting", options: [opt("View", "string", "Top")] }),
  c({ name: "Pull", aliases: [], category: "Curve", options: [] }),
  c({ name: "RailRevolve", aliases: [], category: "Solid", options: [opt("Angle", "number", "360"), opt("Axis", "vec3", "0,0,1"), opt("Origin", "vec3", "0,0,0"), opt("Segments", "number", "24")] }),
  c({ name: "Rebuild", aliases: [], category: "Curve", options: [opt("Count", "number", "16")] }),
  c({ name: "Render", aliases: [], category: "Render", options: [] }),
  c({ name: "RotateFace", aliases: ["RotFace"], category: "Solid", options: [opt("Angle", "number", "15"), opt("Axis", "string", ""), opt("Pivot", "vec3", "0,0,0")] }),
  c({ name: "Rib", aliases: [], category: "Solid", options: [opt("Thickness", "number", "0.8"), opt("Direction", "string", "y")] }),
  c({ name: "ShrinkTrimmedSrf", aliases: [], category: "Solid", options: [opt("Factor", "number", "0.9")] }),
  c({ name: "SimplifyCrv", aliases: [], category: "Curve", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Slab", aliases: [], category: "Solid", options: [opt("Width", "number", "24"), opt("Depth", "number", "16"), opt("Thickness", "number", "0.8"), opt("Elevation", "number", "0")] }),
  c({ name: "Smooth", aliases: [], category: "Edit", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.4")] }),
  c({ name: "Split", aliases: ["SP"], category: "Edit", options: [opt("Axis", "string", "z"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "SplitDisjointMesh", aliases: [], category: "Edit", options: [] }),
  c({ name: "Sweep1", aliases: [], category: "Solid", options: [] }),
  c({ name: "Sweep2", aliases: [], category: "Solid", options: [] }),
  c({ name: "Trim", aliases: ["TR"], category: "Edit", options: [opt("Axis", "string", "z"), opt("Point", "vec3", "0,0,0"), opt("Keep", "string", "Positive")] }),
  c({ name: "TweenCurves", aliases: [], category: "Curve", options: [opt("Count", "number", "3")] }),
  c({ name: "UnifyMeshNormals", aliases: [], category: "Edit", options: [] }),
  c({ name: "UnrollSrf", aliases: [], category: "Solid", options: [] }),
  c({ name: "Untrim", aliases: [], category: "Solid", options: [] }),
  c({ name: "View", aliases: ["SetView"], category: "View", options: [opt("View", "string", "Perspective")] }),
  c({ name: "Weight", aliases: [], category: "Curve", options: [opt("Weight", "number", "1")] }),
  // Selection suite (Sel*)
  c({ name: "SelAnnotationStyle", aliases: [], category: "Select", options: [opt("Style", "string", "Default")] }),
  c({ name: "SelBadObjects", aliases: [], category: "Select", options: [] }),
  c({ name: "SelBlockInstanceNamed", aliases: [], category: "Select", options: [opt("Name", "string", "")] }),
  c({ name: "SelBoundary", aliases: [], category: "Select", options: [] }),
  c({ name: "SelBox", aliases: [], category: "Select", options: [opt("Size", "vec3", "20,20,20"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "SelBrush", aliases: [], category: "Select", options: [opt("Radius", "number", "12")] }),
  c({ name: "SelBrushPoints", aliases: [], category: "Select", options: [opt("Radius", "number", "12")] }),
  c({ name: "SelChain", aliases: [], category: "Select", options: [opt("Direction", "string", "Both"), opt("GapTolerance", "number", "0.05"), opt("ChainContinuity", "string", "Position")] }),
  c({ name: "SelChildren", aliases: [], category: "Select", options: [] }),
  c({ name: "SelCircular", aliases: [], category: "Select", options: [] }),
  c({ name: "SelClippingPlaneInViewport", aliases: [], category: "Select", options: [] }),
  c({ name: "SelClosedMesh", aliases: [], category: "Select", options: [] }),
  c({ name: "SelClosedSrf", aliases: [], category: "Select", options: [] }),
  c({ name: "SelConnected", aliases: [], category: "Select", options: [] }),
  c({ name: "SelControlPoint", aliases: [], category: "Select", options: [] }),
  c({ name: "SelControlPointRegion", aliases: [], category: "Select", options: [opt("Width", "number", "20"), opt("Height", "number", "20")] }),
  c({ name: "SelDimAngular", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDimCentermark", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDimLinear", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDimOrdinate", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDimOverride", aliases: [], category: "Select", options: [opt("Value", "string", "")] }),
  c({ name: "SelDimRadial", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDimTextOverride", aliases: [], category: "Select", options: [] }),
  c({ name: "SelDupAll", aliases: [], category: "Select", options: [] }),
  c({ name: "SelectionFilter", aliases: [], category: "Select", options: [opt("Filter", "string", "All"), opt("Enabled", "bool", "true")] }),
  c({ name: "SelEdgeLoop", aliases: [], category: "Select", options: [] }),
  c({ name: "SelEdgeRing", aliases: [], category: "Select", options: [] }),
  c({ name: "SelExtrusion", aliases: [], category: "Select", options: [] }),
  c({ name: "SelFaceLoop", aliases: [], category: "Select", options: [] }),
  c({ name: "SelFence", aliases: [], category: "Select", options: [opt("Width", "number", "24"), opt("Height", "number", "24")] }),
  c({ name: "SelFontUse", aliases: [], category: "Select", options: [opt("Font", "string", "")] }),
  c({ name: "SelID", aliases: [], category: "Select", options: [opt("Id", "string", "")] }),
  c({ name: "SelKey", aliases: [], category: "Select", options: [opt("Key", "string", "")] }),
  c({ name: "SelKeyValue", aliases: [], category: "Select", options: [opt("Key", "string", ""), opt("Value", "string", ""), opt("Set", "bool", "false")] }),
  c({ name: "SelLayerNumber", aliases: [], category: "Select", options: [opt("Number", "number", "1"), opt("Layer", "string", "")] }),
  c({ name: "SelLineType", aliases: [], category: "Select", options: [opt("LineType", "string", "Continuous")] }),
  c({ name: "SelMirroredBlocks", aliases: [], category: "Select", options: [] }),
  c({ name: "SelNakedMeshEdgePt", aliases: [], category: "Select", options: [] }),
  c({ name: "SelNonManifold", aliases: [], category: "Select", options: [] }),
  c({ name: "SelObjectsWithHistory", aliases: [], category: "Select", options: [] }),
  c({ name: "SelOpenMesh", aliases: [], category: "Select", options: [] }),
  c({ name: "SelOpenSrf", aliases: [], category: "Select", options: [] }),
  c({ name: "SelParents", aliases: [], category: "Select", options: [] }),
  c({ name: "SelPicture", aliases: [], category: "Select", options: [] }),
  c({ name: "SelPlanarCrv", aliases: [], category: "Select", options: [] }),
  c({ name: "SelPlanarSrf", aliases: [], category: "Select", options: [] }),
  c({ name: "SelPtCloud", aliases: [], category: "Select", options: [] }),
  c({ name: "SelRectangular", aliases: [], category: "Select", options: [] }),
  c({ name: "SelSelfIntersectingCrv", aliases: [], category: "Select", options: [] }),
  c({ name: "SelTrimmedSrf", aliases: [], category: "Select", options: [] }),
  c({ name: "SelU", aliases: [], category: "Select", options: [opt("U", "number", "0.5")] }),
  c({ name: "SelUntrimmedSrf", aliases: [], category: "Select", options: [] }),
  c({ name: "SelUV", aliases: [], category: "Select", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "SelV", aliases: [], category: "Select", options: [opt("V", "number", "0.5")] }),
  c({ name: "SelValue", aliases: [], category: "Select", options: [opt("Value", "string", "")] }),
  c({ name: "SelVolumeObject", aliases: [], category: "Select", options: [opt("MinVolume", "number", "0")] }),
  c({ name: "SelVolumeSphere", aliases: [], category: "Select", options: [] }),
  // Animation, render & camera
  c({ name: "PlayAnimation", aliases: [], category: "Render", options: [] }),
  c({ name: "RecordAnimation", aliases: [], category: "Render", options: [] }),
  c({ name: "SetFlythroughAnimation", aliases: [], category: "Render", options: [opt("Frames", "number", "48"), opt("Fps", "number", "30")] }),
  c({ name: "SetOneDaySunAnimation", aliases: [], category: "Render", options: [opt("Fps", "number", "30")] }),
  c({ name: "SetPathAnimation", aliases: [], category: "Render", options: [opt("Frames", "number", "48"), opt("Fps", "number", "30")] }),
  c({ name: "SetSeasonalSunAnimation", aliases: [], category: "Render", options: [opt("Fps", "number", "30")] }),
  c({ name: "SetTurnTableAnimation", aliases: [], category: "Render", options: [opt("Frames", "number", "36"), opt("Fps", "number", "30")] }),
  c({ name: "ViewFirstFrame", aliases: [], category: "View", options: [] }),
  c({ name: "ViewFrameNumber", aliases: [], category: "View", options: [opt("Frame", "number", "1")] }),
  c({ name: "ViewLastFrame", aliases: [], category: "View", options: [] }),
  c({ name: "ViewNextFrame", aliases: [], category: "View", options: [] }),
  c({ name: "ViewPreviousFrame", aliases: [], category: "View", options: [] }),
  c({ name: "RenderedViewport", aliases: [], category: "Render", options: [] }),
  c({ name: "RenderInWindow", aliases: [], category: "Render", options: [opt("Width", "number", "1280"), opt("Height", "number", "720")] }),
  c({ name: "RenderMergeIdenticalMaterials", aliases: [], category: "Render", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "RenderPreview", aliases: [], category: "Render", options: [opt("Width", "number", "640"), opt("Height", "number", "360")] }),
  c({ name: "RenderWindow", aliases: [], category: "Render", options: [opt("Width", "number", "1280"), opt("Height", "number", "720")] }),
  c({ name: "SaveRenderWindowAs", aliases: [], category: "Render", options: [opt("File", "string", "tomo3d-render.png")] }),
  c({ name: "SetSpotlightToView", aliases: [], category: "Render", options: [opt("Target", "vec3", "0,0,0"), opt("Intensity", "number", "2"), opt("Angle", "number", "45")] }),
  c({ name: "SetViewToSpotlight", aliases: [], category: "View", options: [] }),
  c({ name: "RotateView", aliases: [], category: "View", options: [opt("Angle", "number", "45")] }),
  c({ name: "TiltView", aliases: [], category: "View", options: [opt("Angle", "number", "35")] }),
  c({ name: "UndoView", aliases: [], category: "View", options: [] }),
  c({ name: "RedoView", aliases: [], category: "View", options: [] }),
  c({ name: "Zoom1To1Calibrate", aliases: [], category: "View", options: [opt("PixelsPerUnit", "number", "96"), opt("KnownLength", "number", "0")] }),
  c({ name: "ZoomLens", aliases: [], category: "View", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "ZoomNaked", aliases: [], category: "View", options: [] }),

  // ---- Wave R6-11B: Final 134 Rhino 6.0 commands (gapFillR611.ts) ----
  c({ name: "AddMissingBlockAttributeKeys", aliases: [], category: "Block", options: [opt("Keys", "string", "Tag,Value,Type")] }),
  c({ name: "AddNgonsToMesh", aliases: [], category: "Edit", options: [opt("Angle", "number", "5")] }),
  c({ name: "ApplyMesh", aliases: [], category: "Edit", options: [] }),
  c({ name: "ApplyMeshUVN", aliases: [], category: "Edit", options: [] }),
  c({ name: "AttachGHSData", aliases: [], category: "File", options: [opt("File", "string", "grasshopper.gh")] }),
  c({ name: "Bounce", aliases: [], category: "Edit", options: [opt("Height", "number", "2")] }),
  c({ name: "Cancel", aliases: [], category: "Edit", options: [] }),
  c({ name: "Containers", aliases: [], category: "File", options: [] }),
  c({ name: "ConvertTextToBlockAttribute", aliases: [], category: "Block", options: [opt("Key", "string", "Text")] }),
  c({ name: "CSec", aliases: [], category: "Analysis", options: [opt("Z", "number", "0")] }),
  c({ name: "CullControlPolygon", aliases: [], category: "Curve", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Current", aliases: [], category: "Edit", options: [opt("Layer", "string", "")] }),
  c({ name: "DeleteMeshNgons", aliases: [], category: "Edit", options: [] }),
  c({ name: "DivideAlongCreases", aliases: [], category: "Edit", options: [opt("Angle", "number", "35")] }),
  c({ name: "EditPtOn", aliases: [], category: "Edit", options: [] }),
  c({ name: "Enable", aliases: [], category: "Edit", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ExportRUIFile", aliases: [], category: "File", options: [opt("File", "string", "tomo3d-ui.rui")] }),
  c({ name: "ExtendCrvOnSrf", aliases: [], category: "Curve", options: [opt("Length", "number", "3")] }),
  c({ name: "ExtendDynamic", aliases: [], category: "Curve", options: [opt("Distance", "number", "3")] }),
  c({ name: "FileExplorer", aliases: [], category: "File", options: [] }),
  c({ name: "FilletCorners", aliases: [], category: "Curve", options: [opt("Radius", "number", "1"), opt("Segments", "number", "4")] }),
  c({ name: "FitCurveToSurface", aliases: [], category: "Curve", options: [] }),
  c({ name: "HandleCurve", aliases: [], category: "Curve", options: [opt("Offset", "vec3", "0,0,2")] }),
  c({ name: "HBar", aliases: [], category: "View", options: [] }),
  c({ name: "InsertEditPoint", aliases: [], category: "Curve", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "InsertLineIntoCrv", aliases: [], category: "Curve", options: [opt("Count", "number", "3")] }),
  c({ name: "LimitReferenceModel", aliases: [], category: "File", options: [opt("File", "string", "reference.3dm")] }),
  c({ name: "MakeUniformUV", aliases: [], category: "Render", options: [] }),
  c({ name: "MergeAllEdges", aliases: [], category: "Edit", options: [opt("Tolerance", "number", "0.25")] }),
  c({ name: "MergeEdge", aliases: [], category: "Edit", options: [] }),
  c({ name: "MeshEllipsoid", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("RadiusX", "number", "5"), opt("RadiusY", "number", "5"), opt("RadiusZ", "number", "5")] }),
  c({ name: "MeshFromLines", aliases: [], category: "Solid", options: [opt("Width", "number", "0.6")] }),
  c({ name: "MeshPatch", aliases: [], category: "Solid", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Bulge", "number", "2"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshPolyline", aliases: [], category: "Solid", options: [opt("Width", "number", "0.6")] }),
  c({ name: "MeshSplit", aliases: [], category: "Edit", summary: "MeshSplit unavailable: reliable clipping is not implemented", prompt: "MeshSplit unavailable. Model unchanged.", options: [] }),
  c({ name: "MeshTruncatedCone", aliases: [], category: "Solid", options: [opt("Center", "vec3", "0,0,0"), opt("Radius1", "number", "4"), opt("Radius2", "number", "2"), opt("Height", "number", "8")] }),
  c({ name: "MoveExtractedIsocurve", aliases: [], category: "Curve", options: [opt("U", "number", "0.5"), opt("Distance", "number", "2")] }),
  c({ name: "NoEcho", aliases: [], category: "Edit", options: [] }),
  c({ name: "OffsetCrvOnSrf", aliases: [], category: "Curve", options: [opt("Distance", "number", "1")] }),
  c({ name: "OffsetMultiple", aliases: [], category: "Transform", options: [opt("Distance", "number", "1"), opt("Count", "number", "3")] }),
  c({ name: "OffsetNormal", aliases: [], category: "Transform", options: [opt("Distance", "number", "1")] }),
  c({ name: "Output", aliases: [], category: "File", options: [opt("Text", "string", "")] }),
  c({ name: "Pause", aliases: [], category: "Edit", options: [] }),
  c({ name: "PlanarDifference", aliases: [], category: "Boolean", summary: "PlanarDifference unavailable: reliable clipping is not implemented", prompt: "PlanarDifference unavailable. Model unchanged.", options: [] }),
  c({ name: "PlanarIntersection", aliases: [], category: "Boolean", summary: "PlanarIntersection unavailable: reliable clipping is not implemented", prompt: "PlanarIntersection unavailable. Model unchanged.", options: [] }),
  c({ name: "PlanarUnion", aliases: [], category: "Boolean", summary: "PlanarUnion unavailable: reliable clipping is not implemented", prompt: "PlanarUnion unavailable. Model unchanged.", options: [] }),
  c({ name: "PlaneThroughPt", aliases: [], category: "CPlane", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Plugin", aliases: [], category: "File", options: [] }),
  c({ name: "PointCloudSection", aliases: [], category: "Analysis", options: [opt("Z", "number", "0"), opt("Tolerance", "number", "1")] }),
  c({ name: "PolygonCount", aliases: [], category: "Analysis", options: [] }),
  c({ name: "PolylineOnMesh", aliases: [], category: "Curve", options: [] }),
  c({ name: "PropertiesPage", aliases: [], category: "View", options: [] }),
  c({ name: "Purge", aliases: [], category: "File", options: [] }),
  c({ name: "QuadrangulateMesh", aliases: [], category: "Edit", options: [opt("Iterations", "number", "1")] }),
  c({ name: "Radius", aliases: [], category: "Analysis", options: [] }),
  c({ name: "ReadCommandFile", aliases: [], category: "File", options: [] }),
  c({ name: "RebuildCrvNonUniform", aliases: [], category: "Curve", options: [opt("Count", "number", "16"), opt("Bias", "number", "1.8")] }),
  c({ name: "RebuildEdges", aliases: [], category: "Edit", options: [] }),
  c({ name: "RebuildMesh", aliases: [], category: "Edit", options: [opt("Iterations", "number", "2")] }),
  c({ name: "RebuildMeshNormals", aliases: [], category: "Edit", options: [] }),
  c({ name: "RebuildUV", aliases: [], category: "Render", options: [] }),
  c({ name: "RedoMultiple", aliases: [], category: "Edit", options: [opt("Count", "number", "1")] }),
  c({ name: "ReducePointCloud", aliases: [], category: "Analysis", options: [opt("Ratio", "number", "0.5")] }),
  c({ name: "RefitTrim", aliases: [], category: "Solid", options: [opt("Iterations", "number", "2")] }),
  c({ name: "RefreshAllTextures", aliases: [], category: "Render", options: [] }),
  c({ name: "RemoveAllNakedMicroEdges", aliases: [], category: "Edit", options: [opt("MinLength", "number", "0.01")] }),
  c({ name: "RemoveControlPoint", aliases: [], category: "Curve", options: [opt("Index", "number", "-1")] }),
  c({ name: "RemoveGuide", aliases: [], category: "Edit", options: [] }),
  c({ name: "RemoveMappingChannel", aliases: [], category: "Render", options: [] }),
  c({ name: "RemoveMultiKnot", aliases: [], category: "Curve", options: [] }),
  c({ name: "RemovePerFaceColors", aliases: [], category: "Render", options: [] }),
  c({ name: "Repeat", aliases: [], category: "Edit", options: [] }),
  c({ name: "ReplaceBlock", aliases: [], category: "Block", options: [opt("Block", "string", "Block1")] }),
  c({ name: "ReplaceEdge", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Rescue3dmFile", aliases: [], category: "File", options: [opt("File", "string", "rescue.3dm")] }),
  c({ name: "Reset", aliases: [], category: "Edit", options: [] }),
  c({ name: "Restore", aliases: [], category: "File", options: [opt("File", "string", "backup.3dm")] }),
  c({ name: "Revert", aliases: [], category: "File", options: [] }),
  c({ name: "Open", aliases: ["OpenProject"], category: "File", options: [] }),
  c({ name: "Save", aliases: ["SaveProject"], category: "File", options: [] }),
  c({ name: "SaveACopy", aliases: [], category: "File", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveAs", aliases: [], category: "File", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveAsTemplate", aliases: [], category: "File", options: [opt("File", "string", "untitled.3dmt")] }),
  c({ name: "SaveSmall", aliases: [], category: "File", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveWindowLayout", aliases: [], category: "View", options: [opt("Name", "string", "Default")] }),
  c({ name: "ScriptEditor", aliases: [], category: "File", options: [] }),
  c({ name: "SetDimensionLayer", aliases: [], category: "Drafting", options: [opt("Layer", "string", "Dimensions")] }),
  c({ name: "SetGroupName", aliases: [], category: "Group", options: [opt("Name", "string", "Group1")] }),
  c({ name: "SetLayerToObject", aliases: [], category: "Edit", options: [] }),
  c({ name: "SetPerFaceColorByFacePack", aliases: [], category: "Render", options: [opt("Pack", "string", "Accent")] }),
  c({ name: "SetRedrawOff", aliases: [], category: "View", options: [] }),
  c({ name: "SetRedrawOn", aliases: [], category: "View", options: [] }),
  c({ name: "SetSurfaceTangent", aliases: [], category: "Solid", options: [opt("Tangent", "vec3", "0,0,1")] }),
  c({ name: "SetWorkingFolder", aliases: [], category: "File", options: [opt("Folder", "string", "")] }),
  c({ name: "ShortPath", aliases: [], category: "File", options: [opt("Path", "string", ""), opt("MaxLength", "number", "42")] }),
  c({ name: "ShowEdgesOff", aliases: [], category: "Display", options: [] }),
  c({ name: "ShowPanel", aliases: [], category: "View", options: [opt("Panel", "string", "Properties")] }),
  c({ name: "ShowPt", aliases: [], category: "Display", options: [] }),
  c({ name: "ShowSelectedInViewport", aliases: [], category: "Visibility", options: [] }),
  c({ name: "ShrinkTrimmedSrfToEdge", aliases: [], category: "Solid", options: [] }),
  c({ name: "Smash", aliases: [], category: "Edit", options: [opt("Factor", "number", "0.25")] }),
  c({ name: "SolidPtOn", aliases: [], category: "Display", options: [] }),
  c({ name: "SplitEdge", aliases: [], category: "Edit", options: [] }),
  c({ name: "SplitMeshEdge", aliases: [], category: "Edit", options: [] }),
  c({ name: "SplitRefitSurface", aliases: [], category: "Solid", options: [] }),
  c({ name: "Splop", aliases: [], category: "Edit", options: [] }),
  c({ name: "Squish", aliases: [], category: "Edit", options: [opt("Factor", "number", "0.5")] }),
  c({ name: "SquishBack", aliases: [], category: "Edit", options: [] }),
  c({ name: "SrfSeam", aliases: [], category: "Solid", options: [opt("Edge", "string", "U0")] }),
  c({ name: "SubCrv", aliases: [], category: "Curve", options: [opt("U1", "number", "0.25"), opt("U2", "number", "0.75"), opt("Count", "number", "12")] }),
  c({ name: "SwapMeshEdge", aliases: [], category: "Edit", options: [] }),
  c({ name: "Symmetry", aliases: [], category: "Transform", options: [opt("Axis", "string", "x"), opt("Plane", "number", "0")] }),
  c({ name: "SynchronizeRenderColors", aliases: [], category: "Render", options: [] }),
  c({ name: "SystemInfo", aliases: [], category: "File", options: [] }),
  c({ name: "TextObject", aliases: [], category: "Drafting", options: [opt("Text", "string", "RHINO"), opt("Height", "number", "4"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Toolbar", aliases: [], category: "View", options: [] }),
  c({ name: "TriangulateMesh", aliases: [], category: "Edit", options: [] }),
  c({ name: "TriangulateNonPlanarQuads", aliases: [], category: "Edit", options: [] }),
  c({ name: "TweenSurfaces", aliases: [], category: "Solid", options: [opt("Factor", "number", "0.5")] }),
  c({ name: "UndoMultiple", aliases: [], category: "Edit", options: [opt("Count", "number", "1")] }),
  c({ name: "UndoSelected", aliases: [], category: "Edit", options: [] }),
  c({ name: "UngroupAll", aliases: [], category: "Group", options: [] }),
  c({ name: "UnisolateLock", aliases: [], category: "Visibility", options: [] }),
  c({ name: "UnpackTextures", aliases: [], category: "Render", options: [] }),
  c({ name: "UntrimAll", aliases: [], category: "Solid", options: [] }),
  c({ name: "Unwrap", aliases: [], category: "Render", options: [] }),
  c({ name: "Update", aliases: [], category: "File", options: [] }),
  c({ name: "UVEditor", aliases: [], category: "Render", options: [] }),
  c({ name: "VariableBlendSrf", aliases: [], category: "Solid", options: [opt("Distance", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableChamferSrf", aliases: [], category: "Solid", options: [opt("Distance", "number", "0.6"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableFilletSrf", aliases: [], category: "Solid", options: [opt("Radius", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableOffsetSrf", aliases: [], category: "Solid", options: [opt("Distance", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VolumeMoments", aliases: [], category: "Analysis", options: [] }),
  c({ name: "WindowLayout", aliases: [], category: "View", options: [opt("Name", "string", "Default")] }),
  c({ name: "Worksession", aliases: [], category: "File", options: [opt("File", "string", "worksession.3dw")] }),
  // ---- Wave R9-2B: 83 remaining Rhino 9.0 commands (gapFillR92.ts) ----
  c({ name: "AddGuide", aliases: [], category: "Curve", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "Advanced", aliases: [], category: "File", options: [] }),
  c({ name: "AlignClippingDrawings", aliases: [], category: "Drafting", options: [opt("X", "number", "0"), opt("Spacing", "number", "5")] }),
  c({ name: "ArrayCrv", aliases: ["arr"], category: "Transform", options: [opt("Count", "number", "4")] }),
  c({ name: "Attach", aliases: [], category: "File", options: [opt("File", "string", "reference.3dm")] }),
  c({ name: "Audit3dmFile", aliases: [], category: "Analysis", options: [opt("Download", "bool", "false")] }),
  c({ name: "BlockContent", aliases: [], category: "Block", options: [] }),
  c({ name: "CameraTarget", aliases: [], category: "View", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ClearUndoSelection", aliases: [], category: "Edit", options: [] }),
  c({ name: "CopyToClipboardAt", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CreaseSubDEdge", aliases: ["SubDCrease"], category: "SubD", options: [opt("Weight","number","","Constant weight (%)")] }),
  c({ name: "CreateClippingDrawingTemplate", aliases: [], category: "Drafting", options: [opt("Width", "number", "30"), opt("Height", "number", "21"), opt("Name", "string", "ClippingDrawingTemplate"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CutAt", aliases: [], category: "Edit", options: [opt("Axis", "string", "Z"), opt("Position", "number", "0"), opt("Keep", "string", "Below")] }),
  c({ name: "DigCalibrate", aliases: [], category: "Curve", options: [opt("Point", "vec3", "0,0,0"), opt("KnownLength", "number", "100")] }),
  c({ name: "DigClick", aliases: [], category: "Curve", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "DigDisconnect", aliases: [], category: "Edit", options: [] }),
  c({ name: "Digitize", aliases: [], category: "Curve", options: [] }),
  c({ name: "DigLine", aliases: [], category: "Curve", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "DigPause", aliases: [], category: "Edit", options: [] }),
  c({ name: "DigScale", aliases: [], category: "Curve", options: [opt("Scale", "number", "1"), opt("KnownLength", "number", "100")] }),
  c({ name: "DigSection", aliases: [], category: "Curve", options: [opt("Axis", "string", "Z"), opt("Position", "number", "0")] }),
  c({ name: "DigSketch", aliases: [], category: "Curve", options: [opt("Closed", "bool", "false")] }),
  c({ name: "DimUserText", aliases: [], category: "Drafting", options: [opt("Text", "string", "USER"), opt("Height", "number", "2.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "EditClippingDrawings", aliases: [], category: "Drafting", options: [] }),
  c({ name: "ExpandSubDEdges", aliases: [], category: "SubD", options: [] }),
  c({ name: "ExportBlockAttributes", aliases: [], category: "Block", options: [opt("File", "string", "block-attributes.csv")] }),
  c({ name: "ExportLayout", aliases: [], category: "Drafting", options: [opt("File", "string", "layout-export.json")] }),
  c({ name: "Fill", aliases: [], category: "Solid", options: [opt("Mode", "string", "SingleFace")] }),
  c({ name: "GeometricTolerance", aliases: [], category: "Drafting", options: [opt("Symbol", "string", "⌵"), opt("Tolerance", "string", "0.10"), opt("Datum", "string", "A"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "GH2", aliases: [], category: "Blueprint", options: [] }),
  c({ name: "HatchPattern", aliases: [], category: "Drafting", options: [opt("Pattern", "string", "ANSI31"), opt("Spacing", "number", "2"), opt("Angle", "number", "45"), opt("Cross", "bool", "false")] }),
  c({ name: "HideInViewports", aliases: [], category: "Visibility", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "ImportGuides", aliases: [], category: "File", options: [opt("File", "string", "guides.txt")] }),
  c({ name: "InterpcrvOnSrf", aliases: [], category: "Curve", options: [] }),
  c({ name: "IsolateInViewports", aliases: [], category: "Visibility", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "Layerbook", aliases: [], category: "Display", options: [] }),
  c({ name: "Layouts", aliases: [], category: "View", options: [] }),
  c({ name: "Markup", aliases: [], category: "Drafting", options: [opt("Text", "string", "Markup"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Next", aliases: [], category: "Select", options: [] }),
  c({ name: "NextDetail", aliases: [], category: "View", options: [] }),
  c({ name: "OptionsExport", aliases: [], category: "File", options: [opt("File", "string", "tomo3d-options.json")] }),
  c({ name: "OptionsImport", aliases: [], category: "File", options: [opt("File", "string", "tomo3d-options.json")] }),
  c({ name: "OptionsMigrate", aliases: [], category: "File", options: [opt("From", "string", "Rhino8")] }),
  c({ name: "Overlap", aliases: [], category: "Analysis", options: [] }),
  c({ name: "PackSubDFaces", aliases: [], category: "SubD", options: [opt("Ratio", "number", "0.25")] }),
  c({ name: "PasteAsBlock", aliases: [], category: "Block", options: [opt("Name", "string", "Block1"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PasteAt", aliases: [], category: "Edit", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Patch", aliases: [], category: "Solid", options: [opt("Height", "number", "2")] }),
  c({ name: "PrevDetail", aliases: [], category: "View", options: [] }),
  c({ name: "Previous", aliases: [], category: "Select", options: [] }),
  c({ name: "PurgeOrphanDrawings", aliases: [], category: "Drafting", options: [] }),
  c({ name: "Radiate", aliases: [], category: "Curve", options: [opt("Point", "vec3", "0,0,0"), opt("Distance", "number", "5")] }),
  c({ name: "RadiateFind", aliases: [], category: "Select", options: [opt("Point", "vec3", "0,0,0"), opt("Tolerance", "number", "1")] }),
  c({ name: "RedoSelection", aliases: [], category: "Edit", options: [] }),
  c({ name: "RemoveSymmetry", aliases: [], category: "SubD", options: [] }),
  c({ name: "RepairSubD", aliases: [], category: "SubD", options: [] }),
  c({ name: "RotateCamera", aliases: [], category: "View", options: [opt("Angle", "number", "45")] }),
  c({ name: "ScaleEach", aliases: [], category: "Transform", options: [opt("Factor", "number", "1.5")] }),
  c({ name: "SelectionFilterEdges", aliases: [], category: "Select", options: [] }),
  c({ name: "SelectionFilterFaces", aliases: [], category: "Select", options: [] }),
  c({ name: "SelectionFilterNone", aliases: [], category: "Select", options: [] }),
  c({ name: "SelectionFilterVertices", aliases: [], category: "Select", options: [] }),
  c({ name: "SelFacesToBoundary", aliases: [], category: "Select", options: [] }),
  c({ name: "SelOrphanDrawings", aliases: [], category: "Select", options: [] }),
  c({ name: "SelSubDCrv", aliases: [], category: "Select", options: [opt("Tolerance", "number", "1.5")] }),
  c({ name: "SelSubDEdges", aliases: [], category: "Select", options: ["Smooth","Weighted","Crease","Boundary"].map(k=>opt(k,"bool","No")) }),
  c({ name: "SetDetailBorder", aliases: [], category: "View", options: [opt("Border", "bool", "true"), opt("Width", "number", "24"), opt("Height", "number", "16"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ShowInViewports", aliases: [], category: "Visibility", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "SnapToSubDObject", aliases: [], category: "SubD", options: [opt("On", "bool", "true")] }),
  c({ name: "SpinSubDEdge", aliases: [], category: "SubD", options: [] }),
  c({ name: "SplitPointCloud", aliases: [], category: "Edit", options: [] }),
  c({ name: "SubDEllipsoid", aliases: [], category: "SubD", options: [opt("RadiusX", "number", "8"), opt("RadiusY", "number", "5.2"), opt("RadiusZ", "number", "5.2"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Subdivide", aliases: [], category: "SubD", options: [] }),
  c({ name: "SubDTruncatedCone", aliases: [], category: "SubD", options: [opt("Radius", "number", "6"), opt("TopRadius", "number", "2.7"), opt("Height", "number", "10"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Sweep1SubD", aliases: [], category: "SubD", options: [opt("Radius", "number", "2")] }),
  c({ name: "Sweep2SubD", aliases: [], category: "SubD", options: [opt("Radius", "number", "2")] }),
  c({ name: "ToggleSubDFaceEdgeVertex", aliases: [], category: "SubD", options: [] }),
  c({ name: "ToNurbsCrv", aliases: [], category: "Curve", options: [] }),
  c({ name: "ToSubDCrv", aliases: [], category: "SubD", options: [opt("Thickness", "number", "0.5")] }),
  c({ name: "UndoSelection", aliases: [], category: "Edit", options: [] }),
  c({ name: "UnisolateInViewports", aliases: [], category: "Visibility", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "Visible", aliases: [], category: "Visibility", options: [] }),
  c({ name: "ZoomClippingDrawings", aliases: [], category: "View", options: [] }),
  // ---- Q-26B2 Urban Microclimate & Solar plug-in (official plug-in #3) ----
  c({
    name: "SolarRadiation", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Cols", "number", "20"), opt("Rows", "number", "16"), opt("Latitude", "number", "39.9")],
  }),
  c({
    name: "WindCanyon", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Cols", "number", "20"), opt("Rows", "number", "16"), opt("WindSpeed", "number", "4.5"), opt("WindDir", "number", "315")],
  }),
  c({
    name: "SolarCourtyard", aliases: [], category: "Solid",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Far", "number", "2.6"), opt("Latitude", "number", "39.9"), opt("SouthStepRatio", "number", "0.45")],
  }),
  // ---- Q-27B2 Building Code & Fire Egress plug-in (official plug-in #4) ----
  c({
    name: "EgressAnalyze", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("Sprinklered", "bool", "true")],
  }),
  c({
    name: "DaylightDepth", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("FloorHeight", "number", "4")],
  }),
  c({
    name: "TowerCorePlan", aliases: [], category: "Solid",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Floors", "number", "24"), opt("FloorHeight", "number", "4"), opt("LeaseBays", "number", "8")],
  }),
  c({
    name: "ParkingLayout", aliases: [], category: "Solid",
    options: [opt("Width", "number", "72"), opt("Depth", "number", "54"), opt("StallWidth", "number", "2.5"), opt("StallDepth", "number", "5.2"), opt("AisleWidth", "number", "6")],
  }),
  // ---- Q-28B2 Structural Topology & Timber Shells plug-in (official plug-in #5) ----
  c({
    name: "TrussFEA", aliases: [], category: "Analysis",
    options: [opt("Span", "number", "24"), opt("Width", "number", "4"), opt("Depth", "number", "2.4"), opt("Bays", "number", "8"), opt("LoadKn", "number", "120"), opt("MaterialCode", "number", "0")],
  }),
  c({
    name: "FunicularVault", aliases: [], category: "Solid",
    options: [opt("SpanX", "number", "28"), opt("SpanY", "number", "24"), opt("Nx", "number", "14"), opt("Ny", "number", "12"), opt("LoadKnM2", "number", "6.5"), opt("ForceDensity", "number", "16"), opt("OculusRatio", "number", "0.18")],
  }),
  c({
    name: "TimberGridshell", aliases: [], category: "Solid",
    options: [opt("SpanX", "number", "32"), opt("SpanY", "number", "22"), opt("Rise", "number", "6.5"), opt("GridU", "number", "10"), opt("GridV", "number", "8"), opt("SectionM", "number", "0.24")],
  }),
  c({
    name: "TopoOptCantilever", aliases: [], category: "Solid",
    options: [opt("Length", "number", "18"), opt("Height", "number", "6"), opt("Thickness", "number", "1.2"), opt("Nx", "number", "18"), opt("Ny", "number", "6"), opt("VolumeFraction", "number", "0.45")],
  }),
  c({
    name: "EmbodiedCarbon", aliases: [], category: "Analysis",
    options: [opt("GfaM2", "number", "4800"), opt("Floors", "number", "6"), opt("SpanM", "number", "9"), opt("SystemCode", "number", "0")],
  }),
  // ---- Q-29B2b Concert Hall Acoustics plug-in (official plug-in #6) ----
  c({
    name: "SabineRT60", aliases: [], category: "Analysis",
    options: [opt("Volume", "number", "18000"), opt("SurfaceArea", "number", "3200"), opt("Absorption", "number", "0.18"), opt("Audience", "number", "1200"), opt("HallType", "number", "0")],
  }),
  c({
    name: "AuditoriumRaytrace", aliases: [], category: "Analysis",
    options: [opt("Length", "number", "32"), opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("CanopyTilt", "number", "18")],
  }),
  c({
    name: "ConcertHall", aliases: [], category: "Solid",
    options: [opt("Length", "number", "32"), opt("Width", "number", "20"), opt("Height", "number", "12"), opt("RakeDeg", "number", "12"), opt("CanopyPanels", "number", "9"), opt("CanopyTilt", "number", "18")],
  }),
  c({
    name: "AcousticCanopy", aliases: [], category: "Solid",
    options: [opt("SpanX", "number", "18"), opt("SpanY", "number", "14"), opt("MountHeight", "number", "9"), opt("PanelRows", "number", "4"), opt("PanelCols", "number", "6"), opt("FocusY", "number", "2")],
  }),
  c({
    name: "ExportGHX", aliases: [], category: "File",
    options: [],
  }),
  // ---- Q-30B2c 15-Minute City & TOD Morphology plug-in (official plug-in #7) ----
  c({
    name: "WalkshedIsochrone", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "600"), opt("Depth", "number", "480"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("WalkSpeed", "number", "1.35"), opt("TransitStops", "number", "2")],
  }),
  c({
    name: "LandUseEntropy", aliases: [], category: "Analysis",
    options: [opt("Residential", "number", "45000"), opt("Commercial", "number", "18000"), opt("Office", "number", "24000"), opt("Civic", "number", "9000"), opt("Park", "number", "16000"), opt("SiteArea", "number", "120000")],
  }),
  c({
    name: "TodMasterplan", aliases: [], category: "Solid",
    options: [opt("SiteW", "number", "360"), opt("SiteD", "number", "280"), opt("TargetFar", "number", "3.2"), opt("GridCols", "number", "6"), opt("GridRows", "number", "4"), opt("ParkRatio", "number", "0.22")],
  }),
  c({
    name: "TransitCorridor", aliases: [], category: "Solid",
    options: [opt("Length", "number", "320"), opt("Width", "number", "140"), opt("StationSpacing", "number", "160"), opt("MaxFloors", "number", "18"), opt("StreetWidth", "number", "24")],
  }),
  // ---- Q-31B Adaptive Facade & Robotics plug-in (official plug-in #8) ----
  c({
    name: "AdaptiveShading", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "24"), opt("Height", "number", "18"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("SunAlt", "number", "42"), opt("SunAz", "number", "180"), opt("TargetLux", "number", "450")],
  }),
  c({
    name: "RoboticToolpath", aliases: [], category: "Analysis",
    options: [opt("Span", "number", "8"), opt("Bays", "number", "10"), opt("Depth", "number", "2.4"), opt("KerfMm", "number", "3"), opt("FeedRate", "number", "1200")],
  }),
  c({
    name: "KineticOrigamiFacade", aliases: [], category: "Solid",
    options: [opt("Width", "number", "24"), opt("Height", "number", "18"), opt("Cols", "number", "14"), opt("Rows", "number", "10"), opt("SunAlt", "number", "42"), opt("SunAz", "number", "180")],
  }),
  c({
    name: "RoboticTimberPavilion", aliases: [], category: "Solid",
    options: [opt("SpanX", "number", "16"), opt("SpanY", "number", "16"), opt("Rise", "number", "5.5"), opt("Rings", "number", "6"), opt("Sectors", "number", "16")],
  }),
  // ---- Q-32B Crowd Pedestrian Simulation plug-in (official plug-in #9) ----
  c({
    name: "SocialForceCrowd", aliases: [], category: "Analysis",
    options: [opt("Width", "number", "40"), opt("Depth", "number", "24"), opt("Agents", "number", "320"), opt("ExitWidth", "number", "2.4"), opt("Steps", "number", "600")],
  }),
  c({
    name: "FruinLosAudit", aliases: [], category: "Analysis",
    options: [opt("Occupants", "number", "1200"), opt("CorridorWidth", "number", "4.2"), opt("Exits", "number", "4"), opt("ExitWidth", "number", "1.8"), opt("Area", "number", "850")],
  }),
  c({
    name: "TransitConcourse", aliases: [], category: "Solid",
    options: [opt("Length", "number", "60"), opt("Width", "number", "32"), opt("Height", "number", "7.5"), opt("Gates", "number", "6"), opt("Agents", "number", "480")],
  }),
  c({
    name: "StadiumVomitory", aliases: [], category: "Solid",
    options: [opt("OuterRadius", "number", "42"), opt("InnerRadius", "number", "22"), opt("Tiers", "number", "18"), opt("Vomitories", "number", "8"), opt("Occupants", "number", "6000")],
  }),
];

/** 24 most-used Rhino commands for the Middle-Mouse Popup Toolbar. */
export const DEFAULT_MMB_COMMANDS: string[] = [
  "Line",
  "Polyline",
  "Circle",
  "Rectangle",
  "Box",
  "Cylinder",
  "Sphere",
  "Cone",
  "Torus",
  "ExtrudeCrv",
  "Pipe",
  "Move",
  "Copy",
  "Rotate",
  "Scale",
  "Mirror",
  "ArrayLinear",
  "ArrayPolar",
  "BooleanUnion",
  "BooleanDifference",
  "BooleanIntersection",
  "ZoomExtents",
  "Hide",
  "Show",
];

// Keep the ordinary catalog authoritative for legacy objects. Exact command
// options are hints, not values the command bar may silently submit.
const exactOption = (key: string, kind: CommandOptionSpec["kind"]): CommandOptionSpec =>
  { return { ...opt(key, kind, ""), explicitOnly: true }; };
const axis = exactOption("Axis", "vec3");
const center = exactOption("Center", "vec3");
const factor = exactOption("Factor", "number");
const point = exactOption("Point", "vec3");
const normal = exactOption("Normal", "vec3");
const distance = exactOption("Distance", "number");
const turn = [exactOption("Angle", "number"), center, axis];
type ExactCommandDetails = Pick<RhinoCommandSpec, "summary" | "prompt" | "options"> & { extraAliases?: string[] };
const subdOptionsV2=(keys:string[])=>keys.map(key=>exactOption(key,["Flat","Solid","Cap","DeleteInput","ClosedSections","Flip"].includes(key)?"bool":["Center","Origin","AxisStart","AxisEnd"].includes(key)?"vec3":"number"));
const exactDetails: ReadonlyMap<string, ExactCommandDetails> = new Map<string, ExactCommandDetails>([
  ["SubDPlane",{summary:"Create a native SubD plane",prompt:"Pick two corners or specify Width/Depth and UCount/VCount.",options:subdOptionsV2(["Origin","Width","Depth","UCount","VCount","Flat"])}],
  ["SubDBox",{summary:"Create a native SubD box",prompt:"Pick base corners and height; XCount/YCount/ZCount set cage subdivisions.",options:subdOptionsV2(["Origin","Width","Depth","Height","XCount","YCount","ZCount","Flat"])}],
  ["SubDSphere",{summary:"Create a native subdivision sphere",prompt:"Pick a centre and radius; set Segments.",options:subdOptionsV2(["Center","Radius","Segments","Flat"])}],
  ["SubDCylinder",{summary:"Create a native SubD cylinder",prompt:"Pick centre, radius and height; set RadialCount/HeightCount and Cap.",options:subdOptionsV2(["Center","Radius","Height","RadialCount","HeightCount","Cap","Flat"])}],
  ["SubDRevolve",{summary:"Revolve a curve into native SubD",prompt:"Pick profile and confirm, then pick the axis and set start and sweep angles.",options:subdOptionsV2(["AxisStart","AxisEnd","StartAngle","Sweep","ProfileCount","RadialCount","Flat"])}],
  ["SubDLoft",{summary:"Loft ordered native curves into SubD",prompt:"Select section curves in order; set ProfileCount, Seam, Flip and ClosedSections.",options:subdOptionsV2(["ProfileCount","Seam","Flip","ClosedSections","Flat"])}],
  ["MultiPipe",{summary:"Create native SubD pipes along selected skeleton curves",prompt:"Select skeleton curves and enter radius; set StrutDivisions/RadialCount and Cap.",options:subdOptionsV2(["Radius","StrutDivisions","RadialCount","Cap","Flat"])}],
  ["OffsetSubD",{summary:"Offset native SubD controls",prompt:"Select SubD objects, set signed Distance, Solid and DeleteInput, then accept preview.",options:subdOptionsV2(["Distance","Solid","DeleteInput"])}],
  ["ToNURBS",{summary:"Convert selected native SubD to NURBS patches",prompt:"Select SubD; set conversion tolerance and DeleteInput, then accept preview.",options:subdOptionsV2(["Tolerance","DeleteInput"])}],
  ["ToggleSubDDisplay",{summary:"Switch native SubD flat or smooth display",prompt:"Select native SubD and choose Flat.",options:subdOptionsV2(["Flat"])}],

  ["PointsOn",{summary:"Show native NURBS control points",prompt:"PointsOn — select curves or surfaces, then drag poles or select and Move, Rotate or Scale.",options:[]}],
  ["PointsOff",{summary:"Hide native control or edit points",prompt:"PointsOff — hide grips; no geometry changes.",options:[]}],
  ["EditPtOn",{summary:"Show evaluated native NURBS edit points",prompt:"EditPtOn — select curves or surfaces, then drag evaluated edit points.",options:[]}],
  ["InsertControlPoint",{summary:"Insert a native NURBS control point or surface row",prompt:"InsertControlPoint — choose a pole / parameter and Direction=U/V; review, Enter.",options:[exactOption("Parameter","number"),exactOption("Direction","string")]}],
  ["RemoveControlPoint",{summary:"Remove an authored native control point or surface row",prompt:"RemoveControlPoint — select a pole / index and Direction=U/V; review, Enter.",options:[exactOption("Index","number"),exactOption("Direction","string")]}],
  ["CageEdit",{summary:"Deform native geometry using an editable tensor cage",prompt:"CageEdit — select geometry, choose Counts, drag cage grips or enter Delta.",options:[exactOption("Counts","vec3"),exactOption("Delta","vec3")]}],
  ["CrvSeam",{summary:"Move the seam of a closed exact curve",prompt:"CrvSeam — select a closed curve, pick its new seam or enter Fraction from 0 to 1.",options:[exactOption("Fraction","number")]}],
  ["MatchSrf",{summary:"Match the continuity of two surface edges",prompt:"MatchSrf — pick the edge to change and the target edge, then inspect the preview.",options:[exactOption("Continuity","string"),exactOption("Average","bool")]}],
  ["MergeSrf",{summary:"Merge two adjacent exact surfaces",prompt:"MergeSrf — pick adjacent surface edges, optionally set Smooth, then accept the preview.",options:[exactOption("Smooth","bool")]}],
  ["ChangeDegree",{summary:"Change the degree of an exact curve or surface",prompt:"ChangeDegree — select a curve (Degree) or surfaces (UDegree / VDegree), then accept the preview.",options:["Degree","UDegree","VDegree"].map(key=>exactOption(key,"number"))}],
  ["Heightfield",{summary:"Create a native NURBS heightfield on the active plane",prompt:"Heightfield — pick two footprint corners; set Height and UCount / VCount, or provide row-major Heights samples.",options:[...["Width","Depth","Height","UCount","VCount"].map(key=>exactOption(key,"number")),exactOption("Heights","string")]}],
  ["WireCut",{summary:"Cut exact bodies with a planar wire",prompt:"WireCut: select the cutter curve, select bodies and press Enter, then specify direction and signed depth.",options:[]}],
  ["MergeAllCoplanarFaces",{summary:"Remove certified coplanar seams from whole exact bodies",prompt:"MergeAllCoplanarFaces: select whole bodies, inspect the preview, then press Enter.",options:[]}],
  ["EdgeSrf",{summary:"Create an exact sheet from two to four boundary curves",prompt:"EdgeSrf: select two rails or a connected three- or four-curve boundary, then press Enter.",options:[]}],
  ["FilletCorners",{summary:"Round the corners of exact polylines",prompt:"FilletCorners: select polylines and press Enter, specify Radius, then confirm.",options:[]}],
  ["CloseCrv",{summary:"Close compatible open exact curves",prompt:"CloseCrv: select open curves, inspect the closing geometry, then press Enter.",options:[]}],
  ["Divide",{summary:"Place exact points on selected curves by count or spacing",prompt:"Divide: select curves and press Enter, choose Segments or Length and MarkEnds, then confirm.",options:[]}],
  ["Project",{summary:"Project native curves onto picked exact faces",prompt:"Project — select curves and target faces; use the active CPlane or Direction=x,y,z, then confirm the native preview.",options:[exactOption("Direction","string")]}],
  ["Pull",{summary:"Pull native curves along picked face normals",prompt:"Pull — select curves and target faces, then confirm the native preview.",options:[]}],
  ["ExtrudeCrv",{summary:"Extrude a selected exact curve",prompt:"ExtrudeCrv — select the curve, then pick a height or enter a distance.",options:[exactOption("Solid","bool")]}],
  ["Offset",{extraAliases:["O"],summary:"Create an exact offset copy of the selected curve",prompt:"Offset — select the curve, set Distance or ThroughPoint, then pick the side.",options:[exactOption("Distance","number"),exactOption("ThroughPoint","bool")]}],
  ["Make2D",{summary:"Project native objects into visible, hidden and section layers; export SVG or DXF",prompt:"Make2D [View=Current|4View|Top|Front|Right|Isometric|Perspective|Bottom|Back|Left] [Scale=1:100] [Unit=mm|cm|m|ft|in] [Hidden=Yes|No] [Tangents=Yes|No] [SourceLayers=Yes|No] [Format=SVG|DXF]",options:[exactOption("View","string"),exactOption("Scale","string"),exactOption("Unit","string"),exactOption("Hidden","bool"),exactOption("Tangents","bool"),exactOption("SourceLayers","bool"),exactOption("Section","string"),exactOption("Format","string")]}],
  ["Export3DM",{summary:"Export native Rhino objects with their layer, material and block information",prompt:"Export3DM [Version=7|8] — preserves certified native document metadata.",options:[exactOption("Version","number")]}],
  ["FilletEdge",{summary:"Round selected exact edges",prompt:"FilletEdge: choose edges, enter Radius (e.g. 200mm), and confirm the native preview.",options:[exactOption("Radius","number")]}],
  ["ChamferEdge",{summary:"Bevel selected exact edges",prompt:"ChamferEdge: choose edges, enter Distance (e.g. 200mm), and confirm the native preview.",options:[exactOption("Distance","number")]}],
  ["Cap",{summary:"Close all native planar boundary loops",prompt:"Cap — select open sheets or naked edges, then review the native preview.",options:[]}],
  ["Shell",{summary:"Shell a selected exact body or open selected exact faces",prompt:"Shell — select bodies or Ctrl+Shift opening faces, enter thickness, then review preview.",options:[exactOption("Thickness","number"),exactOption("Boundary","string")]}],
  ["Angle",{summary:"Measure two world directions in the exact Rust session",
    prompt:"Angle: pick four points in the viewport, or specify From1=x,y,z To1=x,y,z From2=x,y,z To2=x,y,z.",
    options:["From1","To1","From2","To2"].map(key=>exactOption(key,"vec3"))}],
  ["Length",{summary:"Measure a selected supported exact curve in Rust",
    prompt:"Length — select one supported standalone exact curve. No sampled approximation.",options:[]}],
  ["Polyline",{summary:'Author an exact planar or spatial polyline',prompt:"Polyline: pick vertices in the viewport (Enter to finish). Explicit: Points=x,y,z|x,y,z [Closed=true|false].",options:[exactOption("Points","string"),exactOption("Closed","bool")]}],
  ["Rectangle",{summary:'Create an exact rectangle on the construction plane',prompt:"Rectangle: pick two corners in the viewport. Explicit: Width= Height= [Origin=x,y,z].",options:[exactOption("Width","number"),exactOption("Height","number"),exactOption("Origin","vec3")]}],
  ["Circle",{summary:'Create an exact analytic circle',prompt:"Circle: pick center and radius point in the viewport. Explicit: Radius= [Center=x,y,z].",options:[exactOption("Radius","number"),exactOption("Center","vec3")]}],
  ["Arc",{summary:'Create an exact analytic arc',prompt:"Arc: pick arc points in the viewport. Explicit: Radius= Start=degrees End=degrees [Center=x,y,z].",options:[exactOption("Radius","number"),exactOption("Start","number"),exactOption("End","number"),exactOption("Center","vec3")]}],
  ["Revolve",{summary:'Revolve a picked exact profile around an explicit axis',prompt:"Revolve: pick profile curve, axis start, axis end, and angle. Explicit: Origin=x,y,z Axis=x,y,z Angle=degrees.",options:[exactOption("Origin","vec3"),exactOption("Axis","vec3"),exactOption("Angle","number")]}],
  ["Line", {
    summary: "Create one exact straight curve in world coordinates",
    prompt:"Line: pick two endpoints in the viewport. Explicit: From=0,0,0 To=1000mm,0,0.",
    options: [exactOption("From", "vec3"), exactOption("To", "vec3")],
  }],
  ...(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"] as const).map(name => [name, {
    summary: name==="BooleanSplit" ? "Split one solid and retain the cutter" : "Replace selected operands with the exact Boolean result",
    prompt: name+" — click the first solid, Shift-click the second, then run the command.",
  }] as const),
  ["ExportSTEP", {
    summary: "Export native model geometry in AP242 or AP214",
    prompt: "ExportSTEP — export the whole native model. To export a selection, use ExportSelected Format=STEP. Default AP242; Schema=AP214 is also available.",
    options: [exactOption("Schema","string"),exactOption("Unit","string")],
  }],
  ["Rebuild", {
    summary: "Rebuild exact curves or surfaces",
    prompt: "Rebuild — select curves (PointCount / Degree) or surfaces (UCount / VCount / UDegree / VDegree), then accept the preview.",
    options: [opt("PointCount","number","10"),opt("Degree","number","3"),...["UCount","VCount","UDegree","VDegree"].map(key=>exactOption(key,"number"))],
  }],
  ["ExportSelected", {summary:"Export the selected native objects",prompt:"ExportSelected — select objects, then choose Format=3DM, STEP, IFC or SKP.",options:[exactOption("Format","string"),exactOption("Unit","string")]}],
  ["ExportIFC", {summary:"Export native IFC4 geometry with engineering attributes",prompt:"ExportIFC — export the model as IFC4. ExportSelected Format=IFC exports only the selected objects.",options:[exactOption("Unit","string")]}],
  ["Split", {
    summary: "Split selected exact curves or bodies and retain all pieces",
    prompt: "Split: select targets and press Enter, select cutters or points, then press Enter. Explicit plane: Split Point=1000mm,0,0 Normal=1,0,0.",
    options: [point, normal],
  }],
  ["Rotate", {
    summary: "Rotate selected exact objects",
    prompt: "Rotate: pick center of rotation, reference point, then angle or target point.",
    options: turn,
  }],
  ["Rotate3D", {
    summary: "Rotate selected exact objects around a 3D axis",
    prompt: "Rotate3D: pick start and end of rotation axis, then angle or reference points.",
    options: turn,
  }],
  ["Scale", {
    summary: "Uniformly scale selected exact objects",
    prompt: "Scale: pick base point, reference point, then target point or scale factor.",
    options: [factor, center],
  }],
  ["Scale1D", {
    summary: "Scale selected exact objects along one direction",
    prompt: "Scale1D: pick base point, reference point, then target point or scale factor.",
    options: [factor, center, axis],
  }],
  ["Scale2D", {
    summary: "Scale selected exact objects in the active construction plane",
    prompt: "Scale2D: pick base point, reference point, then target point or scale factor.",
    options: [factor, center],
  }],
  ["ScaleNU", {
    extraAliases: ["Scale3D"],
    summary: "Scale selected exact whole objects by explicit world XYZ factors",
    prompt: "ScaleNU / Scale3D — select exact objects and specify positive Factors=x,y,z and the world Center=. Three-axis viewport reference picking is not available yet.",
    options: [exactOption("Factors", "vec3"), center],
  }],
  ["Mirror", {
    summary: "Mirror selected exact objects across a plane",
    prompt: "Mirror: pick start and end of mirror plane.",
    options: [point, normal],
  }],
  ["PushPull", {
    summary: "Directly push or pull a face on its existing exact solid",
    prompt: "PushPull — click a face, then move the mouse or enter a distance.",
  }],
  ["MoveEdge", {
    summary: "Move one selected exact edge by a world displacement",
    prompt: "MoveEdge — select one exact edge and specify Delta=x,y,z (for example, Delta=0,0,250mm).",
    options: [exactOption("Delta", "vec3")],
  }],
]);
const exactOffsetFace = c({
  name: "OffsetFace", aliases: [], category: "Solid",
  summary: "Offset one selected exact face by a signed distance",
  prompt: "OffsetFace — select one exact face and specify Distance= (for example, Distance=-250mm).",
  options: [distance],
});
const exactCutOpening = c({
  name:"CutOpening", aliases:[], category:"Solid",
  summary:"Cut one exact local opening through the selected curved wall",
  prompt:"CutOpening — Ctrl+Shift pick the outer and inner faces in order. Enter Angle=min,max (radians) Sweep=min,max (normalized).",
  options:[exactOption("Angle","string"),exactOption("Sweep","string")],
});
const exactOffsetSolid=c({name:"OffsetSolid",aliases:[],category:"Solid",
  summary:"Offset selected exact solids",prompt:"OffsetSolid — select bodies, enter a signed distance, then review preview.",
  options:[exactOption("Distance","number")]});
const exactMassProperties = c({
  name:"MassProperties", aliases:["MassProps"], category:"Analysis",
  summary:"Read native area, volume, lengths and quantities",
  prompt:"MassProperties — select objects or subobjects, then run without arguments.",
});
const advancedCommands = [
  c({name:"Plane3Point",aliases:[],category:"Solid",summary:"Exact rectangular plane from two edge corners and a point on the opposite side",prompt:"Plane3Point — pick the two ends of the edge, then the opposite side."}),
  c({name:"PlaneVertical",aliases:[],category:"Solid",summary:"Exact rectangular plane perpendicular to the active construction plane",prompt:"PlaneVertical — pick both ends of the base edge, then pick or type the height."}),
  c({name:"ExtrudeCrvSolid",aliases:[],category:"Solid",summary:"Extrude a closed exact planar curve as a capped solid",prompt:"ExtrudeCrvSolid — select the closed curve and confirm, then pick or type the height."}),
  c({name:"FilletEdgeChain",aliases:[],category:"Solid",summary:"Exact fillet along a connected chain",prompt:"FilletEdgeChain Radius= — Ctrl+Shift-click edges in order, then Enter.",options:[exactOption("Radius","number")]}),
  c({name:"VariableFilletEdge",aliases:[],category:"Solid",summary:"Exact variable-radius edge fillet",prompt:"VariableFilletEdge StartRadius= EndRadius= — Ctrl+Shift-click an edge, then Enter.",options:[exactOption("StartRadius","number"),exactOption("EndRadius","number")]}),
  c({name:"ShellWithOpenings",aliases:[],category:"Solid",summary:"Shell an exact body with selected openings",prompt:"ShellWithOpenings Thickness= — Ctrl+Shift-click opening faces, then Enter.",options:[exactOption("Thickness","number")]}),
  c({name:"SplitHeightfieldByPlane",aliases:[],category:"Solid",summary:"Split and cap a certified roof face by an exact plane",prompt:"Ctrl+Shift-click the roof face, then the planar cutter face. Press Enter."}),
  c({name:"DoorwayDifference",aliases:[],category:"Boolean",summary:"Subtract a through-cutter from a wall at floor level",prompt:"Click the wall, then its exact cutter. Enter performs a general Boolean difference."}),
  c({name:"ExportNative3DM",aliases:[],category:"File",summary:"Export native Rhino .3dm",prompt:"ExportNative3DM [Version=7|8]. Open a native .3dm file first.",options:[exactOption("Version","number")]}),
  ...["Make2DSVG","Make2DDXF"].map(name=>c({name,aliases:[],category:"Drafting",summary:"Export layered native drawing at scale",prompt:name+" [View=Current|4View|Top|Front|Right|Isometric|Perspective|Bottom|Back|Left] [Scale=1:100] [Unit=mm|cm|m|ft|in] [Hidden=Yes|No]",options:[exactOption("View","string"),exactOption("Scale","string"),exactOption("Unit","string"),exactOption("Hidden","bool"),exactOption("Tangents","bool"),exactOption("SourceLayers","bool"),exactOption("Section","string")]})),
];
const exactCurveCommands = [
  c({name:"NurbsCurve",aliases:[],category:"Curve",summary:"Create an exact weighted spline",prompt:"NurbsCurve — Degree= Knots=… Controls=x,y,z,w|… [Closed=true|false].",options:[exactOption("Degree","number"),exactOption("Knots","string"),exactOption("Controls","string"),exactOption("Closed","bool")]}),
  c({name:"Offset2D",aliases:[],category:"Curve",summary:"Offset one exact planar curve",prompt:"Offset2D — Distance= (signed), then click the curve.",options:[exactOption("Distance","number")]}),
  c({name:"Trim2D",aliases:[],category:"Curve",summary:"Trim one exact planar curve by parameters",prompt:"Trim2D — From= To= (curve parameters), then click the curve.",options:[exactOption("From","number"),exactOption("To","number")]}),
  c({name:"Fillet2D",aliases:[],category:"Curve",summary:"Round a corner between two exact planar curves",prompt:"Fillet2D — Radius=, then click both curves in order.",options:[exactOption("Radius","number")]}),
  c({name:"Chamfer2D",aliases:[],category:"Curve",summary:"Bevel a corner between two exact planar curves",prompt:"Chamfer2D — First= Second=, then click both curves in order.",options:[exactOption("First","number"),exactOption("Second","number")]}),
  c({name:"JoinCurves",aliases:[],category:"Curve",summary:"Join selected exact planar curves in order",prompt:"JoinCurves [Closed=true|false] — click curves in order, then Enter.",options:[exactOption("Closed","bool")]}),
];
let exactCatalog: readonly RhinoCommandSpec[] | undefined;
export function rhinoCommandCatalog(context?: RhinoCommandContext): readonly RhinoCommandSpec[] {
  if (context?.authority !== "exactV2") return RHINO_COMMAND_CATALOG;
  return exactCatalog ??= [...RHINO_COMMAND_CATALOG.map(spec => {
    // Exact Reverse owns curve direction; the legacy Flip alias only belongs to the legacy catalog.
    if (spec.name === "Flip") return { ...spec, aliases: spec.aliases.filter(alias => alias !== "Reverse") };
    // Keep EX for Extend in precise modeling; Explode still has X and its full name.
    if (spec.name === "Explode") return { ...spec, aliases: spec.aliases.filter(alias => alias.toLowerCase() !== "ex") };
    if (spec.name === "Extend") return { ...spec, aliases: [...spec.aliases, "EX"] };
    if (spec.name === "Fillet") return { ...spec, aliases: [...spec.aliases, "F"] };
    const details = exactDetails.get(spec.name);
    if (!details) return spec;
    const { extraAliases, ...copy } = details;
    return { ...spec, ...copy, options: details.options, interactive: undefined,
      aliases: extraAliases ? [...spec.aliases, ...extraAliases] : spec.aliases };
  }), exactOffsetFace, exactCutOpening, exactMassProperties, c({name:"Takeoff",aliases:["BOQ"],category:"Analysis",summary:"Native quantity report by layer, material and component",prompt:"Takeoff — selected objects or the visible model."}), exactOffsetSolid, ...exactCurveCommands, ...advancedCommands];
}

function normalizeToken(token: string): string {
  return token
    .trim()
    .replace(/^_+/, "")
    .replace(/[^a-zA-Z0-9]+$/, "");
}

// User aliases remain live per call in findCommandSpec. Preserve the first
// match when command names and aliases collide, separately for each owner.
let builtins: Map<string, RhinoCommandSpec> | undefined;
let exactBuiltins: Map<string, RhinoCommandSpec> | undefined;
function indexCommands(catalog: readonly RhinoCommandSpec[]): Map<string, RhinoCommandSpec> {
  const index = new Map<string, RhinoCommandSpec>();
  for (const spec of catalog) for (const token of [spec.name, ...spec.aliases]) {
    const key = token.toLowerCase();
    if (!index.has(key)) index.set(key, spec);
  }
  return index;
}
function findCatalogSpec(normalizedLower: string, context?: RhinoCommandContext): RhinoCommandSpec | null {
  if (!normalizedLower) return null;
  const index = context?.authority === "exactV2"
    ? (exactBuiltins ??= indexCommands(rhinoCommandCatalog(context)))
    : (builtins ??= indexCommands(RHINO_COMMAND_CATALOG));
  // Read legacy macros without advertising the previous product alias.
  const legacyAI = normalizedLower === "openrhinoai" || normalizedLower === "mikirhino" || normalizedLower === "rhinoai";
  return index.get(legacyAI ? "tomoai" : normalizedLower) ?? null;
}

function resolveCommandToken(
  token: string,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): {spec:RhinoCommandSpec; token:string} | null {
  const t = normalizeToken(token).toLowerCase();
  if (!t) return null;
  if(t==="-text"){const spec=findCatalogSpec("text",context);return spec?{spec,token:t}:null;}
  // User-defined aliases from Rhino Options -> Aliases (backwards-compatible
  // optional parameter): keys are the typed alias, values the target command
  // name/token, e.g. { "BB": "Box", "mymove": "Move" }.
  if (customAliases) {
    const normalizeAliasToken = (raw: string) =>
      normalizeToken(raw.replace(/^[!_]+/, "").split(/\s+/)[0] ?? "").toLowerCase();
    for (const [alias, target] of Object.entries(customAliases)) {
      if (normalizeToken(alias).toLowerCase() !== t) continue;
      const targetToken = normalizeAliasToken(target);
      if (!targetToken || targetToken === t) break;
      const direct = findCatalogSpec(targetToken, context);
      if (direct) return {spec:direct,token:targetToken};
      // One hop through another custom alias, with a loop guard.
      for (const [alias2, target2] of Object.entries(customAliases)) {
        if (normalizeToken(alias2).toLowerCase() !== targetToken) continue;
        const nextToken = normalizeAliasToken(target2);
        const next = findCatalogSpec(nextToken, context);
        if (next) return {spec:next,token:nextToken};
      }
      break;
    }
  }
  const spec = findCatalogSpec(t, context);
  return spec && {spec,token:t};
}

export function findCommandSpec(token:string, customAliases?:Record<string,string>, context?:RhinoCommandContext) {
  return resolveCommandToken(token,customAliases,context)?.spec ?? null;
}

const VEC3_TOKEN = /^-?(?:\d+\.?\d*|\.\d+)(?:,-?(?:\d+\.?\d*|\.\d+)){2}$/;

function isVec3Token(token: string): boolean {
  return VEC3_TOKEN.test(token);
}

function defaultOptions(spec: RhinoCommandSpec): Record<string, string> {
  const values: Record<string, string> = {};
  for (const option of spec.options ?? []) {
    if (!option.explicitOnly) values[option.key] = option.defaultValue;
  }
  return values;
}

/**
 * Parse a raw command line, Rhino-style:
 * - `Box Width=20 Height=35`       → named options override defaults
 * - `Box 10 20 30`                 → positional width/depth/height
 * - `Move 10,0,5` / `Rotate 45`    → positional vec3 / number
 * Returns null for empty input or an unknown command token.
 */
export function resolveCommandInput(
  raw: string,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): ParsedCommand | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const firstSpace = trimmed.search(/\s/);
  const head = firstSpace === -1 ? trimmed : trimmed.slice(0, firstSpace);
  const invocation = resolveCommandToken(head, customAliases, context);
  if (!invocation) return null;
  const {spec,token} = invocation;

  const rawArgs = firstSpace === -1 ? "" : trimmed.slice(firstSpace).trim();
  const options = defaultOptions(spec);
  const explicit = new Set<string>();

  if (rawArgs) {
    const tokens: string[] = [];
    let cur = "", quote: string | null = null;
    for (let i = 0; i < rawArgs.length; i++) {
      const ch = rawArgs[i]!;
      if (quote) {
        if (ch === "\\" && i + 1 < rawArgs.length && (rawArgs[i + 1] === quote || rawArgs[i + 1] === "\\")) { cur += rawArgs[++i]!; }
        else if (ch === quote) quote = null;
        else cur += ch;
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (/\s/.test(ch)) {
        if (cur.endsWith("=") || rawArgs.slice(i).trimStart().startsWith("=")) continue;
        if (cur) { tokens.push(cur); cur = ""; }
      } else {
        cur += ch;
      }
    }
    if (cur) tokens.push(cur);
    let positionalFallback = 0;

    for (const rawToken of tokens) {
      const token = rawToken.replace(/^\(+/, "").replace(/\)+$/, "");
      if (!token) continue;

      const eq = token.indexOf("=");
      if (eq > 0) {
        const key = token.slice(0, eq);
        const value = token.slice(eq + 1);
        const canonical =
          (spec.options ?? []).find(
            (option) => option.key.toLowerCase() === key.toLowerCase(),
          )?.key ?? key;
        options[canonical] = value;
        explicit.add(canonical);
        continue;
      }

      // `Box 10,20,30` is read as width,depth,height dimensions.
      if (spec.name === "Box" && isVec3Token(token) && !explicit.has("Width")) {
        const [width, depth, height] = token.split(",");
        if (width !== undefined) options.Width = width;
        if (depth !== undefined) options.Depth = depth;
        if (height !== undefined) options.Height = height;
        explicit.add("Width");
        explicit.add("Depth");
        explicit.add("Height");
        continue;
      }

      const vec3 = isVec3Token(token);
      const specs = (spec.options ?? []).filter(option=>!option.explicitOnly);
      const target =
        specs.find(
          (option) =>
            !explicit.has(option.key) &&
            (vec3 ? option.kind === "vec3" : option.kind !== "vec3"),
        ) ?? specs.find((option) => !explicit.has(option.key));

      if (target) {
        options[target.key] = token;
        explicit.add(target.key);
      } else {
        positionalFallback += 1;
        options[`Arg${positionalFallback}`] = token;
      }
    }
  }

  // An explicit Fill FaceType must not be shadowed by the catalog default.
  // Keep both keys if the caller actually supplied both: the edit rejects that ambiguity.
  if (spec.name === "Fill" && !explicit.has("Mode") &&
      [...explicit].some(k => k.toLowerCase() === "facetype")) delete options.Mode;
  const allZoomPanes = (spec.name === "ZoomExtents" && token === "zea") ||
    (spec.name === "ZoomSelected" && token === "zsa");
  return { spec, rawArgs, options, hasExplicitArgs: rawArgs.length > 0, explicitOptions:explicit,
    ...(spec.name==="Text"&&token==="-text"?{scriptedText:true}:{}),
    ...(allZoomPanes ? {allZoomPanes:true} : {}) };
}

export function suggestCommands(
  prefix: string,
  limit = 10,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): RhinoCommandSpec[] {
  if (limit <= 0) return [];
  const p = prefix.trim().toLowerCase();
  const catalog = rhinoCommandCatalog(context);
  if (!p) return catalog.slice(0, limit);
  const out: RhinoCommandSpec[] = [];
  const seen = new Set<string>();
  const push = (spec: RhinoCommandSpec | null | undefined) => {
    if (spec && !seen.has(spec.name)) { seen.add(spec.name); out.push(spec); }
  };
  for (const [key, target] of Object.entries(customAliases ?? {})) {
    if (key.trim().toLowerCase() === p) push(findCommandSpec(target, customAliases, context));
  }
  for (const spec of catalog) {
    if (spec.name.toLowerCase() === p || spec.aliases.some((a) => a.toLowerCase() === p)) push(spec);
  }
  for (const spec of catalog) {
    if (!spec.name.toLowerCase().startsWith(p)) continue;
    const base = spec.suggestionBase?.toLowerCase();
    if (base && p.length < base.length && base.startsWith(p)) push(findCatalogSpec(base, context));
    push(spec);
  }
  for (const [key, target] of Object.entries(customAliases ?? {})) {
    if (key.trim().toLowerCase().startsWith(p)) push(findCommandSpec(target, customAliases, context));
  }
  for (const spec of catalog) {
    if (spec.aliases.some((a) => a.toLowerCase().startsWith(p))) push(spec);
  }
  for (const spec of catalog) {
    if (spec.name.toLowerCase().includes(p) || spec.aliases.some((a) => a.toLowerCase().includes(p))) push(spec);
  }
  for (const [key, target] of Object.entries(customAliases ?? {})) {
    if (key.trim().toLowerCase().includes(p)) push(findCommandSpec(target, customAliases, context));
  }
  // Keep literal aliases first. Only offer a fallback for a single decorated
  // name: a dash in search does not grant a new executable command or macro.
  if (!out.length) {
    const decorated = /^(?:_+|_*-_*)([a-z][a-z0-9]*)$/.exec(p);
    if (decorated) return suggestCommands(decorated[1], limit, customAliases, context);
  }
  return out.slice(0, limit);
}

/** Rhino's parenthesized option readout, e.g. `( Width=10  Depth=10  Height=10  Center=0,0,0 )`. */
export function formatCommandOptions(
  spec: RhinoCommandSpec,
  values: Record<string, string>,
): string {
  if (!spec.options || spec.options.length === 0) return "";
  const inner = spec.options
    .map((option) => `${option.key}=${values[option.key] ?? option.defaultValue}`)
    .join("  ");
  return `( ${inner} )`;
}

/** Camera-only commands never enter the authoring dispatcher. Repeated commands
 * keep the alias scope from the original parsed invocation. */
export function routeRhinoZoom(parsed:{spec:{name:string};allZoomPanes?:true}, profile:InteractionProfile,
    camera:ViewportCameraActionPort|null, log:(kind:"result"|"info",message:string)=>void, owns?:()=>boolean) {
  const {name}=parsed.spec;
  if(profile!=="rhino" || (name!=="ZoomExtents" && name!=="ZoomSelected"))return false;
  if(owns?.()===false)return true;
  const selected=name==="ZoomSelected",all=parsed.allZoomPanes;
  const handled=camera?.(selected?(all?"zoomAllSelected":"zoomSelected"):(all?"zoomAllExtents":"zoomExtents"));
  log(handled?"result":"info",handled?name+": fitting "+(selected?"the selection":"all objects")+
    (all?" in all viewports.":" in the active viewport."):name+": no eligible bounds or viewport busy.");
  return true;
}
