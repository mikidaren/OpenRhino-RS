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

export interface RhinoCommandSpec {
  name: string;
  aliases: string[];
  category: RhinoCommandCategory;
  summary: string;
  prompt: string;
  options?: CommandOptionSpec[];
  shortcut?: string;
  interactive?: boolean;
  /** Prefer this built-in on shared name prefixes only; never an alias. */
  suggestionBase?: string;
}

export interface ParsedCommand {
  spec: RhinoCommandSpec;
  rawArgs: string;
  options: Record<string, string>;
  hasExplicitArgs: boolean;
  /** Parsed user-supplied options only; options also contains catalog defaults. */
  explicitOptions?: ReadonlySet<string>;
  inMacro?: boolean;
}

function opt(
  key: string,
  kind: CommandOptionSpec["kind"],
  defaultValue: string,
  label: string = key,
): CommandOptionSpec {
  return { key, label, kind, defaultValue };
}

function c(spec: RhinoCommandSpec): RhinoCommandSpec {
  return spec;
}

export const RHINO_COMMAND_CATALOG: RhinoCommandSpec[] = [
  // ---- Curves ----
  c({
    name: "Point", aliases: ["Pt"], category: "Curve",
    summary: "Create a single point",
    prompt: "Point — pick a point to create",
    options: [opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Points", aliases: [], category: "Curve",
    summary: "Create multiple points",
    prompt: "Points — pick points, press Enter/Space to finish",
    interactive: true,
  }),
  c({
    name: "Line", aliases: ["L"], category: "Curve",
    summary: "Draw a straight line segment",
    prompt: "Line — enter From and To points (e.g. Line 0,0,0 10,0,0)",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({
    name: "Polyline", aliases: ["PL"], category: "Curve",
    summary: "Draw a connected polyline through points",
    prompt: "Polyline — pick points, press Enter/Space to finish",
    interactive: true,
  }),
  c({
    name: "Circle", aliases: ["Ci", "Cir"], category: "Curve",
    summary: "Create a circle by center point and radius",
    prompt: "Circle options — enter radius or press Enter/Space to accept",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Circle3Pt", aliases: ["Circle3P"], category: "Curve",
    summary: "Create a circle through three points",
    prompt: "Circle3Pt — pick three points on the circle, or press Enter/Space to accept",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "CircleDiameter", aliases: ["CircleDia"], category: "Curve",
    summary: "Create a circle by diameter endpoints",
    prompt: "CircleDiameter options — enter diameter or press Enter/Space to accept",
    options: [opt("Diameter", "number", "10"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Arc", aliases: [], category: "Curve",
    summary: "Create an arc by center, radius and angles",
    prompt: "Arc options — enter radius/angles or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "5"),
      opt("Center", "vec3", "0,0,0"),
      opt("Angle", "number", "180"),
    ],
    interactive: true,
  }),
  c({
    name: "ArcCenter", aliases: ["CenterArc"], category: "Curve",
    summary: "Pick center, start and end direction on the current construction plane",
    prompt: "ArcCenter — pick center, start and end direction (Direction=CW or CCW)",
    options: [opt("Direction", "string", "CCW")],
  }),
  c({
    name: "Rectangle", aliases: ["Rec", "Rect"], category: "Curve",
    summary: "Create a rectangle by corner, width and height",
    prompt: "Rectangle options — enter dimensions or press Enter/Space to accept",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "RectCenter", aliases: ["RectC"], category: "Curve",
    summary: "Create a rectangle by center, width and height",
    prompt: "RectCenter options — enter dimensions or press Enter/Space to accept",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Polygon", aliases: ["Pol"], category: "Curve",
    summary: "Create a regular polygon (ngon) by center and radius",
    prompt: "Polygon options — enter sides/radius or press Enter/Space to accept",
    options: [
      opt("Sides", "number", "6"),
      opt("Radius", "number", "5"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Helix", aliases: [], category: "Curve",
    summary: "Create a helical curve around an axis",
    prompt: "Helix options — enter radius/height/turns or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "20"),
      opt("Turns", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "InterpCrv", aliases: ["Curve", "Crv", "InterpCurve"], category: "Curve",
    summary: "Interpolate a smooth curve through points (NURBS)",
    prompt: "InterpCrv — pick points, press Enter/Space to finish",
    interactive: true,
  }),
  c({
    name: "Ellipse", aliases: [], category: "Curve",
    summary: "Create an ellipse by center, radii and rotation (Rhino 6)",
    prompt: "Ellipse options - enter radii/rotation or press Enter/Space to accept",
    options: [
      opt("RadiusU", "number", "8"),
      opt("RadiusV", "number", "5"),
      opt("Rotation", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Spiral", aliases: ["SpiralCrv"], category: "Curve",
    summary: "Create an Archimedean spiral curve (Rhino 6)",
    prompt: "Spiral options - enter radii/turns or press Enter/Space to accept",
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
    summary: "Chamfer two coplanar straight lines on the picked sides",
    prompt: "Chamfer - pick two retained sides, enter Distances=A,B and Trim=Yes/No",
    options: [opt("DistanceA", "number", "2m"), opt("DistanceB", "number", "2m"), opt("Trim", "bool", "Yes")],
  }),
  c({
    name: "Fillet", aliases: ["FilletCrv"], category: "Curve",
    summary: "Round the shared corner of two preselected line segments",
    prompt: "Fillet - preselect two joined lines, enter radius, Enter to confirm",
    options: [opt("Radius", "number", "2m"), opt("Trim", "bool", "Yes")],
  }),
  c({
    name: "Offset", aliases: ["OffsetCrv"], category: "Curve",
    summary: "Offset a horizontal rectangle or polyline: open, closed convex or axis-aligned L",
    prompt: "XY rectangle or polyline: open, strictly convex closed or closed six-corner axis-aligned L. Distance=250mm left (CCW inward, CW outward); negative right. Bare distances use document units.",
    options: [opt("Distance", "string", "")],
  }),
  c({
    name: "Extend", aliases: ["ExtendCrv", "et"], category: "Curve",
    summary: "Extend an open curve by length at one end (Rhino 6)",
    prompt: "Extend options - enter length / end or press Enter/Space to accept",
    options: [opt("Length", "number", "5"), opt("AtEnd", "bool", "true")],
  }),
  c({
    name: "Divide", aliases: ["DivideCrv"], category: "Curve",
    summary: "Divide a curve into equal segments, placing points (Rhino 6)",
    prompt: "Divide options - enter count or segment length or press Enter/Space",
    options: [opt("Count", "number", "4"), opt("SegmentLength", "number", "0")],
  }),
  c({
    name: "CloseCrv", aliases: [], category: "Curve",
    summary: "Close an open curve (Rhino 6)",
    prompt: "CloseCrv - select a curve, press Enter/Space to close it",
  }),
  c({
    name: "Flip", aliases: ["FlipCrv", "Reverse"], category: "Curve",
    summary: "Reverse one open line or polyline in place",
    prompt: "Flip - preselect one editable open line or polyline, then run Flip",
  }),

  // ---- Solids ----
  c({
    name: "Box", aliases: [], category: "Solid",
    summary: "Create a box by width, depth, height and center",
    prompt: "Box options — enter dimensions or press Enter/Space to accept",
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
    summary: "Append 1–16 named boxes together in integer mm; one Undo",
    prompt: "BoxBatch mm slab:0,0,-150:6000,4000,0 column:400,400,0:800,800,3300",
  }),
  c({
    name: "Cylinder", aliases: ["Cyl"], category: "Solid",
    summary: "Create a cylinder by radius, height and center",
    prompt: "Cylinder options — enter radius/height or press Enter/Space to accept",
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
    summary: "Create a sphere by center and radius",
    prompt: "Sphere options — enter radius or press Enter/Space to accept",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Cone", aliases: [], category: "Solid",
    summary: "Create a cone by base radius, height and center",
    prompt: "Cone options — enter radius/height or press Enter/Space to accept",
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
    summary: "Create a torus by major and minor radius",
    prompt: "Torus options — enter radii or press Enter/Space to accept",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Plane", aliases: ["sr"], category: "Solid",
    summary: "Create a planar surface by width, height and center",
    prompt: "Plane options — enter dimensions or press Enter/Space to accept",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "ExtrudeContour", aliases: [], category: "Solid",
    summary: "Pick one exact planar contour, add holes and extrude once",
    prompt: "ExtrudeContour — pick lines and arcs on the active construction plane, then finish in the contour panel.",
  }),
  c({
    name: "ExtrudeCrv", aliases: ["Ext", "Extrude"], category: "Solid",
    summary: "Extrude one selected curve along Z; closed planar profiles can form solids",
    prompt: "ExtrudeCrv: select one visible, unlocked curve; pick a height or enter Height=150mm with optional Solid=Yes or Solid=No",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Both", "bool", "false"),
    ],
    interactive: true,
  }),
  c({
    name: "Revolve", aliases: ["Rev"], category: "Solid",
    summary: "Revolve a profile around an axis; Output=SubD previews an editable cage",
    prompt: "Revolve — select a profile, then enter angle or press Enter/Space",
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
    summary: "Loft a surface/solid through profile curves",
    prompt: "Loft — select profile curves, press Enter/Space to finish",
  }),
  c({
    name: "Pipe", aliases: ["PipeCrv"], category: "Solid",
    summary: "Pipe/sweep a circle radius along a path curve",
    prompt: "Pipe options — enter radius or press Enter/Space to accept",
    options: [opt("Radius", "number", "1")],
    interactive: true,
  }),
  c({
    name: "PushPull", aliases: ["PP", "qq"], category: "Solid",
    summary: "Push or pull a selected solid face along its normal (Rhino 8 Sub-Object PushPull)",
    prompt: "PushPull — Ctrl+Shift+Click a solid face, then drag Gumball or enter Distance:",
    options: [
      opt("Distance", "number", "3.0"),
      opt("Mode", "string", "Extrude"),
    ],
    interactive: true,
  }),
  c({
    name: "Inset", aliases: ["InsetFace"], category: "Solid",
    summary: "Inset a selected solid face toward its centroid",
    prompt: "Inset — Ctrl+Shift+Click a solid face, then enter Ratio:",
    options: [opt("Ratio", "number", "0.2")],
  }),
  c({
    name: "Ellipsoid", aliases: [], category: "Solid",
    summary: "Create an ellipsoid solid by three radii (Rhino 6)",
    prompt: "Ellipsoid options - enter radii or press Enter/Space to accept",
    options: [
      opt("RadiusX", "number", "8"),
      opt("RadiusY", "number", "5"),
      opt("RadiusZ", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "TCone", aliases: ["Frustum", "TruncatedCone"], category: "Solid",
    summary: "Create a truncated cone (frustum) solid (Rhino 6)",
    prompt: "TCone options - enter radii/height or press Enter/Space to accept",
    options: [
      opt("Radius1", "number", "8"),
      opt("Radius2", "number", "3"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Pyramid", aliases: [], category: "Solid",
    summary: "Create a pyramid solid by sides, base radius and height (Rhino 6)",
    prompt: "Pyramid options - enter sides/radius/height or press Enter/Space to accept",
    options: [
      opt("Sides", "number", "4"),
      opt("Radius", "number", "8"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Tube", aliases: [], category: "Solid",
    summary: "Create a hollow tube solid (Rhino 6)",
    prompt: "Tube options - enter radii/height or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "3"),
      opt("InnerRadius", "number", "2"),
      opt("Height", "number", "12"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SrfPt", aliases: [], category: "Solid",
    summary: "Create a surface through a grid of points (Rhino 6)",
    prompt: "SrfPt options - enter Points as x,y,z;x,y,z;... plus Rows, or press Enter/Space",
    options: [
      opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"),
      opt("Rows", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Cap", aliases: ["CapHoles"], category: "Solid",
    summary: "Close one supported planar mesh opening or both matching axis-plane ends of one straight shell",
    prompt: "Cap — select one standalone mesh with a convex or orthogonal L-shaped axis-plane opening, or two matching axis-plane ends of one certified straight shell",
  }),
  c({
    name: "BooleanSplit", aliases: [], category: "Boolean",
    summary: "Legacy solid split; no verified closed result is available",
    prompt: "BooleanSplit is unavailable. No geometry changes.",
    options: [],
  }),
  c({
    name: "FilletEdge", aliases: ["FilletEdges"], category: "Solid",
    summary: "Fillet sharp mesh edges with a radius (Rhino 6)",
    prompt: "FilletEdge options - enter radius/segments or press Enter/Space to accept",
    options: [opt("Radius", "number", "1"), opt("Segments", "number", "3")],
  }),
  c({
    name: "ChamferEdge", aliases: ["ChamferEdges"], category: "Solid",
    summary: "Chamfer sharp mesh edges (Rhino 6)",
    prompt: "ChamferEdge options - enter distance or press Enter/Space to accept",
    options: [opt("Distance", "number", "1")],
  }),
  c({
    name: "Shell", aliases: [], category: "Solid",
    summary: "Shell a solid or sheet by a thickness (Rhino 6)",
    prompt: "Shell options - enter thickness or press Enter/Space to accept",
    options: [opt("Thickness", "number", "0.5")],
  }),
  c({
    name: "WireCut", aliases: [], category: "Solid",
    summary: "Cut a mesh with a wire curve (Rhino 6)",
    prompt: "WireCut - select a solid and a wire curve, press Enter/Space",
  }),
  c({
    name: "MergeAllCoplanarFaces", aliases: [], category: "Solid",
    summary: "Merge all coplanar faces of a mesh (Rhino 6)",
    prompt: "MergeAllCoplanarFaces - select a mesh, press Enter/Space",
  }),

  // ---- Rhino 9 SubD & NURBS ----
  c({
    name: "SubDBox", aliases: [], category: "SubD",
    summary: "Create a SubD box (Rhino 9 SubD primitive)",
    prompt: "SubDBox options — enter dimensions or press Enter/Space to accept",
    options: [
      opt("Width", "number", "10"),
      opt("Depth", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDSphere", aliases: [], category: "SubD",
    summary: "Create a SubD sphere",
    prompt: "SubDSphere options — enter radius or press Enter/Space to accept",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "SubDCylinder", aliases: [], category: "SubD",
    summary: "Create a SubD cylinder",
    prompt: "SubDCylinder options — enter radius/height or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
  }),
  c({
    name: "SubDTorus", aliases: [], category: "SubD",
    summary: "Create a SubD torus",
    prompt: "SubDTorus options — enter radii or press Enter/Space to accept",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDPlane", aliases: [], category: "SubD",
    summary: "Create a SubD plane (flat quad grid surface)",
    prompt: "SubDPlane options — enter dimensions or press Enter/Space to accept",
    options: [
      opt("Width", "number", "10"),
      opt("Height", "number", "10"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDExtrude", aliases: ["SubDExt"], category: "SubD",
    summary: "Extrude a curve/face into a SubD object",
    prompt: "SubDExtrude options — enter height/direction or press Enter/Space to accept",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Both", "bool", "false"),
    ],
  }),
  c({
    name: "SubDInset", aliases: [], category: "SubD",
    summary: "Inset a SubD face toward its centroid",
    prompt: "SubDInset — Ctrl+Shift+Click a SubD face, then enter Ratio:",
    options: [opt("Ratio", "number", "0.2")],
  }),
  c({
    name: "SubDBevel", aliases: [], category: "SubD",
    summary: "Bevel a SubD edge/face with a small inset",
    prompt: "SubDBevel — select a SubD object/face, then enter Distance/Ratio:",
    options: [opt("Distance", "number", "1"), opt("Ratio", "number", "0.15")],
  }),
  c({
    name: "SubDReflect", aliases: ["SubDMirror"], category: "SubD",
    summary: "Mirror a SubD object across its symmetry plane (copy)",
    prompt: "SubDReflect options — enter plane point/normal or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "SubDTab", aliases: ["TabSmooth", "Tab"], category: "SubD",
    summary: "Toggle smooth (Tab) subdivision preview on a SubD object",
    prompt: "SubDTab — select a SubD object, press Tab/Enter to toggle smooth preview",
    options: [opt("Level", "number", "1")],
  }),
  c({
    name: "ToNURBS", aliases: ["ToNurbs", "ConvertToNURBS"], category: "SubD",
    summary: "Convert a SubD/mesh object to a NURBS surface",
    prompt: "ToNURBS — select an object, press Enter/Space to convert",
  }),
  c({
    name: "ToSubD", aliases: ["ConvertToSubD"], category: "SubD",
    summary: "Convert a selected object to a SubD object",
    prompt: "ToSubD — select an object, press Enter/Space to convert",
  }),
  c({
    name: "ToMesh", aliases: ["ConvertToMesh"], category: "SubD",
    summary: "Convert a selected object to a mesh",
    prompt: "ToMesh — select an object, press Enter/Space to convert",
  }),
  c({
    name: "PointsOn", aliases: ["pton", "f10", "controlpoints", "POn"], category: "Edit",
    summary: "Turn on control points of selected NURBS/SubD objects",
    prompt: "PointsOn — select a curve/surface to show its control points",
  }),
  c({
    name: "PointsOff", aliases: ["ptoff", "f11", "POff"], category: "Edit",
    summary: "Turn off control points of selected objects",
    prompt: "PointsOff — hide control points",
  }),
  c({
    name: "NurbsSphere", aliases: ["NurbsSph"], category: "SubD",
    summary: "Create a NURBS sphere",
    prompt: "NurbsSphere options — enter radius or press Enter/Space to accept",
    options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "NurbsTorus", aliases: ["NurbsTor"], category: "SubD",
    summary: "Create a NURBS torus",
    prompt: "NurbsTorus options — enter radii or press Enter/Space to accept",
    options: [
      opt("MajorRadius", "number", "10"),
      opt("MinorRadius", "number", "3"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),

  // ---- Rhino 7/9 SubD suite & QuadRemesh (R7-1B) ----
  c({
    name: "SubDCone", aliases: ["SubDConeCage"], category: "SubD",
    summary: "Create a SubD cone (Rhino 7 SubD primitive)",
    prompt: "SubDCone options — enter radius/height or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "5"),
      opt("Height", "number", "10"),
      opt("Segments", "number", "12"),
      opt("TopRadius", "number", "0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "SubDLoft", aliases: ["LoftSubD"], category: "SubD",
    summary: "Loft a SubD cage through selected profiles in selection order",
    prompt: "SubDLoft — preselect corresponding profiles in order, optional Resample or CreaseRails",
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
    summary: "TOMO: rebuild selected SubD display meshes without changing cages or other objects",
    prompt: "RefreshSubD — select editable SubDs; existing seams and curtains are independent snapshots",
  }),
  c({
    name: "SubDSeams", aliases: [], category: "SubD",
    summary: "Extract editable geometric curves along evaluated SubD edges",
    prompt: "SubDSeams — select SubD cages or control edges; BoundaryOnly keeps just open edges",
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
    summary: "Create terrain, plaza floor and curb from two closed boundary curves",
    prompt: "RecessedSite — select outer boundary then plaza boundary; enter Depth or FloorZ",
    options: [opt("Depth", "number", "1"), opt("FloorZ", "number", "")],
  }),
  c({
    name: "CheckSubDCurtain", aliases: [], category: "SubD",
    summary: "Read-only: compare an open Panels curtain head against matching displayed roof edges",
    prompt: "CheckSubDCurtain: select only one standalone SubD roof and one open Panels curtain. No arguments.",
  }),
  c({
    name: "SubDCurtain", aliases: [], category: "SubD",
    summary: "TOMO: vertical curtain snapshot from selected SubD naked edges, not a live link",
    prompt: "SubDCurtain — select naked edges, BaseZ=-300mm (bare numbers use document units), Mode=Panels or SmoothLoop",
    options: [opt("BaseZ", "number", ""), opt("Mode", "string", "Panels")],
  }),
  c({
    name: "SubDSweep1", aliases: ["SweepSubD", "SubDSweep"], category: "SubD",
    summary: "Sweep a profile along one rail curve as a SubD cage (Rhino 7)",
    prompt: "SubDSweep1 options — enter Radius or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "2"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "MultiPipe", aliases: ["MultiPipes"], category: "SubD",
    summary: "Pipe several rails at once as SubD cages (Rhino 7)",
    prompt: "MultiPipe options — enter Radius or press Enter/Space to accept",
    options: [
      opt("Radius", "number", "1"),
      opt("Segments", "number", "8"),
    ],
  }),
  c({
    name: "ExtrudeSubD", aliases: [], category: "SubD",
    summary: "Extrude the top face of a SubD object (Rhino 7)",
    prompt: "ExtrudeSubD options — enter Height or press Enter/Space to accept",
    options: [
      opt("Height", "number", "10"),
      opt("Direction", "vec3", "0,0,1"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Bevel", aliases: ["SubDBevelFace"], category: "SubD",
    summary: "Bevel the top face/edge of a SubD object (Rhino 7)",
    prompt: "Bevel options — enter Ratio or press Enter/Space to accept",
    options: [opt("Distance", "number", "1"), opt("Ratio", "number", "0.15")],
  }),
  c({
    name: "Bridge", aliases: ["SubDBridge"], category: "SubD",
    summary: "Bridge two selected naked SubD edge chains with one strip",
    prompt: "Bridge — pick two equal naked edge chains on one or two SubDs, then Enter (Join=No requires two objects)",
    options: [opt("Segments", "number", "1"), opt("Join", "bool", "Yes")],
  }),
  c({
    name: "Crease", aliases: ["SubDHardCrease"], category: "SubD",
    summary: "Apply hard creases to the picked SubD control edges",
    prompt: "Crease — select SubD edges, then press Enter",
    options: [],
  }),
  c({
    name: "RemoveCrease", aliases: ["RemoveCreases"], category: "SubD",
    summary: "Remove hard creases from picked SubD control edges",
    prompt: "RemoveCrease — select SubD edges, then press Enter",
    options: [],
  }),
  c({
    name: "InsertEdge", aliases: ["InsertSubDEdge"], category: "SubD",
    summary: "Insert edges across one complete SubD quad ring",
    prompt: "InsertEdge — select one seed or full ring; Offset=.5 or OffsetMode=Absolute Offset=100mm",
    options: [
      opt("Type", "string", "Ring"), opt("Mode", "string", "Full"),
      opt("OffsetMode", "string", "Proportional"), opt("Offset", "number", ""),
    ],
  }),
  c({
    name: "Slide", aliases: ["SubDSlide"], category: "SubD",
    summary: "Slide interior SubD edges linearly across adjacent quads",
    prompt: "Slide — select a SubD edge or loop; enter a signed fraction or Distance with OffsetMode=Absolute",
    options: [
      opt("Distance", "number", ""),
      opt("OffsetMode", "string", "Proportional"),
      opt("Direction", "string", "Across"),
      opt("Smoothness", "number", "0"),
    ],
  }),
  c({
    name: "Stitch", aliases: ["SubDStitch"], category: "SubD",
    summary: "Join two SubDs along equal open boundaries",
    prompt: "Stitch — pick equal open chains of 1–4 naked edges per SubD; Location=Average, First or Second. TOMO Mode=ExactLoop SeamA=i:j SeamB=k:l: select shell then single planar cap (zero-based vertex IDs); consumes cap",
    options: [opt("Location", "string", "Average")],
  }),
  c({
    name: "Reflect", aliases: ["SubDReflectFace"], category: "SubD",
    summary: "Reflect a SubD object across a plane (Rhino 7)",
    prompt: "Reflect options — enter Point/Normal or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "1,0,0")],
  }),
  c({
    name: "OffsetSubD", aliases: ["SubDOffset"], category: "SubD",
    summary: "Copy selected SubDs along control normals; smooth surface distance is approximate",
    prompt: "OffsetSubD Offset=ControlPoints Distance=100mm [BothSides=Yes|No] [Solid=No]",
    interactive: false,
  }),
  c({
    name: "ToggleSubDDisplay", aliases: ["SubDDisplayToggle", "SubDBoxSmooth"], category: "SubD",
    summary: "Toggle a SubD between Smooth and Box Cage display (Rhino 7/9 Tab)",
    prompt: "SubDDisplayToggle options — Mode=toggle|smooth|box or press Enter/Space to toggle",
    options: [opt("Mode", "string", "toggle")],
  }),
  c({
    name: "QuadRemesh", aliases: ["QuadRemesher", "RemeshQuad"], category: "SubD",
    summary: "Remesh a mesh/SubD into a clean quad SubD cage (Rhino 7)",
    prompt: "QuadRemesh options — enter TargetFaces or press Enter/Space to accept",
    options: [opt("TargetFaces", "number", "200")],
  }),
  c({
    name: "Knife", aliases: ["SubDKnife"], category: "SubD",
    summary: "Split a quad strip at explicit control-edge crossings; no through-cut",
    prompt: "Select one SubD, pick each opposite edge crossing, then preview and apply",
    options: [],
  }),
  c({
    name: "MatchSubD", aliases: ["Match"], category: "SubD",
    summary: "Match control positions between equal-length SubD boundary edge chains",
    prompt: "MatchSubD — select source edges, Enter, target edges, Enter, then confirm preview",
    options: [],
  }),
  c({
    name: "SoftTransform", aliases: [], category: "SubD",
    summary: "Softly transform SubD vertices with a falloff around a centre (Rhino 7)",
    prompt: "SoftTransform options — enter Center/Delta/Radius or press Enter/Space",
    options: [
      opt("Center", "vec3", "0,0,5"),
      opt("Delta", "vec3", "0,0,5"),
      opt("Radius", "number", "10"),
    ],
  }),
  c({
    name: "SelSubD", aliases: ["SelectSubD", "SelSubDs"], category: "SubD",
    summary: "Select all SubD objects (Rhino 7)",
    prompt: "SelSubD — select every SubD object",
  }),
  // ---- Transform ----
  c({
    name: "Move", aliases: ["M"], category: "Transform",
    summary: "Move selected objects by a delta vector",
    prompt: "Move options — enter delta or press Enter/Space to accept",
    options: [opt("Delta", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({
    name: "Copy", aliases: ["C", "CO", "Cp"], category: "Transform",
    summary: "Copy selected objects by a delta vector",
    prompt: "Copy options — enter delta or press Enter/Space to accept",
    options: [opt("Delta", "vec3", "10,0,0")],
    interactive: true,
  }),
  c({
    name: "Rotate", aliases: ["RO"], category: "Transform",
    summary: "Rotate selected objects around an axis by an angle",
    prompt: "Rotate options — enter angle or press Enter/Space to accept",
    options: [
      opt("Angle", "number", "45"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "Scale", aliases: ["sc3"], category: "Transform",
    summary: "Scale selected objects uniformly by a factor",
    prompt: "Scale options — enter factor or press Enter/Space to accept",
    options: [opt("Factor", "number", "1.5"), opt("Center", "vec3", "0,0,0")],
    interactive: true,
  }),
  c({
    name: "Scale1D", aliases: ["S1", "sc", "sc1"], category: "Transform",
    summary: "Scale selected objects along a single axis",
    prompt: "Scale1D options — enter factor or press Enter/Space to accept",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "1,0,0"),
    ],
    interactive: true,
  }),
  c({
    name: "Mirror", aliases: ["MI", "Mi3"], category: "Transform",
    summary: "Mirror selected objects across a plane",
    prompt: "Mirror options — enter plane point/normal or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
    interactive: true,
  }),
  c({
    name: "Twist", aliases: [], category: "Transform",
    summary: "Twist selected objects around an axis",
    prompt: "Twist options — enter angle or press Enter/Space to accept",
    options: [
      opt("Angle", "number", "90"),
      opt("Center", "vec3", "0,0,0"),
      opt("Axis", "vec3", "0,0,1"),
    ],
    interactive: true,
  }),
  c({
    name: "ArrayLinear", aliases: ["LinearArray", "arrl"], category: "Transform",
    summary: "Array selected objects linearly (count × step)",
    prompt: "ArrayLinear options — enter count/step or press Enter/Space to accept",
    options: [opt("Count", "number", "3"), opt("Step", "vec3", "15,0,0")],
    interactive: true,
  }),
  c({
    name: "ArrayPolar", aliases: ["PolarArray"], category: "Transform",
    summary: "Array selected objects in polar coordinates around a center",
    prompt: "ArrayPolar options — enter count/angle or press Enter/Space to accept",
    options: [
      opt("Count", "number", "6"),
      opt("Center", "vec3", "0,0,0"),
      opt("Angle", "number", "360"),
    ],
    interactive: true,
  }),
  c({
    name: "Scale2D", aliases: ["S2", "sc2"], category: "Transform",
    summary: "Scale uniformly in world XY, leaving Z unchanged",
    prompt: "Scale2D — pick a base, then enter one factor or pick two reference points",
    options: [opt("Copy", "bool", "No")],
    interactive: true,
  }),
  c({
    name: "ScaleNU", aliases: [], category: "Transform",
    summary: "Non-uniform scale by XYZ factors about a point (Rhino 6)",
    prompt: "ScaleNU options - enter Factors=x,y,z or press Enter/Space to accept",
    options: [opt("Factors", "vec3", "2,1,1"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "Rotate3D", aliases: ["ro3"], category: "Transform",
    summary: "Rotate about an arbitrary 3D axis through a point (Rhino 6)",
    prompt: "Rotate3D options - enter angle/axis or press Enter/Space to accept",
    options: [
      opt("Angle", "number", "45"),
      opt("Axis", "vec3", "0,0,1"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Bend", aliases: [], category: "Transform",
    summary: "Bend selected objects along X into a circular arc (Rhino 6)",
    prompt: "Bend options - enter angle in degrees or press Enter/Space to accept",
    options: [opt("Angle", "number", "90")],
  }),
  c({
    name: "Taper", aliases: [], category: "Transform",
    summary: "Taper selected objects toward the top (Rhino 6)",
    prompt: "Taper options - enter TopScale or press Enter/Space to accept",
    options: [opt("TopScale", "number", "0.5")],
  }),
  c({
    name: "Stretch", aliases: [], category: "Transform",
    summary: "Stretch selected objects along an axis by a factor (Rhino 6)",
    prompt: "Stretch options - enter factor/axis or press Enter/Space to accept",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Axis", "vec3", "1,0,0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "Shear", aliases: [], category: "Transform",
    summary: "Shear selected objects (x/y offset per z) (Rhino 6)",
    prompt: "Shear options - enter ShearX/ShearY or press Enter/Space to accept",
    options: [opt("ShearX", "number", "0.2"), opt("ShearY", "number", "0")],
  }),
  c({
    name: "Align", aliases: [], category: "Transform",
    summary: "Align bounding-box centres of selected objects to a point (Rhino 6)",
    prompt: "Align options - enter target Point or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0")],
  }),
  c({
    name: "Distribute", aliases: [], category: "Transform",
    summary: "Distribute selected centres evenly between start and end (Rhino 6)",
    prompt: "Distribute options - enter Start/End points or press Enter/Space",
    options: [opt("Start", "vec3", "0,0,0"), opt("End", "vec3", "30,0,0")],
  }),
  c({
    name: "ProjectToCPlane", aliases: ["ProjectToPlane"], category: "Transform",
    summary: "Project selected points/objects onto the construction plane (Rhino 6)",
    prompt: "ProjectToCPlane options - enter plane Point/Normal or press Enter/Space",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "SetPt", aliases: ["xyz"], category: "Transform",
    summary: "Set selected coordinates to given values (Rhino 6)",
    prompt: "SetPt options - enter Point and SetX/SetY/SetZ or press Enter/Space",
    options: [
      opt("Point", "vec3", "0,0,0"),
      opt("SetX", "bool", "true"),
      opt("SetY", "bool", "true"),
      opt("SetZ", "bool", "true"),
    ],
  }),
  c({
    name: "Join", aliases: ["J"], category: "Solid",
    summary: "Join selected objects/curves into one object",
    prompt: "Join — select objects, press Enter/Space to join",
  }),
  c({
    name: "Explode", aliases: ["Expl", "ex"], category: "Transform",
    summary: "Explode selected objects/curves into their component parts",
    prompt: "Explode — select objects, press Enter/Space to explode",
  }),
  c({
    name: "Delete", aliases: ["Del"], category: "Transform",
    summary: "Delete selected objects",
    prompt: "Delete — select objects, press Enter/Space to delete",
  }),
  c({
    name: "Undo", aliases: ["U"], category: "Transform",
    summary: "Undo the last command (Ctrl+Z)",
    prompt: "Undo the last change",
    shortcut: "Ctrl+Z",
  }),
  c({
    name: "Redo", aliases: [], category: "Transform",
    summary: "Redo the undone command (Ctrl+Y)",
    prompt: "Redo the undone change",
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
    summary: "Slice selected solids with a plane",
    prompt: "SlicePlane options — enter plane point/normal or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),

  // ---- File ----
  c({
    name: "Import", aliases: ["Imp"], category: "File",
    summary: "Import geometry from a file (DXF/PLY/OBJ/STL/STEP/IGES/JSON)",
    prompt: "Import — choose a file to import",
  }),
  c({
    name: "ExportSTEP", aliases: ["Export"], category: "File",
    summary: "Export selected/all geometry as STEP AP214",
    prompt: "ExportSTEP — choose a .step destination",
  }),
  c({
    name: "ExportIGES", aliases: ["ExportIges"], category: "File",
    summary: "Export geometry as IGES",
    prompt: "ExportIGES — choose a .iges destination",
  }),
  c({
    name: "ExportOBJ", aliases: [], category: "File",
    summary: "Export geometry as OBJ triangles",
    prompt: "ExportOBJ — choose a .obj destination",
  }),
  c({
    name: "ExportSTL", aliases: [], category: "File",
    summary: "Export geometry as STL triangles",
    prompt: "ExportSTL — choose a .stl destination",
  }),
  c({
    name: "ExportDXF", aliases: ["ExportDxf"], category: "File",
    summary: "Export geometry as DXF (3DFACE meshes + POLYLINE curves)",
    prompt: "ExportDXF — choose a .dxf destination",
  }),
  c({
    name: "ExportCAD", aliases: ["ExportDXF", "CADExport", "DXFExport", "导出CAD"], category: "File",
    summary: "Export scene or selection to AutoCAD R2000 DXF with exact ACI layer colors",
    prompt: "ExportCAD — export curves, meshes & annotations to .dxf",
  }),
  c({
    name: "ExportSKP", aliases: ["ExportSketchUp", "SKPExport", "导出SKP"], category: "File",
    summary: "Export scene or selection to SketchUp (.skp VFF 2021+ or 2017 Classic)",
    prompt: "ExportSKP options — Format=vff|2017 SelectedOnly=No|Yes TessellateExact=No|Yes",
    options: [opt("Format", "string", "vff"), opt("SelectedOnly", "bool", "false"), opt("TessellateExact", "bool", "false")],
  }),
  c({
    name: "ExportGLTF", aliases: ["ExportGltf"], category: "File",
    summary: "Export meshes as glTF JSON (.gltf, embedded binary buffer)",
    prompt: "ExportGLTF — choose a .gltf destination",
  }),
  c({
    name: "ExportGLB", aliases: ["ExportGlb"], category: "File",
    summary: "Export meshes as binary glTF (.glb)",
    prompt: "ExportGLB — choose a .glb destination",
  }),
  c({
    name: "ExportPLY", aliases: ["ExportPly"], category: "File",
    summary: "Export meshes as PLY triangles",
    prompt: "ExportPLY — choose a .ply destination",
  }),
  c({
    name: "ExportSVG", aliases: ["ExportSvg"], category: "File",
    summary: "Export all visible document geometry as a top-view SVG (includes locked objects; no previews or annotations)",
    prompt: "ExportSVG — choose a .svg destination",
  }),
  c({
    name: "ExportPDF", aliases: ["ExportPdf"], category: "File",
    summary: "Export all visible document geometry as a top-view PDF (includes locked objects; no previews or annotations)",
    prompt: "ExportPDF — choose a .pdf destination",
  }),
  c({
    name: "Export3DM", aliases: ["Export3dm"], category: "File",
    summary: "TOMO 交换格式（非 Rhino 原生 3DM） / TOMO exchange (not native Rhino 3DM)",
    prompt: "Export3DM — TOMO exchange only, not native Rhino 3DM",
  }),
  c({
    name: "ImportDXF", aliases: ["ImportDxf"], category: "File",
    summary: "Import geometry from a DXF file (3DFACE/POLYLINE/LINE)",
    prompt: "ImportDXF — choose a .dxf file to import",
  }),
  c({
    name: "ImportCAD", aliases: ["ImportDXF", "CADImport", "DXFImport", "导入CAD"], category: "File",
    summary: "Import ASCII DXF layers and geometry. Default DWG: header check only; save as ASCII DXF to import.",
    prompt: "ImportCAD — choose ASCII DXF to import, or DWG to check its header in the default build",
  }),
  c({
    name: "ImportSKP", aliases: ["ImportSketchUp", "SKPImport", "导入SKP"], category: "File",
    summary: "Import SketchUp (.skp VFF 2021+ / Classic 3-2020) meshes, loose curves & tags into TOMO3D",
    prompt: "ImportSKP — choose a .skp file to import",
  }),
  c({
    name: "ImportPLY", aliases: ["ImportPly"], category: "File",
    summary: "Import mesh geometry from a PLY file",
    prompt: "ImportPLY — choose a .ply file to import",
  }),
  c({
    name: "Options", aliases: ["Opt", "Preferences", "Settings", "op", "Graphics", "高级显示"], category: "File",
    summary: "Open the Rhino Options dialog",
    prompt: "Options — open Rhino Options (Units, Grid, Display, Modeling Aids, Aliases)",
    shortcut: "Ctrl+,",
  }),
  c({
    name: "ViewCaptureToFile", aliases: ["Capture", "Screenshot", "RenderPNG"], category: "File",
    summary: "Capture current 3D viewport to a high-res PNG image",
    prompt: "ViewCaptureToFile — capture the current viewport to a PNG image",
  }),

  // ---- Selection & Visibility ----
  c({
    name: "SelAll", aliases: ["Sel"], category: "Select",
    summary: "Select all objects",
    prompt: "SelAll — select every object",
  }),
  c({
    name: "SelNone", aliases: [], category: "Select",
    summary: "Clear the selection",
    prompt: "SelNone — deselect everything",
  }),
  c({
    name: "SelLast", aliases: ["ss"], category: "Select",
    summary: "Select the last created/modified objects",
    prompt: "SelLast — select the most recent objects",
  }),
  c({
    name: "InvertSubObjects", aliases: [], category: "Select",
    summary: "Invert SubD control selections by owner and component type",
    prompt: "InvertSubObjects — preselect SubD faces, edges or vertices",
  }),
  c({
    name: "Invert", aliases: ["Inv"], category: "Select",
    summary: "Invert the current selection",
    prompt: "Invert — flip the selection",
  }),
  c({
    name: "SelCrv", aliases: [], category: "Select",
    summary: "Select all curves",
    prompt: "SelCrv — select every curve",
  }),
  c({
    name: "SelSrf", aliases: [], category: "Select",
    summary: "Select all surfaces",
    prompt: "SelSrf — select every surface",
  }),
  c({
    name: "SelPolysrf", aliases: ["SelPsrf", "选取多重曲面"], category: "Select",
    summary: "Select all polysurfaces (closed solids)",
    prompt: "SelPolysrf — select every polysurface",
  }),
  c({
    name: "Hide", aliases: ["H"], category: "Visibility",
    summary: "Hide selected objects",
    prompt: "Hide — hide selected objects",
  }),
  c({
    name: "Show", aliases: [], category: "Visibility",
    summary: "Show hidden objects (or selected hidden objects)",
    prompt: "Show — unhide objects",
  }),
  c({
    name: "Isolate", aliases: ["Iso"], category: "Visibility",
    summary: "Isolate selected objects (hide everything else)",
    prompt: "Isolate — hide all but the selection",
  }),
  c({
    name: "Lock", aliases: [], category: "Visibility",
    summary: "Lock selected objects from selection/editing",
    prompt: "Lock — lock selected objects",
  }),
  c({
    name: "Unlock", aliases: [], category: "Visibility",
    summary: "Unlock locked objects",
    prompt: "Unlock — unlock objects",
  }),
  c({
    name: "ShowSelected", aliases: ["shows"], category: "Visibility",
    summary: "Show only the selected hidden objects",
    prompt: "ShowSelected — select hidden objects first",
  }),
  c({
    name: "Unisolate", aliases: [], category: "Visibility",
    summary: "Undo Isolate and restore previously hidden objects",
    prompt: "Unisolate — restore the pre-Isolate visibility",
  }),
  c({
    name: "LayIso", aliases: ["IsolateLayer", "LayerIsolate", "隔离图层"], category: "Visibility",
    summary: "Isolate the layer(s) of the selected objects (hide all other layers)",
    prompt: "LayIso — isolate layer(s) of selected objects",
  }),
  c({
    name: "LayUniso", aliases: ["UnisolateLayer", "LayerUnisolate", "取消隔离"], category: "Visibility",
    summary: "Restore only the visibility changed by LayIso in the open document",
    prompt: "LayUniso — exit layer isolation without showing unrelated hidden objects",
  }),
  c({
    name: "UnlockSelected", aliases: ["unls"], category: "Visibility",
    summary: "Unlock only the selected locked objects",
    prompt: "UnlockSelected — select locked objects first",
  }),
  c({
    name: "HideSwap", aliases: [], category: "Visibility",
    summary: "Swap visibility: hide shown objects, show hidden ones",
    prompt: "HideSwap — invert object visibility",
  }),
  c({
    name: "LockSwap", aliases: [], category: "Visibility",
    summary: "Swap lock state: lock unlocked objects, unlock locked ones",
    prompt: "LockSwap — invert object lock state",
  }),

  // ---- Rhino 6 selection filters ----
  c({
    name: "SelPrev", aliases: ["SelPrevious"], category: "Select",
    summary: "Select the objects that were selected previously",
    prompt: "SelPrev — restore the previous selection",
  }),
  c({
    name: "SelPt", aliases: ["SelPoint"], category: "Select",
    summary: "Select point objects",
    prompt: "SelPt — select every point object",
  }),
  c({
    name: "SelOpenCrv", aliases: ["SelOpenCurve"], category: "Select",
    summary: "Select open curves",
    prompt: "SelOpenCrv — select every open curve",
  }),
  c({
    name: "SelClosedCrv", aliases: ["SelClosedCurve"], category: "Select",
    summary: "Select closed curves",
    prompt: "SelClosedCrv — select every closed curve",
  }),
  c({
    name: "SelLine", aliases: [], category: "Select",
    summary: "Select line curves",
    prompt: "SelLine — select every line",
  }),
  c({
    name: "SelPolyline", aliases: [], category: "Select",
    summary: "Select polyline curves",
    prompt: "SelPolyline — select every polyline",
  }),
  c({
    name: "SelOpenPolysrf", aliases: ["SelOpenPsrf"], category: "Select",
    summary: "Select open meshes/polysurfaces",
    prompt: "SelOpenPolysrf — select every open polysurface",
  }),
  c({
    name: "SelClosedPolysrf", aliases: ["SelClosedPsrf"], category: "Select",
    summary: "Select closed meshes/polysurfaces (solids)",
    prompt: "SelClosedPolysrf — select every closed polysurface",
  }),
  c({
    name: "SelMesh", aliases: [], category: "Select",
    summary: "Select mesh objects",
    prompt: "SelMesh — select every mesh",
  }),
  c({
    name: "SelLayer", aliases: ["选择图层"], category: "Select",
    summary: "Select objects on a layer",
    prompt: "SelLayer — enter Layer=Name to select its objects",
    options: [opt("Layer", "string", "Default")],
  }),
  c({
    name: "SelColor", aliases: [], category: "Select",
    summary: "Select objects by display color",
    prompt: "SelColor — enter r/g/b (0-255) or Color=#rrggbb",
    options: [opt("r", "number", "170"), opt("g", "number", "175"), opt("b", "number", "182")],
  }),
  c({
    name: "SelName", aliases: [], category: "Select",
    summary: "Select objects whose name matches a pattern",
    prompt: "SelName — enter Name=pattern (case-insensitive substring)",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelDup", aliases: ["SelDuplicate"], category: "Select",
    summary: "Select duplicate objects",
    prompt: "SelDup — select every duplicated object",
  }),
  c({
    name: "SelShortCrv", aliases: ["SelShortCurve"], category: "Select",
    summary: "Select curves shorter than a length",
    prompt: "SelShortCrv — enter Length=maximum curve length",
    options: [opt("Length", "number", "5")],
  }),
  c({
    name: "SelSmall", aliases: [], category: "Select",
    summary: "Select objects smaller than a size",
    prompt: "SelSmall — enter Size=maximum bounding-box diagonal",
    options: [opt("Size", "number", "5")],
  }),
  c({
    name: "SelVisible", aliases: [], category: "Select",
    summary: "Select all visible objects",
    prompt: "SelVisible — select every visible object",
  }),

  // ---- Groups ----
  c({
    name: "Group", aliases: ["G", "gg"], category: "Group",
    summary: "Group selected objects",
    prompt: "Group — enter Name= (optional) to group the selection",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "Ungroup", aliases: ["UG"], category: "Group",
    summary: "Remove selected objects from their groups",
    prompt: "Ungroup — dissolve the groups of the selected objects",
  }),
  c({
    name: "AddToGroup", aliases: [], category: "Group",
    summary: "Add selected objects to a group",
    prompt: "AddToGroup — enter Name=GroupName",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "RemoveFromGroup", aliases: [], category: "Group",
    summary: "Remove selected objects from a group",
    prompt: "RemoveFromGroup — enter Name=GroupName",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelGroup", aliases: [], category: "Group",
    summary: "Select all objects in the groups of the selection",
    prompt: "SelGroup — select a grouped object, or enter Name=GroupName",
    options: [opt("Name", "string", "")],
  }),

  // ---- Block instances ----
  c({
    name: "Block", aliases: ["BlockDefine"], category: "Block",
    summary: "Create a block definition from the selection and insert an instance",
    prompt: "Block — enter Name= and BasePoint= for the new block",
    options: [opt("Name", "string", ""), opt("BasePoint", "vec3", "0,0,0")],
  }),
  c({
    name: "Insert", aliases: ["InsertBlock"], category: "Block",
    summary: "Insert a block instance",
    prompt: "Insert — enter Name=Block and Point=",
    options: [
      opt("Name", "string", ""),
      opt("Point", "vec3", "0,0,0"),
      opt("Scale", "number", "1"),
      opt("Members", "string", "Merged", "Members (Merged/Separate)"),
      opt("Angle", "number", "0"),
    ],
  }),
  c({
    name: "ExplodeBlock", aliases: [], category: "Block",
    summary: "Explode selected block instances back into geometry",
    prompt: "ExplodeBlock — select block instances to explode",
  }),
  c({
    name: "BlockManager", aliases: ["Blocks"], category: "Block",
    summary: "List block definitions/instances, or select instances by name",
    prompt: "BlockManager — enter Name= to select instances, or run plain to list",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "SelBlockInstance", aliases: ["SelBlock"], category: "Block",
    summary: "Select all block instances",
    prompt: "SelBlockInstance — select every inserted block instance",
  }),

  // ---- Construction plane (CPlane) ----
  c({
    name: "CPlaneWorldTop", aliases: ["CPlaneTop"], category: "CPlane",
    summary: "Set the CPlane to World Top",
    prompt: "CPlaneWorldTop — construction plane back to World Top",
  }),
  c({
    name: "CPlaneWorldFront", aliases: ["CPlaneFront"], category: "CPlane",
    summary: "Set the CPlane to World Front",
    prompt: "CPlaneWorldFront — construction plane to World Front",
  }),
  c({
    name: "CPlaneWorldRight", aliases: ["CPlaneRight"], category: "CPlane",
    summary: "Set the CPlane to World Right",
    prompt: "CPlaneWorldRight — construction plane to World Right",
  }),
  c({
    name: "CPlane3Pt", aliases: ["CPlane3Points"], category: "CPlane",
    summary: "Set the CPlane through three points",
    prompt: "CPlane3Pt — enter Origin= XPoint= YPoint=",
    options: [opt("Origin", "vec3", "0,0,0"), opt("XPoint", "vec3", "1,0,0"), opt("YPoint", "vec3", "0,1,0")],
  }),
  c({
    name: "CPlaneOrigin", aliases: [], category: "CPlane",
    summary: "Move the CPlane origin, keeping its axes",
    prompt: "CPlaneOrigin — enter Point=",
    options: [opt("Point", "vec3", "0,0,0")],
  }),
  c({
    name: "CPlaneObject", aliases: [], category: "CPlane",
    summary: "Set the CPlane to a selected planar object",
    prompt: "CPlaneObject — select a planar mesh/surface first",
  }),
  c({
    name: "CPlanePrevious", aliases: ["CPlanePrev"], category: "CPlane",
    summary: "Go to the previous CPlane",
    prompt: "CPlanePrevious — step back in CPlane history",
  }),
  c({
    name: "CPlaneNext", aliases: [], category: "CPlane",
    summary: "Go to the next CPlane",
    prompt: "CPlaneNext — step forward in CPlane history",
  }),
  c({
    name: "NamedCPlane", aliases: ["NCPlane"], category: "CPlane",
    summary: "Save/restore/delete named CPlanes",
    prompt: "NamedCPlane — enter Name= (restores or saves), Action=save|restore|delete",
    options: [opt("Name", "string", ""), opt("Action", "string", "")],
  }),

  // ---- History ----
  c({
    name: "RecordHistory", aliases: ["History"],
    category: "Edit",
    summary: "Toggle history recording (parent→child updates)",
    prompt: "RecordHistory — toggle history recording on/off",
  }),
  c({
    name: "PurgeHistory", aliases: [],
    category: "Edit",
    summary: "Delete all recorded history",
    prompt: "PurgeHistory — clear the history record",
  }),

  // ---- Analysis ----
  c({
    name: "What", aliases: [], category: "Analysis",
    summary: "Report properties of selected objects",
    prompt: "What — select objects to inspect",
  }),
  c({
    name: "Distance", aliases: ["Dist"], category: "Analysis",
    summary: "Measure distance between points/objects",
    prompt: "Distance — pick two points or objects",
  }),
  c({
    name: "BoundingBox", aliases: ["BBox"], category: "Analysis",
    summary: "Show the bounding box of selected objects",
    prompt: "BoundingBox — select objects to measure",
  }),
  c({
    name: "Volume", aliases: ["Vol"], category: "Analysis",
    summary: "Compute volume of selected solids",
    prompt: "Volume — select closed solids",
  }),
  c({
    name: "Area", aliases: [], category: "Analysis",
    summary: "Compute area of selected objects",
    prompt: "Area — select objects to measure",
  }),
  c({
    name: "Length", aliases: ["Len"], category: "Analysis",
    summary: "Measure one preselected straight Line (Rhino controls)",
    prompt: "Length - select one Line first",
  }),
  c({
    name: "Angle", aliases: [], category: "Analysis",
    summary: "Report the 3D angle between two lines defined by four picks (Rhino controls)",
    prompt: "Angle - pick the start and end of each of two lines",
  }),
  c({
    name: "AreaCentroid", aliases: [], category: "Analysis",
    summary: "Report the surface-area centroid of selected meshes (Rhino 6)",
    prompt: "AreaCentroid - select meshes to measure",
  }),
  c({
    name: "VolumeCentroid", aliases: [], category: "Analysis",
    summary: "Report the volume centroid of selected solids (Rhino 6)",
    prompt: "VolumeCentroid - select closed solids to measure",
  }),
  c({
    name: "Check", aliases: [], category: "Analysis",
    summary: "Check mesh diagnostics: closed, degenerate, volume (Rhino 6)",
    prompt: "Check - select meshes to validate",
  }),
  c({
    name: "ShowEdges", aliases: [], category: "Analysis",
    summary: "Toggle mesh edge display (Rhino 6)",
    prompt: "ShowEdges options - Mode=toggle/on/off or press Enter/Space to toggle",
    options: [opt("Mode", "string", "toggle")],
  }),
  c({
    name: "Zebra", aliases: [], category: "Analysis",
    summary: "Zebra reflection-stripe analysis display",
    prompt: "Zebra options - Frequency=<stripes> or press Enter/Space to accept",
    options: [opt("Frequency", "number", "18")],
  }),
  c({
    name: "EMap", aliases: [], category: "Analysis",
    summary: "Environment (sphere-map) reflection analysis display",
    prompt: "EMap options - Grid=<checker density> or press Enter/Space to accept",
    options: [opt("Grid", "number", "24")],
  }),
  c({
    name: "DraftAngle", aliases: [], category: "Analysis",
    summary: "Draft-angle colour-ramp analysis display",
    prompt: "DraftAngle options - Direction=0,0,1 MinAngle=-10 MaxAngle=10 or press Enter/Space to accept",
    options: [opt("Direction", "vec3", "0,0,1"), opt("MinAngle", "number", "-10"), opt("MaxAngle", "number", "10")],
  }),
  c({
    name: "CurvatureGraph", aliases: ["COn"], category: "Analysis",
    summary: "Curvature comb hairline overlay",
    prompt: "CurvatureGraph options - Scale=<multiplier> or press Enter/Space to toggle",
    options: [opt("Scale", "number", "1")],
  }),
  c({
    name: "Dir", aliases: [], category: "Analysis",
    summary: "Show face normal arrows; Flip reverses them",
    prompt: "Dir options - Flip=true|false (omit to toggle the arrows)",
    options: [opt("Flip", "bool", "false")],
  }),
  c({
    name: "Weld", aliases: [], category: "Edit",
    summary: "Merge coincident mesh vertices",
    prompt: "Weld options - Tolerance=<distance> or press Enter/Space to accept",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "Unweld", aliases: [], category: "Edit",
    summary: "Split shared mesh vertices into a flat-shaded soup",
    prompt: "Unweld - press Enter/Space to split the selected mesh",
  }),
  c({
    name: "ReduceMesh", aliases: [], category: "Edit",
    summary: "Decimate the selected mesh toward a target percentage",
    prompt: "ReduceMesh options - Percentage=50 or press Enter/Space to accept",
    options: [opt("Percentage", "number", "50")],
  }),
  c({
    name: "FillMeshHoles", aliases: ["FillHole"], category: "Edit",
    summary: "Cap open boundary loops of the selected mesh",
    prompt: "FillMeshHoles options - MaxEdges=1024 or press Enter/Space to accept",
    options: [opt("MaxEdges", "number", "1024")],
  }),
  c({
    name: "RepairMesh", aliases: [], category: "Edit",
    summary: "Weld, cull degenerates, unify winding and fill holes",
    prompt: "RepairMesh options - Tolerance=0.0001 or press Enter/Space to accept",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "Help", aliases: [], category: "Analysis",
    summary: "Show command help and shortcuts",
    prompt: "Help — list commands, aliases and shortcuts",
  }),

  // ---- View ----
  c({
    name: "ZoomExtents", aliases: ["ZE", "ZEA"], category: "View",
    summary: "Zoom to fit all visible objects",
    prompt: "ZoomExtents — fit the whole model in view",
  }),
  c({
    name: "ZoomSelected", aliases: ["ZS", "ZSA", "zz"], category: "View",
    summary: "Zoom to fit the current selection",
    prompt: "ZoomSelected — fit the selection in view",
  }),
  c({
    name: "Zoom",
    aliases: ["Z"],
    category: "View",
    summary: "Zoom the view (drag a window or enter a factor)",
    prompt: "Zoom — drag a window or enter a zoom factor",
  }),
  c({
    name: "ZoomTarget",
    aliases: ["ZT"],
    category: "View",
    summary: "Zoom centred on the target point under the cursor",
    prompt: "ZoomTarget — zoom centred on the picked target point",
  }),
  c({
    name: "DisplayModes",
    aliases: ["DisplayAttrsMgr"],
    category: "Display",
    summary: "Open the display modes / display attributes manager",
    prompt: "DisplayModes — choose or edit the display mode",
  }),
  c({
    name: "Planar",
    aliases: ["P"],
    category: "Edit",
    summary: "Make the selected faces or objects planar",
    prompt: "Planar — flatten the selection onto a plane",
  }),
  c({
    name: "Snap",
    aliases: ["S"],
    category: "Display",
    summary: "Toggle object snap (Osnap) on or off",
    prompt: "Snap — toggle object snap",
  }),
  c({
    name: "SelWindow",
    aliases: ["W"],
    category: "Select",
    summary: "Select objects completely inside a window",
    prompt: "SelWindow — drag a window to select objects inside it",
  }),
  c({
    name: "4View", aliases: ["FourView"], category: "View",
    summary: "Show the 4-viewport layout (Top/Front/Right/Perspective)",
    prompt: "4View — switch to four viewports",
  }),
  c({
    name: "Top", aliases: [], category: "View",
    summary: "Switch to the Top viewport",
    prompt: "Top — top view",
  }),
  c({
    name: "Front", aliases: [], category: "View",
    summary: "Switch to the Front viewport",
    prompt: "Front — front view",
  }),
  c({
    name: "Right", aliases: [], category: "View",
    summary: "Switch to the Right viewport",
    prompt: "Right — right side view",
  }),
  c({
    name: "Perspective", aliases: [], category: "View",
    summary: "Switch to the Perspective viewport (single view)",
    prompt: "Perspective — single perspective viewport",
  }),
  c({
    name: "Bottom", aliases: [], category: "View",
    summary: "Switch to the Bottom viewport",
    prompt: "Bottom — bottom view",
  }),
  c({
    name: "Back", aliases: [], category: "View",
    summary: "Switch to the Back viewport",
    prompt: "Back — back view",
  }),
  c({
    name: "Left", aliases: [], category: "View",
    summary: "Switch to the Left viewport",
    prompt: "Left — left side view",
  }),
  c({
    name: "Isometric", aliases: [], category: "View",
    summary: "Switch to the Isometric viewport",
    prompt: "Isometric — isometric view",
  }),
  c({
    name: "ClippingPlane", aliases: ["clip", "sectioncut"], category: "View",
    summary: "Create/toggle a clipping (section cut) plane in the viewport",
    prompt: "ClippingPlane options — enter plane point/normal or press Enter/Space to accept",
    options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  // ---- Rhino 8 ClippingSections / ClippingDrawings & AutoCPlane (R8-1B) ----
  c({
    name: "ShrinkWrap", aliases: ["Shrinkwrap"], category: "Solid",
    summary: "Create a tight-fitting wrap mesh around the selection (Rhino 8)",
    prompt: "ShrinkWrap options - enter EdgeLength/Offset or press Enter/Space to accept",
    options: [opt("EdgeLength", "number", "0"), opt("Offset", "number", "0")],
  }),
  c({
    name: "ClippingSections", aliases: ["ClippingSection"], category: "View",
    summary: "Create and manage named clipping sections (Rhino 8)",
    prompt: "ClippingSections options - enter Origin/Normal (or Axis/Position) and Name, or press Enter/Space",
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
    summary: "Show/update the linked 2D drawing curves of the clipping sections (Rhino 8)",
    prompt: "ClippingDrawings - recompute and show section drawings for the clipping sections",
  }),
  c({
    name: "ExtractClippingSections", aliases: ["ExtractClippingSection"], category: "Drafting",
    summary: "Extract the cut curves of the clipping sections into the scene (Rhino 8)",
    prompt: "ExtractClippingSections - extract section cut curves (selected section, or all)",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "ExtractClippingSlices", aliases: ["ExtractClippingSlice"], category: "Drafting",
    summary: "Extract flat slice meshes from the closed loops of the clipping sections (Rhino 8)",
    prompt: "ExtractClippingSlices - extract flat slice meshes (selected section, or all)",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "UpdateClippingDrawings", aliases: ["UpdateClippingDrawing"], category: "Drafting",
    summary: "Refresh every clipping-section drawing from the current model (Rhino 8)",
    prompt: "UpdateClippingDrawings - recompute all section drawings and extracted curves",
  }),
  c({
    name: "ClearClippingSections", aliases: ["ClearClippingSection"], category: "View",
    summary: "Remove all clipping sections (Rhino 8)",
    prompt: "ClearClippingSections - remove every clipping section",
  }),
  c({
    name: "SaveClippingSectionViews", aliases: ["SaveClippingSectionView"], category: "View",
    summary: "Save a named camera view onto each clipping section (Rhino 8)",
    prompt: "SaveClippingSectionViews - save a NamedView looking along each section normal",
  }),
  c({
    name: "SaveClippingSectionCPlanes", aliases: ["SaveClippingSectionCPlane"], category: "CPlane",
    summary: "Save a named CPlane for each clipping section (Rhino 8)",
    prompt: "SaveClippingSectionCPlanes - save named CPlanes from the clipping sections",
  }),
  c({
    name: "ViewClippingSections", aliases: ["ViewClippingSection"], category: "View",
    summary: "Show/hide the clipping-section planes in the viewport (Rhino 8)",
    prompt: "ViewClippingSections - toggle section-plane visibility in the viewport",
    options: [opt("Name", "string", ""), opt("Visible", "string", "")],
  }),
  c({
    name: "AutoCPlane", aliases: ["AutoCPl"], category: "CPlane",
    summary: "Set the CPlane automatically to a selected/picked face (Rhino 8)",
    prompt: "AutoCPlane options - enter FaceIndex, or press Enter/Space to use the selection",
    options: [opt("FaceIndex", "number", "-1")],
  }),
  c({
    name: "SelClippingPlane", aliases: ["SelClippingSections", "SelSection"], category: "Select",
    summary: "Select (cycle) a clipping plane/section (Rhino 8)",
    prompt: "SelClippingPlane - press Enter/Space to cycle, or enter Name= to select",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "Turntable", aliases: ["orbit", "spin"], category: "View",
    summary: "Orbit the viewport continuously for presentation (turntable)",
    prompt: "Turntable — orbit/presentation spin of the viewport",
    options: [opt("Speed", "number", "30")],
  }),
  c({
    name: "NamedView", aliases: ["nv", "views", "bookmark"], category: "View",
    summary: "Save/restore named camera bookmarks for the viewport",
    prompt: "NamedView — toggle the Named Views panel (save, restore or delete camera bookmarks)",
  }),

  // ---- Display & modeling aids ----
  c({
    name: "Shaded", aliases: [], category: "Display",
    summary: "Set display mode to Shaded",
    prompt: "Shaded — shaded display mode",
  }),
  c({
    name: "Wireframe", aliases: [], category: "Display",
    summary: "Set display mode to Wireframe",
    prompt: "Wireframe — wireframe display mode",
  }),
  c({
    name: "Ghosted", aliases: [], category: "Display",
    summary: "Set display mode to Ghosted (transparent shaded)",
    prompt: "Ghosted — ghosted display mode",
  }),
  c({
    name: "XRay", aliases: [], category: "Display",
    summary: "Set display mode to X-Ray",
    prompt: "XRay — x-ray display mode",
  }),
  c({
    name: "Rendered", aliases: [], category: "Display",
    summary: "Set display mode to Rendered",
    prompt: "Rendered — rendered display mode",
  }),
  c({
    name: "Arctic", aliases: ["WhiteModel"], category: "Display",
    summary: "Switch viewport to Rhino Arctic white-model AO mode",
    prompt: "Arctic — white-model display mode",
  }),
  c({
    name: "Technical", aliases: ["Tech"], category: "Display",
    summary: "Switch viewport to Rhino Technical drafting mode",
    prompt: "Technical — architectural drafting display mode",
  }),
  c({
    name: "Pen", aliases: ["Sketch"], category: "Display",
    summary: "Switch viewport to Rhino Pen architectural sketch mode",
    prompt: "Pen — hand-drawn pen sketch display mode",
  }),
  c({
    name: "Artistic", aliases: ["ArtisticModel"], category: "Display",
    summary: "Switch viewport to Artistic warm parchment / sepia clay mode (Rhino 6)",
    prompt: "Artistic — warm parchment paper with sepia clay shading",
  }),
  c({
    name: "Monochrome", aliases: ["Mono"], category: "Display",
    summary: "Switch viewport to Monochrome crisp-white architectural clay mode (Rhino 6)",
    prompt: "Monochrome — crisp-white paper with alabaster clay shading",
  }),

  // ---- Wave R9-1B: Rhino 9 Concept / TomoAI / V9 commands ----
  c({
    name: "Concept", aliases: ["ConceptModel"], category: "Display",
    summary: "Switch viewport to Rhino 9 Concept mode: #dce6f0 blue-gray sky, matte clay, charcoal creases",
    prompt: "Concept — Rhino 9 concept display mode (blue-gray sky, matte shading, charcoal outlines)",
  }),
  c({
    name: "GlobalEdgeContinuity", aliases: ["EdgeContinuity"], category: "Analysis",
    summary: "Report global edge continuity (naked/non-manifold/sharp edges) across the model (Rhino 9)",
    prompt: "GlobalEdgeContinuity options — enter crease angle (deg) or press Enter/Space to accept",
    options: [opt("Angle", "number", "30"), opt("Tolerance", "number", "0.5")],
  }),
  c({
    name: "Elmo", aliases: ["ElmoEdgeLoop"], category: "SubD",
    summary: "Move a SubD edge loop by a delta (Rhino 9 Elmo)",
    prompt: "Elmo options — enter FaceIndex/Delta or press Enter/Space to accept",
    options: [opt("FaceIndex", "number", "-1"), opt("Delta", "vec3", "0,0,1"), opt("Distance", "number", "1")],
  }),
  c({
    name: "InflateCrv", aliases: ["InflateCurve"], category: "Curve",
    summary: "Inflate a curve outward from its centroid by a distance (Rhino 9)",
    prompt: "InflateCrv — select a curve, enter Distance or press Enter/Space to accept",
    options: [opt("Distance", "number", "1"), opt("Center", "vec3", "0,0,0")],
  }),
  c({
    name: "StretchCrv", aliases: ["StretchCurve"], category: "Curve",
    summary: "Stretch a curve along an axis about a center point (Rhino 9)",
    prompt: "StretchCrv — select a curve, enter Factor/Axis/Center or press Enter/Space to accept",
    options: [
      opt("Factor", "number", "1.5"),
      opt("Axis", "vec3", "1,0,0"),
      opt("Center", "vec3", "0,0,0"),
    ],
  }),
  c({
    name: "BatchRenderNamedViews", aliases: ["BatchRender"], category: "Render",
    summary: "Capture a PNG render for every named view in sequence (Rhino 9)",
    prompt: "BatchRenderNamedViews — render every saved named view to PNG in turn",
    options: [opt("Prefix", "string", "tomo3d"), opt("Scale", "number", "1")],
  }),
  c({
    name: "TomoAI", aliases: ["AI", "Tomo3DAI", "Tomo", "图谋AI"], category: "AI",
    summary: "Open TOMO AI · 图谋智能 (BYOK + SKILL.md architectural copilot)",
    prompt: "TomoAI — describe CAD in words, e.g. TomoAI Prompt=\"12m twisted glass pavilion\"",
    options: [opt("Prompt", "string", "")],
  }),
  c({
    name: "FillSubD", aliases: ["FillSubDs"], category: "SubD",
    summary: "Fill holes in a SubD object, closing its cage (Rhino 9)",
    prompt: "FillSubD — select a SubD object, press Enter/Space to fill its holes",
    options: [opt("Tolerance", "number", "0.0001")],
  }),
  c({
    name: "SoftTransformSrf", aliases: ["SoftTransformSurface"], category: "SubD",
    summary: "Soft-transform a surface/SubD with a falloff around a center (Rhino 9)",
    prompt: "SoftTransformSrf options — enter Center/Delta/Radius or press Enter/Space to accept",
    options: [
      opt("Center", "vec3", "0,0,5"),
      opt("Delta", "vec3", "0,0,5"),
      opt("Radius", "number", "10"),
    ],
  }),
  // ---- Rhino 6 scene lights ----
  c({
    name: "PointLight", aliases: ["PtLight"], category: "Render",
    summary: "Create a point light at a position (Rhino 6)",
    prompt: "PointLight options - enter Position/Target/Intensity or press Enter/Space to accept",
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
    summary: "Create a spotlight aimed from a position to a target (Rhino 6)",
    prompt: "Spotlight options - enter Position/Target/Angle or press Enter/Space to accept",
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
    summary: "Create a directional (parallel-ray) light (Rhino 6)",
    prompt: "DirectionalLight options - enter Position/Target or press Enter/Space to accept",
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
  }),
  c({
    name: "LinearLight", aliases: ["LineLight"], category: "Render",
    summary: "Create a linear (strip) area light (Rhino 6)",
    prompt: "LinearLight options - enter Position/Target/Distance or press Enter/Space to accept",
    options: [
      opt("Position", "vec3", "0,-15,35"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "2"),
      opt("Distance", "number", "24"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "false"),
      opt("Name", "string", ""),
    ],
  }),
  c({
    name: "RectangularLight", aliases: ["RectLight", "AreaLight"], category: "Render",
    summary: "Create a rectangular area light (Rhino 6)",
    prompt: "RectangularLight options - enter Position/Target/Distance or press Enter/Space to accept",
    options: [
      opt("Position", "vec3", "0,-15,35"),
      opt("Target", "vec3", "0,0,0"),
      opt("Color", "string", "#ffffff"),
      opt("Intensity", "number", "2"),
      opt("Distance", "number", "24"),
      opt("Angle", "number", "45"),
      opt("Enabled", "bool", "true"),
      opt("CastShadow", "bool", "false"),
      opt("Name", "string", ""),
    ],
  }),
  c({
    name: "Lights", aliases: ["LightList"], category: "Render",
    summary: "List the scene lights (Rhino 6)",
    prompt: "Lights - list every scene light with its kind and intensity",
  }),
  c({
    name: "SelLight", aliases: ["SelectLight"], category: "Render",
    summary: "Select a scene light (cycles, or by Name=) (Rhino 6)",
    prompt: "SelLight - enter Name= to select a light, or press Enter/Space to cycle the selection",
    options: [opt("Name", "string", "")],
  }),
  c({
    name: "ClearLights", aliases: ["DeleteLights"], category: "Render",
    summary: "Delete all scene lights (Rhino 6)",
    prompt: "ClearLights - remove every scene light",
  }),
  // ---- Rhino 6 UV texture mapping ----
  c({
    name: "ApplyBoxMapping", aliases: ["BoxMapping"], category: "Render",
    summary: "Apply box (triplanar) UV texture mapping to selected objects (Rhino 6)",
    prompt: "ApplyBoxMapping - apply box mapping to the selection (or all objects)",
  }),
  c({
    name: "ApplyPlanarMapping", aliases: ["PlanarMapping"], category: "Render",
    summary: "Apply planar UV texture mapping to selected objects (Rhino 6)",
    prompt: "ApplyPlanarMapping - apply planar mapping to the selection (or all objects)",
  }),
  c({
    name: "ApplyCylindricalMapping", aliases: ["CylindricalMapping"], category: "Render",
    summary: "Apply cylindrical UV texture mapping to selected objects (Rhino 6)",
    prompt: "ApplyCylindricalMapping - apply cylindrical mapping to the selection (or all objects)",
  }),
  c({
    name: "ApplySphericalMapping", aliases: ["SphericalMapping"], category: "Render",
    summary: "Apply spherical UV texture mapping to selected objects (Rhino 6)",
    prompt: "ApplySphericalMapping - apply spherical mapping to the selection (or all objects)",
  }),
  c({
    name: "ApplySurfaceMapping", aliases: ["SurfaceMapping"], category: "Render",
    summary: "Apply surface UV texture mapping to selected objects (Rhino 6)",
    prompt: "ApplySurfaceMapping - apply surface mapping to the selection (or all objects)",
  }),
  c({
    name: "MappingWidget", aliases: ["ShowMappingWidget"], category: "Render",
    summary: "Show the UV mapping widget gizmo (Rhino 6)",
    prompt: "MappingWidget - show the mapping widget on mapped objects",
  }),
  c({
    name: "MappingWidgetOff", aliases: ["HideMappingWidget"], category: "Render",
    summary: "Hide the UV mapping widget gizmo (Rhino 6)",
    prompt: "MappingWidgetOff - hide the mapping widget",
  }),
  c({
    name: "ClearMapping", aliases: ["RemoveMapping"], category: "Render",
    summary: "Clear UV texture mapping from selected objects (Rhino 6)",
    prompt: "ClearMapping - remove UV mapping from the selection (or all objects)",
  }),
  c({
    name: "Sun", aliases: ["SunStudy", "RenderSettings"], category: "Display",
    summary: "Open Render & Sun angle settings in Rhino Options",
    prompt: "Sun — open Render & Sun settings in Rhino Options",
  }),
  c({
    name: "Grid", aliases: [], category: "Display",
    summary: "Toggle the construction grid",
    prompt: "Grid — toggle grid visibility",
  }),
  c({
    name: "Ortho", aliases: ["O"], category: "Display",
    summary: "Toggle Ortho mode",
    prompt: "Ortho — toggle ortho snap",
  }),
  c({
    name: "Osnap", aliases: [], category: "Display",
    summary: "Toggle object snaps",
    prompt: "Osnap — toggle object snaps",
  }),
  c({
    name: "Gumball", aliases: [], category: "Display",
    summary: "Toggle the Gumball manipulation widget",
    prompt: "Gumball — toggle the move/rotate/scale widget",
  }),
  c({
    name: "SetMaterial", aliases: ["pbr", "material"], category: "Render",
    summary: "Set a PBR material (color/opacity/roughness/metalness) on selected objects",
    prompt: "SetMaterial options — enter r/g/b/opacity/roughness/metalness or press Enter/Space to accept",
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
  c({
    name: "Dim", aliases: ["Dimension"], category: "Drafting",
    summary: "Create a linear dimension between two points",
    prompt: "Dim options - From/To points and gap, or press Enter/Space to accept",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0"), opt("Gap", "number", "2")],
    interactive: true,
  }),
  c({
    name: "DimAligned", aliases: ["DimAli"], category: "Drafting",
    summary: "Create an aligned dimension parallel to two points",
    prompt: "DimAligned options - From/To points and gap",
    options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,5,0"), opt("Gap", "number", "2")],
    interactive: true,
  }),
  c({
    name: "DimRotated", aliases: ["DimRot"], category: "Drafting",
    summary: "Create a rotated dimension at a given angle",
    prompt: "DimRotated options - From/To points, Angle and gap",
    options: [
      opt("From", "vec3", "0,0,0"),
      opt("To", "vec3", "10,5,0"),
      opt("Angle", "number", "0"),
      opt("Gap", "number", "2"),
    ],
  }),
  c({
    name: "DimAngle", aliases: ["DimAng"], category: "Drafting",
    summary: "Create an angular dimension between two rays",
    prompt: "DimAngle options - Vertex and two points",
    options: [
      opt("Vertex", "vec3", "0,0,0"),
      opt("Point1", "vec3", "10,0,0"),
      opt("Point2", "vec3", "0,10,0"),
    ],
    interactive: true,
  }),
  c({
    name: "DimRadius", aliases: ["DimRad"], category: "Drafting",
    summary: "Create a radius dimension for a circle/arc",
    prompt: "DimRadius options - Center and edge Point",
    options: [opt("Center", "vec3", "0,0,0"), opt("Point", "vec3", "5,0,0")],
  }),
  c({
    name: "DimDiameter", aliases: ["DimDia"], category: "Drafting",
    summary: "Create a diameter dimension across a circle",
    prompt: "DimDiameter options - Center and two points across the circle",
    options: [
      opt("Center", "vec3", "0,0,0"),
      opt("Point1", "vec3", "-5,0,0"),
      opt("Point2", "vec3", "5,0,0"),
    ],
  }),
  c({
    name: "DimOrdinate", aliases: ["DimOrd"], category: "Drafting",
    summary: "Create an ordinate dimension along an axis",
    prompt: "DimOrdinate options - Axis=x|y|z and Coordinate",
    options: [opt("Axis", "string", "x"), opt("Coordinate", "number", "10")],
  }),
  c({
    name: "DimArea", aliases: ["DimA"], category: "Drafting",
    summary: "Dimension the area of the selected mesh/curve boundary",
    prompt: "DimArea - select objects, press Enter/Space",
  }),
  c({
    name: "DimVolume", aliases: ["DimV"], category: "Drafting",
    summary: "Dimension the volume of the selected solid",
    prompt: "DimVolume - select closed solids, press Enter/Space",
  }),
  c({
    name: "DimCurveLength", aliases: ["DimLen"], category: "Drafting",
    summary: "Dimension the length of a curve",
    prompt: "DimCurveLength - select a curve, press Enter/Space",
  }),
  c({
    name: "Leader", aliases: ["Ldr"], category: "Drafting",
    summary: "Create a leader line with a text note",
    prompt: "Leader options - Point and Text",
    options: [opt("Point", "vec3", "0,0,0"), opt("Text", "string", "Note")],
    interactive: true,
  }),
  c({
    name: "Text", aliases: ["Txt"], category: "Drafting",
    summary: "Create a text annotation",
    prompt: "Text options - insertion Point, Text and Height",
    options: [
      opt("Point", "vec3", "0,0,0"),
      opt("Text", "string", "Text"),
      opt("Height", "number", "1"),
    ],
    interactive: true,
  }),
  c({
    name: "Dot", aliases: ["Dt"], category: "Drafting",
    summary: "Create a dot marker",
    prompt: "Dot options - Point and Radius",
    options: [opt("Point", "vec3", "0,0,0"), opt("Radius", "number", "0.25")],
    interactive: true,
  }),
  c({
    name: "Hatch", aliases: ["Ht"], category: "Drafting",
    summary: "Hatch the selected boundary with a clipped pattern",
    prompt: "Hatch options - Spacing, Angle, Cross, or press Enter/Space to accept",
    options: [
      opt("Spacing", "number", "1"),
      opt("Angle", "number", "45"),
      opt("Cross", "bool", "false"),
    ],
  }),
  c({
    name: "HatchScale", aliases: ["HS"], category: "Drafting",
    summary: "Scale existing hatch patterns (and the default spacing)",
    prompt: "HatchScale options - Scale factor",
    options: [opt("Scale", "number", "2")],
  }),
  c({
    name: "Centermark", aliases: ["Cmark"], category: "Drafting",
    summary: "Create a center mark with cross hairs",
    prompt: "Centermark options - Center, Radius, LineLength",
    options: [
      opt("Center", "vec3", "0,0,0"),
      opt("Radius", "number", "2"),
      opt("LineLength", "number", "3"),
    ],
  }),
  c({
    name: "RevCloud", aliases: ["RevC"], category: "Drafting",
    summary: "Create a revision cloud around a rectangle",
    prompt: "RevCloud options - From/To corners, Convex, Width, Height",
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
    summary: "Project visible model objects to 2D; IncludeHidden adds occluded lines, not hidden objects",
    prompt: "Make2D options - View=top|front|right|perspective|4view, IncludeHidden",
    options: [opt("View", "string", "top"), opt("IncludeHidden", "bool", "false")],
  }),
  c({
    name: "Contour", aliases: ["Ctr"], category: "Drafting",
    summary: "Compute contour curves at a spacing along a direction",
    prompt: "Contour options - Spacing and Normal",
    options: [opt("Spacing", "number", "1"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "Section", aliases: ["Sect"], category: "Drafting",
    summary: "Compute section curves through the model with a plane",
    prompt: "Section options - Origin and Normal",
    options: [opt("Origin", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")],
  }),
  c({
    name: "Silhouette", aliases: ["Sil"], category: "Drafting",
    summary: "Compute silhouette curves for a light direction",
    prompt: "Silhouette options - Direction",
    options: [opt("Direction", "vec3", "0,0,-1")],
  }),
  c({
    name: "Layout", aliases: ["Lay"], category: "Drafting",
    summary: "Open the paper-space Layout sheet",
    prompt: "Layout options - PaperSize=A4|A3|A1",
    options: [opt("PaperSize", "string", "A3")],
  }),
  c({
    name: "Detail", aliases: ["Det"], category: "Drafting",
    summary: "Open Layout and add a detail viewport",
    prompt: "Detail options - View=top|front|right|perspective, Scale",
    options: [opt("View", "string", "top"), opt("Scale", "number", "100")],
  }),
  c({
    name: "LayoutProperties", aliases: ["LayProps"], category: "Drafting",
    summary: "Edit paper size and title block of the Layout sheet",
    prompt: "LayoutProperties - opens the Layout sheet title block",
  }),
  c({
    name: "PrintPreview", aliases: ["Print"], category: "Drafting",
    summary: "Open the Layout sheet for print preview",
    prompt: "PrintPreview - opens the Layout sheet, use Print there",
  }),
  c({
    name: "SelDim", aliases: ["SelDims"], category: "Drafting",
    summary: "Select all dimension annotations",
    prompt: "SelDim - select every dimension annotation",
  }),
  c({
    name: "SelDot", aliases: ["SelDots"], category: "Drafting",
    summary: "Select all dot annotations",
    prompt: "SelDot - select every dot annotation",
  }),
  c({
    name: "SelText", aliases: ["SelTxt"], category: "Drafting",
    summary: "Select all text annotations",
    prompt: "SelText - select every text annotation",
  }),
  c({
    name: "SelHatch", aliases: ["SelHatches"], category: "Drafting",
    summary: "Select all hatch annotations",
    prompt: "SelHatch - select every hatch annotation",
  }),
  c({
    name: "SelLeader", aliases: ["SelLeaders"], category: "Drafting",
    summary: "Select all leader annotations",
    prompt: "SelLeader - select every leader annotation",
  }),
  c({
    name: "ClearAnnotations", aliases: ["ClearAnnots"], category: "Drafting",
    summary: "Delete all drafting annotations",
    prompt: "ClearAnnotations - remove every annotation",
  }),

  // ---- Blueprint ----
  c({
    name: "Build", aliases: ["Compile", "B"], category: "Blueprint",
    summary: "Compile/evaluate the Blueprint graph (Ctrl+B)",
    prompt: "Build — evaluate the Blueprint graph",
    shortcut: "Ctrl+B",
  }),
  c({
    name: "Grasshopper", aliases: ["Blueprint", "gh"], category: "Blueprint",
    summary: "Open the Blueprint/Grasshopper-style visual programming canvas",
    prompt: "Grasshopper — open the Blueprint canvas",
  }),

  // ---- Wave R6-7B: Rhino 6.0 Curves, Surfaces & Holes (gapFillR67.ts) ----
  c({ name: "Catenary", aliases: [], category: "Curve", summary: "Create a catenary (chain) curve between two points (Rhino 6)", prompt: "Catenary options - From/To/Sag or press Enter/Space to accept", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "20,0,0"), opt("Sag", "number", "3"), opt("Segments", "number", "33")] }),
  c({ name: "Parabola", aliases: [], category: "Curve", summary: "Create a parabola curve (Rhino 6)", prompt: "Parabola options - Center/Span/Height or press Enter/Space to accept", options: [opt("Center", "vec3", "0,0,0"), opt("Span", "number", "20"), opt("Height", "number", "8"), opt("Axis", "vec3", "1,0,0")] }),
  c({ name: "Parabola3Pt", aliases: [], category: "Curve", summary: "Create a parabola through three points (Rhino 6)", prompt: "Parabola3Pt options - Point1/Point2/Point3 or press Enter/Space to accept", options: [opt("Point1", "vec3", "-10,0,0"), opt("Point2", "vec3", "0,0,8"), opt("Point3", "vec3", "10,0,0")] }),
  c({ name: "Hyperbola", aliases: [], category: "Curve", summary: "Create a hyperbola branch curve (Rhino 6)", prompt: "Hyperbola options - Center/A/B or press Enter/Space to accept", options: [opt("Center", "vec3", "0,0,0"), opt("A", "number", "5"), opt("B", "number", "3"), opt("Axis", "vec3", "1,0,0")] }),
  c({ name: "CurveThroughPt", aliases: ["CrvThroughPt"], category: "Curve", summary: "Create a smooth curve through points (Rhino 6)", prompt: "CurveThroughPt - select a curve or enter Points=x,y,z;... then press Enter/Space", options: [opt("Points", "string", "")] }),
  c({ name: "CurveThroughPolyline", aliases: ["CrvThroughPolyline"], category: "Curve", summary: "Create a smooth curve through a polyline's vertices (Rhino 6)", prompt: "CurveThroughPolyline - select a polyline or enter Points=, then press Enter/Space", options: [opt("Points", "string", "")] }),
  c({ name: "ArcBlend", aliases: [], category: "Curve", summary: "Blend two curves (or a corner) with a circular arc (Rhino 6)", prompt: "ArcBlend options - Radius or press Enter/Space (select two curves, or one cornered curve)", options: [opt("Radius", "number", "4")] }),
  c({ name: "Connect", aliases: [], category: "Curve", summary: "Connect two curves with a bridge curve (Rhino 6)", prompt: "Connect options - Mode=line|smooth or press Enter/Space (select two curves)", options: [opt("Mode", "string", "smooth"), opt("From", "vec3", "-10,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "ContinueCurve", aliases: [], category: "Curve", summary: "Continue a curve beyond its end along its tangent (Rhino 6)", prompt: "ContinueCurve options - Length or press Enter/Space (select a curve)", options: [opt("Length", "number", "5"), opt("Segments", "number", "8")] }),
  c({ name: "ContinueInterpCrv", aliases: ["ContinueInterpCurve"], category: "Curve", summary: "Continue an interpolated curve with C1 extrapolation (Rhino 6)", prompt: "ContinueInterpCrv options - Length or press Enter/Space (select a curve)", options: [opt("Length", "number", "5"), opt("Segments", "number", "8")] }),
  c({ name: "Fair", aliases: ["FairCrv"], category: "Curve", summary: "Fair (smooth) a curve (Rhino 6)", prompt: "Fair options - Iterations or press Enter/Space (select a curve)", options: [opt("Iterations", "number", "2")] }),
  c({ name: "FitCrv", aliases: ["FitCurve"], category: "Curve", summary: "Fit a curve to a given point count (Rhino 6)", prompt: "FitCrv options - Count or press Enter/Space (select a curve)", options: [opt("Count", "number", "24"), opt("Iterations", "number", "1")] }),
  c({ name: "CurveBoolean", aliases: ["CrvBoolean"], category: "Boolean", summary: "Boolean operation on two closed curves (Rhino 6)", prompt: "CurveBoolean options - Operation=Difference|Union|Intersection (select two closed curves)", options: [opt("Operation", "string", "Difference")] }),
  c({ name: "CrvSeam", aliases: [], category: "Curve", summary: "Move the seam of a closed curve (Rhino 6)", prompt: "CrvSeam options - Index shift or press Enter/Space (select a closed curve)", options: [opt("Index", "number", "1")] }),
  c({ name: "CrvStart", aliases: [], category: "Curve", summary: "Extract the start point of a curve (Rhino 6)", prompt: "CrvStart - select a curve, press Enter/Space", options: [] }),
  c({ name: "CrvEnd", aliases: [], category: "Curve", summary: "Extract the end point of a curve (Rhino 6)", prompt: "CrvEnd - select a curve, press Enter/Space", options: [] }),
  c({ name: "ExtractPt", aliases: [], category: "Curve", summary: "Extract a point (by index) from a curve (Rhino 6)", prompt: "ExtractPt options - Index or press Enter/Space (select a curve)", options: [opt("Index", "number", "0")] }),
  c({ name: "PointCloud", aliases: [], category: "Curve", summary: "Create a point cloud from mesh vertices (Rhino 6)", prompt: "PointCloud options - MaxPoints/Size or press Enter/Space (select a mesh)", options: [opt("MaxPoints", "number", "1500"), opt("Size", "number", "0.3")] }),
  c({ name: "PointGrid", aliases: [], category: "Curve", summary: "Create a regular grid of points (Rhino 6)", prompt: "PointGrid options - Center/Width/Depth/CountX/CountY or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("CountX", "number", "9"), opt("CountY", "number", "9")] }),
  c({ name: "DupBorder", aliases: [], category: "Curve", summary: "Duplicate the border (naked edges) of a surface/mesh as curves (Rhino 6)", prompt: "DupBorder - select a mesh/surface, press Enter/Space", options: [] }),
  c({ name: "DupEdge", aliases: [], category: "Curve", summary: "Duplicate one mesh edge as a line curve (Rhino 6)", prompt: "DupEdge options - EdgeIndex or press Enter/Space (select a mesh)", options: [opt("EdgeIndex", "number", "0")] }),
  c({ name: "DupFaceBorder", aliases: [], category: "Curve", summary: "Duplicate the border of one face as a closed curve (Rhino 6)", prompt: "DupFaceBorder options - FaceIndex or press Enter/Space (select a mesh)", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "DupMeshEdge", aliases: [], category: "Curve", summary: "Duplicate all mesh edges as line curves (Rhino 6)", prompt: "DupMeshEdge - select a mesh, press Enter/Space", options: [] }),
  c({ name: "MeshOutline", aliases: [], category: "Curve", summary: "Create the XY outline (convex hull) of a mesh (Rhino 6)", prompt: "MeshOutline - select a mesh, press Enter/Space", options: [] }),
  c({ name: "CreateUVCrv", aliases: ["CreateUVCurve"], category: "Curve", summary: "Create U/V isocurves on a surface (Rhino 6)", prompt: "CreateUVCrv options - U/V fractions or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "ApplyCrv", aliases: ["ApplyCurve"], category: "Curve", summary: "Apply (project) a curve onto a surface (Rhino 6)", prompt: "ApplyCrv - select a curve and a surface/mesh, press Enter/Space", options: [] }),
  c({ name: "InsertControlPoint", aliases: [], category: "Curve", summary: "Insert a control point into a curve (Rhino 6)", prompt: "InsertControlPoint options - Index or press Enter/Space (select a curve)", options: [opt("Index", "number", "1")] }),
  c({ name: "InsertKink", aliases: [], category: "Curve", summary: "Insert a kink (sharp corner) into a curve (Rhino 6)", prompt: "InsertKink options - Index or press Enter/Space (select a curve)", options: [opt("Index", "number", "1")] }),
  c({ name: "RemoveKnot", aliases: [], category: "Curve", summary: "Remove a knot/control point from a curve (Rhino 6)", prompt: "RemoveKnot options - Index/Count or press Enter/Space (select a curve)", options: [opt("Index", "number", "1"), opt("Count", "number", "1")] }),
  c({ name: "EndBulge", aliases: [], category: "Curve", summary: "Bulge a curve end outward along its tangent (Rhino 6)", prompt: "EndBulge options - Distance/AtEnd or press Enter/Space (select a curve)", options: [opt("Distance", "number", "1"), opt("AtEnd", "bool", "true")] }),
  c({ name: "ConvertToSingleSpans", aliases: [], category: "Curve", summary: "Convert a curve so each span is a single segment (Rhino 6)", prompt: "ConvertToSingleSpans options - SegmentsPerSpan or press Enter/Space (select a curve)", options: [opt("SegmentsPerSpan", "number", "4")] }),
  c({ name: "MakeUniform", aliases: [], category: "Curve", summary: "Respace curve points uniformly by chord length (Rhino 6)", prompt: "MakeUniform options - Count or press Enter/Space (select a curve)", options: [opt("Count", "number", "24")] }),
  c({ name: "MakePeriodic", aliases: [], category: "Curve", summary: "Make a curve periodic (seamless closed) (Rhino 6)", prompt: "MakePeriodic - select a curve, press Enter/Space", options: [] }),
  c({ name: "MakeNonPeriodic", aliases: [], category: "Curve", summary: "Make a periodic curve non-periodic (open, shape kept) (Rhino 6)", prompt: "MakeNonPeriodic - select a closed curve, press Enter/Space", options: [] }),
  c({ name: "MatchCrvDir", aliases: ["MatchCurveDir"], category: "Curve", summary: "Match a curve's direction to another curve (Rhino 6)", prompt: "MatchCrvDir - select two curves, press Enter/Space", options: [] }),
  c({ name: "DeleteSubCrv", aliases: ["Break"], category: "Curve", summary: "Delete a sub-range of a curve's points (Rhino 6)", prompt: "DeleteSubCrv options - StartIndex/EndIndex or press Enter/Space (select a curve)", options: [opt("StartIndex", "number", "1"), opt("EndIndex", "number", "2")] }),
  c({ name: "ExtractSubCrv", aliases: [], category: "Curve", summary: "Extract a sub-curve by parameter range (Rhino 6)", prompt: "ExtractSubCrv options - Parameter0/Parameter1 or press Enter/Space (select a curve)", options: [opt("Parameter0", "number", "0.25"), opt("Parameter1", "number", "0.75"), opt("Segments", "number", "24")] }),
  c({ name: "Ribbon", aliases: [], category: "Solid", summary: "Create a ribbon surface along a curve (Rhino 6)", prompt: "Ribbon options - Width or press Enter/Space (select a curve)", options: [opt("Width", "number", "2"), opt("Segments", "number", "32")] }),
  c({ name: "RibbonOffset", aliases: [], category: "Curve", summary: "Offset a curve sideways (ribbon offset) (Rhino 6)", prompt: "RibbonOffset options - Distance or press Enter/Space (select a curve)", options: [opt("Distance", "number", "2")] }),
  c({ name: "SrfPtGrid", aliases: [], category: "Solid", summary: "Create a surface through a grid of points (Rhino 6)", prompt: "SrfPtGrid options - Points=x,y,z;... Rows or press Enter/Space", options: [opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"), opt("Rows", "number", "0"), opt("Samples", "number", "6")] }),
  c({ name: "SrfControlPtGrid", aliases: [], category: "Solid", summary: "Create a B-spline surface from a control-point grid (Rhino 6)", prompt: "SrfControlPtGrid options - Points=x,y,z;... Rows or press Enter/Space", options: [opt("Points", "string", "0,0,0;10,0,0;0,10,0;10,10,0"), opt("Rows", "number", "0"), opt("Samples", "number", "8")] }),
  c({ name: "DevLoft", aliases: [], category: "Solid", summary: "Create a developable (ruled) loft through curves (Rhino 6)", prompt: "DevLoft options - Segments/Closed or press Enter/Space (select profile curves)", options: [opt("Segments", "number", "32"), opt("Closed", "bool", "false")] }),
  c({ name: "Drape", aliases: [], category: "Solid", summary: "Drape a sheet over a surface (Rhino 6)", prompt: "Drape options - Center/Width/Depth/Spacing or press Enter/Space (select a mesh)", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Spacing", "number", "2")] }),
  c({ name: "DrapePt", aliases: [], category: "Solid", summary: "Drape point(s) onto a surface (Rhino 6)", prompt: "DrapePt options - Point or press Enter/Space (select a mesh/curve)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Heightfield", aliases: [], category: "Solid", summary: "Create a heightfield surface from a function (Rhino 6)", prompt: "Heightfield options - Center/Width/Depth/Amplitude or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "30"), opt("Depth", "number", "30"), opt("Amplitude", "number", "4"), opt("Resolution", "number", "25")] }),
  c({ name: "Paraboloid", aliases: [], category: "Solid", summary: "Create an elliptic paraboloid surface (Rhino 6)", prompt: "Paraboloid options - Center/RadiusX/RadiusY/Height or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("RadiusX", "number", "12"), opt("RadiusY", "number", "12"), opt("Height", "number", "6"), opt("Resolution", "number", "24")] }),
  c({ name: "TruncatedPyramid", aliases: ["TruncatedPyr"], category: "Solid", summary: "Create a truncated pyramid (frustum) solid (Rhino 6)", prompt: "TruncatedPyramid options - Center/Width/Depth/TopWidth/Height or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Width", "number", "16"), opt("Depth", "number", "16"), opt("TopWidth", "number", "8"), opt("Height", "number", "10")] }),
  c({ name: "ExtrudeSrf", aliases: [], category: "Solid", summary: "Extrude one selected planar surface or face into a new solid", prompt: "ExtrudeSrf: enter signed height along the normal (e.g. 2m or Height=-150mm); optional Direction=x,y,z. Esc cancels." }),
  c({ name: "ExtrudeSrfTapered", aliases: [], category: "Solid", summary: "Extrude a surface with a taper scale (Rhino 6)", prompt: "ExtrudeSrfTapered options - Height/TopScale or press Enter/Space (select a surface)", options: [opt("Height", "number", "10"), opt("TopScale", "number", "0.5"), opt("Direction", "vec3", "0,0,1"), opt("Steps", "number", "4")] }),
  c({ name: "ExtrudeSrfToPoint", aliases: [], category: "Solid", summary: "Extrude a surface to an apex point (Rhino 6)", prompt: "ExtrudeSrfToPoint options - Point or press Enter/Space (select a surface)", options: [opt("Point", "vec3", "0,0,20"), opt("Steps", "number", "4")] }),
  c({ name: "ExtrudeSrfAlongCrv", aliases: [], category: "Solid", summary: "Extrude a surface along a curve path (Rhino 6)", prompt: "ExtrudeSrfAlongCrv options - Height/Steps or press Enter/Space (select a surface and a path curve)", options: [opt("Height", "number", "10"), opt("Steps", "number", "12")] }),
  c({ name: "ExtrudeCrvAlongCrv", aliases: [], category: "Solid", summary: "Sweep a profile curve along a path curve (Rhino 6)", prompt: "ExtrudeCrvAlongCrv options - Steps or press Enter/Space (select profile curve + path curve)", options: [opt("Steps", "number", "24"), opt("Height", "number", "12")] }),
  c({ name: "ConnectSrf", aliases: [], category: "Solid", summary: "Connect two curves/surfaces with a bridging surface (Rhino 6)", prompt: "ConnectSrf options - Segments or press Enter/Space (select two curves or two surfaces)", options: [opt("Segments", "number", "32")] }),
  c({ name: "MergeSrf", aliases: [], category: "Solid", summary: "Surface joining is not available yet", prompt: "MergeSrf — unavailable until surface joining can preserve the model", options: [] }),
  c({ name: "MatchSrf", aliases: [], category: "Solid", summary: "Match a surface onto a target surface (Rhino 6)", prompt: "MatchSrf options - Strength or press Enter/Space (select source + target surfaces)", options: [opt("Strength", "number", "1")] }),
  c({ name: "FitSrf", aliases: [], category: "Solid", summary: "Fit/smooth a surface (Rhino 6)", prompt: "FitSrf options - Iterations/Strength or press Enter/Space (select a surface)", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "FlattenSrf", aliases: [], category: "Solid", summary: "Flatten a surface onto a plane (Rhino 6)", prompt: "FlattenSrf options - Normal or press Enter/Space (select a surface)", options: [opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "FilletSrfCrv", aliases: [], category: "Solid", summary: "Fillet between a surface and a curve (Rhino 6)", prompt: "FilletSrfCrv options - Radius or press Enter/Space (select a curve and a surface)", options: [opt("Radius", "number", "1"), opt("Segments", "number", "32")] }),
  c({ name: "FilletSrfToRail", aliases: [], category: "Solid", summary: "Fillet a surface to a rail curve (Rhino 6)", prompt: "FilletSrfToRail options - Radius or press Enter/Space (select rail curve + profile curve)", options: [opt("Radius", "number", "1"), opt("Segments", "number", "32")] }),
  c({ name: "BlendEdge", aliases: [], category: "Solid", summary: "Blend (fillet) the sharpest edge of a surface (Rhino 6)", prompt: "BlendEdge options - Radius/Angle or press Enter/Space (select a mesh)", options: [opt("Radius", "number", "0.5"), opt("Angle", "number", "35")] }),
  c({ name: "CreateSolid", aliases: [], category: "Solid", summary: "CreateSolid unavailable: enclosed regions cannot be verified", prompt: "CreateSolid unavailable. Model unchanged.", options: [] }),
  c({ name: "CutPlane", aliases: [], category: "Solid", summary: "Cut a solid/surface with a plane (Rhino 6)", prompt: "CutPlane options - Point/Normal/KeepSide or press Enter/Space (select a mesh)", options: [opt("Point", "vec3", "0,0,5"), opt("Normal", "vec3", "0,0,1"), opt("KeepSide", "string", "positive")] }),
  c({ name: "RoundHole", aliases: [], category: "Solid", summary: "Approximate mesh bore; requires a closed manifold result", prompt: "RoundHole - select one closed mesh; Center/Radius/Depth (approximate)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Depth", "number", "10"), opt("Axis", "vec3", "0,0,1")] }),
  c({ name: "PlaceHole", aliases: [], category: "Solid", summary: "Place a round hole feature on a surface (Rhino 6)", prompt: "PlaceHole options - Center/Radius/Depth or press Enter/Space (select a mesh)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Depth", "number", "10"), opt("Axis", "vec3", "0,0,1")] }),
  c({ name: "ArrayHole", aliases: [], category: "Solid", summary: "Array round holes linearly (Rhino 6)", prompt: "ArrayHole options - Center/Radius/Count/Step or press Enter/Space (select a mesh)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Count", "number", "3"), opt("Step", "vec3", "6,0,0"), opt("Depth", "number", "10")] }),
  c({ name: "ArrayHolePolar", aliases: ["ArrayPolarHole"], category: "Solid", summary: "Array round holes in a polar pattern (Rhino 6)", prompt: "ArrayHolePolar options - Center/Radius/Distance/Count or press Enter/Space (select a mesh)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("Distance", "number", "10"), opt("Count", "number", "6"), opt("Depth", "number", "10")] }),
  c({ name: "MoveHole", aliases: [], category: "Solid", summary: "Move the last cut hole by a delta (Rhino 6)", prompt: "MoveHole options - Delta or press Enter/Space (after RoundHole)", options: [opt("Delta", "vec3", "5,0,0")] }),
  c({ name: "CopyHole", aliases: [], category: "Solid", summary: "Copy the last hole to a new centre (Rhino 6)", prompt: "CopyHole options - Center or press Enter/Space (after RoundHole)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2")] }),
  c({ name: "RotateHole", aliases: [], category: "Solid", summary: "Rotate the last cut hole about a centre (Rhino 6)", prompt: "RotateHole options - Angle/Center or press Enter/Space (after RoundHole)", options: [opt("Angle", "number", "45"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "RevolvedHole", aliases: [], category: "Solid", summary: "Cut a revolved (counterbored) hole (Rhino 6)", prompt: "RevolvedHole options - Center/Radius/CounterRadius or press Enter/Space (select a mesh)", options: [opt("Center", "vec3", "0,0,0"), opt("Radius", "number", "2"), opt("CounterRadius", "number", "3.2"), opt("CounterDepth", "number", "3"), opt("Depth", "number", "10")] }),
  c({ name: "SplitFace", aliases: [], category: "Solid", summary: "Split a face along its longest edge (Rhino 6)", prompt: "SplitFace options - FaceIndex or press Enter/Space (select a mesh)", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "FoldFace", aliases: [], category: "Solid", summary: "Fold a mesh along a face edge by an angle (Rhino 6)", prompt: "FoldFace options - Angle/FaceIndex or press Enter/Space (select a mesh)", options: [opt("Angle", "number", "30"), opt("FaceIndex", "number", "-1")] }),
  c({ name: "MergeCoplanarFace", aliases: [], category: "Solid", summary: "Merge coplanar faces (remove internal edges) (Rhino 6)", prompt: "MergeCoplanarFace options - Angle tolerance or press Enter/Space (select a mesh)", options: [opt("Angle", "number", "2")] }),
  c({ name: "MoveEdge", aliases: [], category: "Solid", summary: "Move the longest mesh edge by a delta (Rhino 6)", prompt: "MoveEdge options - Delta or press Enter/Space (select a mesh)", options: [opt("Delta", "vec3", "0,0,2")] }),
  c({ name: "MoveUntrimmedFace", aliases: [], category: "Solid", summary: "Move the underlying face of a trimmed surface (Rhino 6)", prompt: "MoveUntrimmedFace options - Delta/FaceIndex or press Enter/Space (select a mesh)", options: [opt("Delta", "vec3", "0,0,2"), opt("FaceIndex", "number", "-1")] }),
  c({ name: "MoveUntrimmedEdge", aliases: [], category: "Solid", summary: "Move the underlying edge of a trimmed surface (Rhino 6)", prompt: "MoveUntrimmedEdge options - Delta or press Enter/Space (select a mesh)", options: [opt("Delta", "vec3", "0,0,2")] }),
  c({ name: "UnjoinEdge", aliases: [], category: "Solid", summary: "Unjoin (split) a mesh edge (Rhino 6)", prompt: "UnjoinEdge options - EdgeIndex or press Enter/Space (select a mesh)", options: [opt("EdgeIndex", "number", "-1")] }),
  c({ name: "UntrimHoles", aliases: [], category: "Solid", summary: "UntrimHoles unavailable: meshes do not retain trim surfaces", prompt: "UntrimHoles unavailable. Model unchanged.", options: [] }),
  c({ name: "ZebraOff", aliases: [], category: "Display", summary: "Turn zebra analysis display off (Rhino 6)", prompt: "ZebraOff - back to shaded display", options: [] }),
  c({ name: "EMapOff", aliases: [], category: "Display", summary: "Turn environment-map analysis display off (Rhino 6)", prompt: "EMapOff - back to shaded display", options: [] }),
  c({ name: "CurvatureAnalysis", aliases: ["CurvAnalysis"], category: "Analysis", summary: "Show curvature analysis (comb) (Rhino 6)", prompt: "CurvatureAnalysis - show curvature comb hairlines", options: [] }),
  c({ name: "CurvatureAnalysisOff", aliases: [], category: "Analysis", summary: "Turn curvature analysis off (Rhino 6)", prompt: "CurvatureAnalysisOff - hide curvature hairlines", options: [] }),
  c({ name: "DraftAngleAnalysis", aliases: [], category: "Analysis", summary: "Show draft-angle analysis display (Rhino 6)", prompt: "DraftAngleAnalysis - draft-angle colour ramp on", options: [] }),
  c({ name: "DraftAngleAnalysisOff", aliases: [], category: "Analysis", summary: "Turn draft-angle analysis off (Rhino 6)", prompt: "DraftAngleAnalysisOff - back to shaded display", options: [] }),
  c({ name: "ThicknessAnalysis", aliases: [], category: "Analysis", summary: "Analyse local wall thickness of a solid (Rhino 6)", prompt: "ThicknessAnalysis - select a solid/surface, press Enter/Space", options: [] }),
  c({ name: "ThicknessAnalysisOff", aliases: [], category: "Analysis", summary: "Clear thickness analysis (Rhino 6)", prompt: "ThicknessAnalysisOff - clear thickness readout", options: [] }),
  c({ name: "ShowDir", aliases: [], category: "Analysis", summary: "Show surface direction arrows (Rhino 6)", prompt: "ShowDir options - Flip=true|false or press Enter/Space (select a surface)", options: [opt("Flip", "bool", "false")] }),
  c({ name: "ShowDirOff", aliases: [], category: "Analysis", summary: "Hide surface direction arrows (Rhino 6)", prompt: "ShowDirOff - hide direction arrows", options: [] }),
  c({ name: "CurvatureGraphOff", aliases: ["COff"], category: "Analysis", summary: "Turn the curvature graph off (Rhino 6)", prompt: "CurvatureGraphOff - hide curvature comb hairlines", options: [] }),
  c({ name: "GCon", aliases: [], category: "Analysis", summary: "Report geometric continuity (G0/G1/G2) between curves (Rhino 6)", prompt: "GCon options - Tolerance or press Enter/Space (select two curves)", options: [opt("Tolerance", "number", "0.01")] }),
  c({ name: "EvaluatePt", aliases: [], category: "Analysis", summary: "Evaluate a point on a curve/surface (Rhino 6)", prompt: "EvaluatePt options - Parameter or press Enter/Space (select a curve/mesh)", options: [opt("Parameter", "number", "0.5")] }),
  c({ name: "EvaluateUVPt", aliases: [], category: "Analysis", summary: "Evaluate a UV point on a surface (Rhino 6)", prompt: "EvaluateUVPt options - U/V or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "Diameter", aliases: ["Dia"], category: "Analysis", summary: "Report the diameter of a circular curve (Rhino 6)", prompt: "Diameter - select a circular curve or a mesh, press Enter/Space", options: [] }),
  c({ name: "ClosestPt", aliases: [], category: "Analysis", summary: "Find the closest point on a curve/surface to a probe (Rhino 6)", prompt: "ClosestPt options - Point probe or press Enter/Space (probe = cursor when omitted)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "IntersectSelf", aliases: [], category: "Analysis", summary: "Find self-intersections of a curve/mesh (Rhino 6)", prompt: "IntersectSelf - select a curve or mesh, press Enter/Space", options: [opt("Size", "number", "0.3")] }),
  c({ name: "IntersectTwoSets", aliases: [], category: "Analysis", summary: "Intersect two sets of curves/objects (Rhino 6)", prompt: "IntersectTwoSets options - Tolerance or press Enter/Space (select two curves, or curve + mesh)", options: [opt("Tolerance", "number", "0.05"), opt("Size", "number", "0.3")] }),
  c({ name: "MarkFoci", aliases: [], category: "Analysis", summary: "Mark the foci of a conic curve (Rhino 6)", prompt: "MarkFoci - select an ellipse/parabola/hyperbola curve, press Enter/Space", options: [] }),
  c({ name: "LineThroughPt", aliases: [], category: "Curve", summary: "Draw a line through a point along a direction (Rhino 6)", prompt: "LineThroughPt options - Point/Direction/Length or press Enter/Space", options: [opt("Point", "vec3", "0,0,0"), opt("Direction", "vec3", "1,0,0"), opt("Length", "number", "20")] }),

  // ---- Wave R6-8B: Rhino 6.0 Meshes, UDT & OSnap/Modeling Aids (gapFillR68.ts) ----
  // OSnap & modeling aids
  c({ name: "EndSnap", aliases: [], category: "Edit", summary: "Snap to the nearest curve endpoint (Rhino 6 Osnap)", prompt: "EndSnap - move cursor near a curve end, press Enter/Space to snap", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NearSnap", aliases: [], category: "Edit", summary: "Snap to the nearest point on a curve (Rhino 6 Osnap)", prompt: "NearSnap - move cursor near a curve, press Enter/Space to snap", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PointSnap", aliases: [], category: "Edit", summary: "Snap to the nearest control point (Rhino 6 Osnap)", prompt: "PointSnap - move cursor near a control point, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "MidPoint", aliases: [], category: "Edit", summary: "Snap to a segment midpoint (Rhino 6 Osnap)", prompt: "MidPoint - move cursor near a segment, press Enter/Space to snap", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CenterSnap", aliases: [], category: "Edit", summary: "Snap to a curve/mesh center (Rhino 6 Osnap)", prompt: "CenterSnap - move cursor near a closed curve/mesh, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "IntersectionSnap", aliases: [], category: "Edit", summary: "Snap to a curve-curve intersection (Rhino 6 Osnap)", prompt: "IntersectionSnap - select two intersecting curves, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Perpendicular", aliases: [], category: "Edit", summary: "Snap to the foot of the perpendicular from the cursor (Rhino 6 Osnap)", prompt: "Perpendicular - move cursor near a curve, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PerpendicularFrom", aliases: [], category: "Edit", summary: "Perpendicular snap from an explicit point (Rhino 6 Osnap)", prompt: "PerpendicularFrom options - From/Point or press Enter/Space (cursor)", options: [opt("From", "vec3", "0,0,0"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Tan", aliases: [], category: "Edit", summary: "Snap to a tangent point on a curve (Rhino 6 Osnap)", prompt: "Tan - move cursor near a curve, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "TangentFrom", aliases: [], category: "Edit", summary: "Tangent snap from an explicit point (Rhino 6 Osnap)", prompt: "TangentFrom options - From/Point or press Enter/Space (cursor)", options: [opt("From", "vec3", "0,0,0"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "QuadrantSnap", aliases: [], category: "Edit", summary: "Snap to a quadrant point of a circle (Rhino 6 Osnap)", prompt: "QuadrantSnap - select a closed curve, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "KnotSnap", aliases: [], category: "Edit", summary: "Snap to the nearest knot/control point (Rhino 6 Osnap)", prompt: "KnotSnap - move cursor near a knot, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Vertex", aliases: [], category: "Edit", summary: "Snap to the nearest curve/mesh vertex (Rhino 6 Osnap)", prompt: "Vertex - move cursor near a vertex, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "DisableOsnap", aliases: [], category: "Edit", summary: "Disable object snaps (Rhino 6)", prompt: "DisableOsnap - turn Osnap off (ShowOsnap re-enables)", options: [] }),
  c({ name: "NoSnap", aliases: [], category: "Edit", summary: "No snap for the next pick (Rhino 6)", prompt: "NoSnap - disable snapping for the next point", options: [] }),
  c({ name: "ShowOsnap", aliases: [], category: "Edit", summary: "Enable Osnap and list active filters (Rhino 6)", prompt: "ShowOsnap - report the active Osnap filters", options: [] }),
  c({ name: "ProjectOSnap", aliases: [], category: "Edit", summary: "Project the snap point onto a plane (Rhino 6)", prompt: "ProjectOSnap options - PlanePoint/Normal or press Enter/Space", options: [opt("PlanePoint", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "SmartTrack", aliases: [], category: "Edit", summary: "Toggle SmartTrack lines from snap points (Rhino 6)", prompt: "SmartTrack options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "OrthoAngle", aliases: [], category: "Edit", summary: "Set the ortho angle in degrees (Rhino 6)", prompt: "OrthoAngle options - Angle in degrees or press Enter/Space", options: [opt("Angle", "number", "90")] }),
  c({ name: "SnapSize", aliases: [], category: "Edit", summary: "Set snap size / snap radius (Rhino 6)", prompt: "SnapSize options - Size/RadiusPx or press Enter/Space", options: [opt("Size", "number", "5"), opt("RadiusPx", "number", "8")] }),
  c({ name: "SnapToLocked", aliases: [], category: "Edit", summary: "Toggle snapping to locked objects (Rhino 6)", prompt: "SnapToLocked options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "false")] }),
  c({ name: "SnapToMeshObject", aliases: [], category: "Edit", summary: "Toggle snapping to mesh objects (Rhino 6)", prompt: "SnapToMeshObject options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "GumballAlignment", aliases: [], category: "Edit", summary: "Set Gumball alignment World/CPlane/Object/View/Custom (Rhino 6)", prompt: "GumballAlignment options - Alignment=World|CPlane|Object|View|Custom", options: [opt("Alignment", "string", "World")] }),
  c({ name: "GumballAutoReset", aliases: [], category: "Edit", summary: "Toggle Gumball auto-reset to default orientation (Rhino 6)", prompt: "GumballAutoReset options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "GumballRelocate", aliases: [], category: "Edit", summary: "Relocate the Gumball origin to a point (Rhino 6)", prompt: "GumballRelocate options - Point or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Between", aliases: [], category: "Edit", summary: "Snap to the midpoint between two points/curves (Rhino 6)", prompt: "Between options - Point1/Point2, or select two curves and press Enter/Space", options: [opt("Point1", "vec3", "0,0,0"), opt("Point2", "vec3", "10,0,0")] }),
  c({ name: "From", aliases: [], category: "Edit", summary: "Set a From reference point for the next pick (Rhino 6)", prompt: "From options - Point or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "AlongLine", aliases: [], category: "Edit", summary: "Create a guide line through a point along a direction (Rhino 6)", prompt: "AlongLine options - Point/Direction/Length or press Enter/Space", options: [opt("Point", "vec3", "0,0,0"), opt("Direction", "vec3", "1,0,0"), opt("Length", "number", "20")] }),
  c({ name: "AlongParallel", aliases: [], category: "Edit", summary: "Create a guide line parallel to the nearest curve segment (Rhino 6)", prompt: "AlongParallel options - Point/Length or press Enter/Space (select a curve)", options: [opt("Point", "vec3", "0,0,0"), opt("Length", "number", "20")] }),
  c({ name: "OnCurve", aliases: [], category: "Edit", summary: "Snap onto the nearest curve (Rhino 6)", prompt: "OnCurve - move cursor near a curve, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OnSurface", aliases: [], category: "Edit", summary: "Snap onto the nearest surface/mesh (Rhino 6)", prompt: "OnSurface - move cursor near a surface, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OnPOlySurface", aliases: [], category: "Edit", summary: "Snap onto the nearest polysurface (Rhino 6)", prompt: "OnPOlySurface - move cursor near a polysurface, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnCurve", aliases: [], category: "Edit", summary: "Persistent snap point on a curve kept in the scene (Rhino 6)", prompt: "PersistentOnCurve - move cursor near a curve, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnSurface", aliases: [], category: "Edit", summary: "Persistent snap point on a surface kept in the scene (Rhino 6)", prompt: "PersistentOnSurface - move cursor near a surface, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PersistentOnPolysurface", aliases: [], category: "Edit", summary: "Persistent snap point on a polysurface kept in the scene (Rhino 6)", prompt: "PersistentOnPolysurface - move cursor near a polysurface, press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ModelingAids", aliases: [], category: "Edit", summary: "Toggle modeling aids GridSnap/Ortho/Osnap/SmartTrack (Rhino 6)", prompt: "ModelingAids options - GridSnap/Ortho/Osnap/SmartTrack/Planar/Gumball=true|false, or press Enter to toggle all", options: [opt("GridSnap", "bool", "true"), opt("Ortho", "bool", "false"), opt("Osnap", "bool", "true"), opt("SmartTrack", "bool", "true"), opt("Planar", "bool", "false"), opt("Gumball", "bool", "true")] }),
  c({ name: "InfinitePlane", aliases: [], category: "Edit", summary: "Toggle a large infinite construction plane (Rhino 6)", prompt: "InfinitePlane options - Point/Normal/Size or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true"), opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Size", "number", "400")] }),
  // UDT & arrays
  c({ name: "Array", aliases: [], category: "Transform", summary: "Linear array copies of selected objects (UDT)", prompt: "Array options - Count/Step or press Enter/Space (select objects)", options: [opt("Count", "number", "3"), opt("Step", "vec3", "10,0,0")], interactive: true }),
  c({ name: "ArrayCrvOld", aliases: [], category: "Transform", summary: "Legacy array of copies along a curve (UDT)", prompt: "ArrayCrvOld options - Count or press Enter/Space (select curve + object)", options: [opt("Count", "number", "4")] }),
  c({ name: "ArrayCrvOnSrf", aliases: [], category: "Transform", summary: "Array copies along a curve, snapped onto a surface (UDT)", prompt: "ArrayCrvOnSrf options - Count or press Enter/Space (select curve + surface + object)", options: [opt("Count", "number", "4")] }),
  c({ name: "ArraySrf", aliases: [], category: "Transform", summary: "Array a surface along a curve (UDT)", prompt: "ArraySrf options - Count or press Enter/Space (select surface + guide curve)", options: [opt("Count", "number", "4")] }),
  c({ name: "BoxEdit", aliases: [], category: "Transform", summary: "Scale a cage/box by XYZ factors about a center (UDT)", prompt: "BoxEdit options - Center/ScaleX/ScaleY/ScaleZ or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("ScaleX", "number", "1"), opt("ScaleY", "number", "1"), opt("ScaleZ", "number", "1")] }),
  c({ name: "FlowAlongSrf", aliases: [], category: "Transform", summary: "Flow a curve/mesh onto a target surface (UDT)", prompt: "FlowAlongSrf options - HeightScale or press Enter/Space (select curve + target surface)", options: [opt("HeightScale", "number", "1")] }),
  c({ name: "Maelstrom", aliases: [], category: "Transform", summary: "Whirlpool twist about a center with falloff (UDT)", prompt: "Maelstrom options - Center/Angle/Radius or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Angle", "number", "90"), opt("Radius", "number", "20")] }),
  c({ name: "SoftMove", aliases: [], category: "Transform", summary: "Soft-move points with Gaussian falloff (UDT)", prompt: "SoftMove options - Center/Delta/Radius or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Delta", "vec3", "0,0,3"), opt("Radius", "number", "12")] }),
  c({ name: "SoftEditCrv", aliases: [], category: "Transform", summary: "Softly fair a curve toward its smoothed form (UDT)", prompt: "SoftEditCrv options - Iterations/Strength or press Enter/Space (select a curve)", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "SoftEditSrf", aliases: [], category: "Transform", summary: "Softly smooth a surface (UDT)", prompt: "SoftEditSrf options - Iterations/Strength or press Enter/Space (select a surface)", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.5")] }),
  c({ name: "ScalePositions", aliases: [], category: "Transform", summary: "Scale point positions by XYZ factors (UDT)", prompt: "ScalePositions options - Center/ScaleX/ScaleY/ScaleZ or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("ScaleX", "number", "1"), opt("ScaleY", "number", "1"), opt("ScaleZ", "number", "1")] }),
  c({ name: "ScaleByPlane", aliases: [], category: "Transform", summary: "Scale along a plane normal by a factor (UDT)", prompt: "ScaleByPlane options - Point/Normal/Factor or press Enter/Space", options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1"), opt("Factor", "number", "1.5")] }),
  c({ name: "RemapCPlane", aliases: [], category: "CPlane", summary: "Remap the construction plane to origin/normal (UDT)", prompt: "RemapCPlane options - Origin/Normal or press Enter/Space", options: [opt("Origin", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "OrientOncrv", aliases: [], category: "Transform", summary: "Orient copies along a curve tangent (UDT)", prompt: "OrientOncrv options - Point anchor or press Enter/Space (select guide curve + objects)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OrientOnSrf", aliases: [], category: "Transform", summary: "Orient a copy on a surface along its normal (UDT)", prompt: "OrientOnSrf options - Point or press Enter/Space (select object + surface)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "OrientCrvToEdge", aliases: [], category: "Transform", summary: "Rotate a curve so its first segment matches a mesh edge (UDT)", prompt: "OrientCrvToEdge - select a curve and a mesh, press Enter/Space", options: [] }),
  c({ name: "MoveCrv", aliases: [], category: "Transform", summary: "Move selected curves by a delta (UDT)", prompt: "MoveCrv options - Delta or press Enter/Space (select curves)", options: [opt("Delta", "vec3", "5,0,0")] }),
  c({ name: "FixedLengthCrvEdit", aliases: [], category: "Transform", summary: "Resize a curve to a fixed total length (UDT)", prompt: "FixedLengthCrvEdit options - Length or press Enter/Space (select a curve)", options: [opt("Length", "number", "20")] }),
  c({ name: "ReleaseFromCage", aliases: [], category: "Edit", summary: "Release caged/SubD objects as standalone meshes (UDT)", prompt: "ReleaseFromCage - select cage/SubD objects, press Enter/Space", options: [] }),
  c({ name: "ExtractOriginalCaptives", aliases: [], category: "Edit", summary: "Extract points captive inside a cage/mesh (UDT)", prompt: "ExtractOriginalCaptives options - Size or press Enter/Space (select a mesh)", options: [opt("Size", "number", "0.3")] }),
  c({ name: "SelCaptives", aliases: [], category: "Select", summary: "Select curves with points captive inside a mesh (UDT)", prompt: "SelCaptives - select a cage/mesh, press Enter/Space", options: [] }),
  c({ name: "SelControls", aliases: [], category: "Select", summary: "Select objects by their control points (UDT)", prompt: "SelControls - press Enter/Space to select curve objects", options: [] }),
  c({ name: "MoveUVN", aliases: [], category: "Transform", summary: "Move selection along U/V/N axes by distances (UDT)", prompt: "MoveUVN options - U/V/N directions and UDistance/VDistance/NDistance, or press Enter/Space", options: [opt("U", "vec3", "1,0,0"), opt("V", "vec3", "0,1,0"), opt("N", "vec3", "0,0,1"), opt("UDistance", "number", "0"), opt("VDistance", "number", "0"), opt("NDistance", "number", "2")] }),
  c({ name: "MoveUVNOff", aliases: [], category: "Transform", summary: "End the UVN transform mode (UDT)", prompt: "MoveUVNOff - press Enter/Space", options: [] }),
  // Meshes & analysis
  c({ name: "MeshBox", aliases: [], category: "Solid", summary: "Create a box mesh (Rhino 6)", prompt: "MeshBox options - Width/Depth/Height/Center or press Enter/Space", options: [opt("Width", "number", "10"), opt("Depth", "number", "10"), opt("Height", "number", "10"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshSphere", aliases: [], category: "Solid", summary: "Create a sphere mesh (Rhino 6)", prompt: "MeshSphere options - Radius/Center/Segments or press Enter/Space", options: [opt("Radius", "number", "5"), opt("Center", "vec3", "0,0,0"), opt("SegmentsU", "number", "24"), opt("SegmentsV", "number", "16")] }),
  c({ name: "MeshCylinder", aliases: [], category: "Solid", summary: "Create a cylinder mesh (Rhino 6)", prompt: "MeshCylinder options - Radius/Height/Center or press Enter/Space", options: [opt("Radius", "number", "5"), opt("Height", "number", "10"), opt("Segments", "number", "32"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshCone", aliases: [], category: "Solid", summary: "Create a cone mesh (Rhino 6)", prompt: "MeshCone options - Radius/Height/Center or press Enter/Space", options: [opt("Radius", "number", "5"), opt("Height", "number", "10"), opt("Segments", "number", "32"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshTorus", aliases: [], category: "Solid", summary: "Create a torus mesh (Rhino 6)", prompt: "MeshTorus options - MajorRadius/MinorRadius/Center or press Enter/Space", options: [opt("MajorRadius", "number", "10"), opt("MinorRadius", "number", "3"), opt("SegmentsU", "number", "32"), opt("SegmentsV", "number", "16"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshPlane", aliases: [], category: "Solid", summary: "Create a planar mesh (Rhino 6)", prompt: "MeshPlane options - Width/Depth/Center or press Enter/Space", options: [opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshFromPoints", aliases: [], category: "Solid", summary: "Create a mesh through a grid of points (Rhino 6)", prompt: "MeshFromPoints options - Points=x,y,z;... Rows or press Enter/Space (or select a curve)", options: [opt("Points", "string", ""), opt("Rows", "number", "0"), opt("WrapRows", "bool", "false"), opt("WrapCols", "bool", "false")] }),
  c({ name: "MeshBooleanUnion", aliases: [], category: "Boolean", summary: "Mesh boolean union of two meshes (Rhino 6)", prompt: "MeshBooleanUnion - select two meshes, press Enter/Space", options: [] }),
  c({ name: "MeshBooleanDifference", aliases: [], category: "Boolean", summary: "Mesh boolean difference: first minus second (Rhino 6)", prompt: "MeshBooleanDifference - select two meshes, press Enter/Space", options: [] }),
  c({ name: "MeshBooleanIntersection", aliases: [], category: "Boolean", summary: "Mesh boolean intersection of two meshes (Rhino 6)", prompt: "MeshBooleanIntersection - select two meshes, press Enter/Space", options: [] }),
  c({ name: "MeshBooleanSplit", aliases: [], category: "Boolean", summary: "Legacy mesh split; no verified closed result is available", prompt: "MeshBooleanSplit is unavailable. No geometry changes.", options: [] }),
  c({ name: "MeshIntersect", aliases: [], category: "Analysis", summary: "Compute intersection curves between two meshes (Rhino 6)", prompt: "MeshIntersect - select two meshes, press Enter/Space", options: [] }),
  c({ name: "MeshRepair", aliases: [], category: "Edit", summary: "Repair a mesh: weld, cull degenerates, fix winding, fill holes (Rhino 6)", prompt: "MeshRepair options - Tolerance or press Enter/Space (select a mesh)", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "ExtrudeMesh", aliases: [], category: "Solid", summary: "Extrude a mesh along a direction (Rhino 6)", prompt: "ExtrudeMesh options - Height/Direction or press Enter/Space (select a mesh)", options: [opt("Height", "number", "5"), opt("Direction", "vec3", "0,0,1")] }),
  c({ name: "DeleteFaces", aliases: [], category: "Edit", summary: "Delete selected SubD faces or use legacy mesh face options", prompt: "DeleteFaces — select SubD faces and press Enter; explicit index options are for mesh input", options: [opt("FaceIndex", "number", "-1"), opt("Count", "number", "1")] }),
  c({ name: "MergeFaces", aliases: [], category: "Solid", summary: "Merge coplanar adjacent faces (Rhino 6)", prompt: "MergeFaces options - Angle tolerance or press Enter/Space (select a mesh)", options: [opt("Angle", "number", "2")] }),
  c({ name: "CullDegenerateMeshFaces", aliases: [], category: "Edit", summary: "Remove degenerate (zero-area) mesh faces (Rhino 6)", prompt: "CullDegenerateMeshFaces options - MinArea or press Enter/Space (select a mesh)", options: [opt("MinArea", "number", "0.00000001")] }),
  c({ name: "FillMeshHole", aliases: [], category: "Edit", summary: "Fill one mesh hole (Rhino 6)", prompt: "FillMeshHole - select a mesh, press Enter/Space", options: [] }),
  c({ name: "DupMeshHoleBoundary", aliases: [], category: "Edit", summary: "Duplicate mesh hole boundaries as curves (Rhino 6)", prompt: "DupMeshHoleBoundary - select a mesh, press Enter/Space", options: [] }),
  c({ name: "PatchSingleFace", aliases: [], category: "Edit", summary: "Patch the largest hole with a single face (Rhino 6)", prompt: "PatchSingleFace - select a mesh, press Enter/Space", options: [] }),
  c({ name: "AlignVertices", aliases: [], category: "Edit", summary: "Align/weld vertices within tolerance (Rhino 6)", prompt: "AlignVertices options - Tolerance or press Enter/Space (select a mesh)", options: [opt("Tolerance", "number", "0.01")] }),
  c({ name: "MatchMeshEdge", aliases: [], category: "Edit", summary: "Match a mesh edge onto another mesh edge (Rhino 6)", prompt: "MatchMeshEdge - select two meshes, press Enter/Space", options: [] }),
  c({ name: "CollapseMeshEdge", aliases: [], category: "Edit", summary: "Collapse a mesh edge to its midpoint (Rhino 6)", prompt: "CollapseMeshEdge options - Mode=Shortest|Longest or EdgeIndex, or press Enter/Space", options: [opt("Mode", "string", "Shortest"), opt("EdgeIndex", "number", "0")] }),
  c({ name: "CollapseMeshFace", aliases: [], category: "Edit", summary: "Collapse a mesh face to its centroid (Rhino 6)", prompt: "CollapseMeshFace options - FaceIndex or press Enter/Space (nearest face)", options: [opt("FaceIndex", "number", "-1")] }),
  c({ name: "CollapseMeshFacesByArea", aliases: [], category: "Edit", summary: "Collapse smallest-area faces (Rhino 6)", prompt: "CollapseMeshFacesByArea options - Count or press Enter/Space (select a mesh)", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshFacesByAspectRatio", aliases: [], category: "Edit", summary: "Collapse worst aspect-ratio faces (Rhino 6)", prompt: "CollapseMeshFacesByAspectRatio options - Count or press Enter/Space (select a mesh)", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshFacesByEdgeLength", aliases: [], category: "Edit", summary: "Collapse faces by shortest edge length (Rhino 6)", prompt: "CollapseMeshFacesByEdgeLength options - Count or press Enter/Space (select a mesh)", options: [opt("Count", "number", "1")] }),
  c({ name: "CollapseMeshVertex", aliases: [], category: "Edit", summary: "Collapse a mesh vertex to neighbour centroid/edge midpoint (Rhino 6)", prompt: "CollapseMeshVertex options - VertexIndex/Mode or press Enter/Space (nearest vertex)", options: [opt("VertexIndex", "number", "0"), opt("Mode", "string", "Centroid")] }),
  c({ name: "ExtractMeshFaces", aliases: [], category: "Edit", summary: "Extract a mesh face as a new mesh (Rhino 6)", prompt: "ExtractMeshFaces options - FaceIndex or press Enter/Space (select a mesh)", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractMeshEdges", aliases: [], category: "Edit", summary: "Extract mesh edges as an edge mesh (Rhino 6)", prompt: "ExtractMeshEdges options - BoundaryOnly or press Enter/Space (select a mesh)", options: [opt("BoundaryOnly", "bool", "false")] }),
  c({ name: "ExtractMeshPart", aliases: [], category: "Edit", summary: "Extract a connected part of a mesh (Rhino 6)", prompt: "ExtractMeshPart options - FaceIndex seed or press Enter/Space (select a mesh)", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractConnectedMeshFaces", aliases: [], category: "Edit", summary: "Extract faces connected to a seed face (Rhino 6)", prompt: "ExtractConnectedMeshFaces options - FaceIndex seed or press Enter/Space (select a mesh)", options: [opt("FaceIndex", "number", "0")] }),
  c({ name: "ExtractDuplicateMeshFaces", aliases: [], category: "Edit", summary: "Extract duplicated mesh faces (Rhino 6)", prompt: "ExtractDuplicateMeshFaces - select a mesh, press Enter/Space", options: [] }),
  c({ name: "ExtractMeshFacesByArea", aliases: [], category: "Edit", summary: "Extract faces within an area range (Rhino 6)", prompt: "ExtractMeshFacesByArea options - MinArea/MaxArea or press Enter/Space (select a mesh)", options: [opt("MinArea", "number", "0"), opt("MaxArea", "number", "1000000000")] }),
  c({ name: "ExtractMeshFacesByAspectRatio", aliases: [], category: "Edit", summary: "Extract faces within an aspect-ratio range (Rhino 6)", prompt: "ExtractMeshFacesByAspectRatio options - MinAspect/MaxAspect or press Enter/Space (select a mesh)", options: [opt("MinAspect", "number", "0"), opt("MaxAspect", "number", "1000000000")] }),
  c({ name: "ExtractMeshFacesByDraftAngle", aliases: [], category: "Edit", summary: "Extract faces within a draft-angle range (Rhino 6)", prompt: "ExtractMeshFacesByDraftAngle options - Direction/MinAngle/MaxAngle or press Enter/Space (select a mesh)", options: [opt("Direction", "vec3", "0,0,1"), opt("MinAngle", "number", "-90"), opt("MaxAngle", "number", "90")] }),
  c({ name: "ExtractmeshFacesByEdgeLength", aliases: [], category: "Edit", summary: "Extract faces within an edge-length range (Rhino 6)", prompt: "ExtractmeshFacesByEdgeLength options - MinLength/MaxLength or press Enter/Space (select a mesh)", options: [opt("MinLength", "number", "0"), opt("MaxLength", "number", "1000000")] }),
  c({ name: "ExtractBadSrf", aliases: [], category: "Analysis", summary: "Extract bad (degenerate/flipped) faces (Rhino 6)", prompt: "ExtractBadSrf options - MinArea or press Enter/Space (select a mesh)", options: [opt("MinArea", "number", "0.00000001")] }),
  c({ name: "ExtractControlPolygon", aliases: [], category: "Edit", summary: "Extract a mesh of the selected SubD control cage without changing it", prompt: "ExtractControlPolygon — select an editable SubD first", options: [] }),
  c({ name: "ExtractRenderMesh", aliases: [], category: "Edit", summary: "Extract the render mesh of an object (Rhino 6)", prompt: "ExtractRenderMesh - select a mesh, press Enter/Space", options: [] }),
  c({ name: "WeldEdge", aliases: [], category: "Edit", summary: "Weld vertices around a mesh edge (Rhino 6)", prompt: "WeldEdge options - EdgeIndex/Tolerance or press Enter/Space (select a mesh)", options: [opt("EdgeIndex", "number", "0"), opt("Tolerance", "number", "0.001")] }),
  c({ name: "WeldVertices", aliases: [], category: "Edit", summary: "Weld coincident mesh vertices (Rhino 6)", prompt: "WeldVertices options - Tolerance or press Enter/Space (select a mesh)", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "UnweldEdge", aliases: [], category: "Edit", summary: "Split a mesh edge so incident faces own separate vertices (Rhino 6)", prompt: "UnweldEdge options - EdgeIndex or press Enter/Space (select a mesh)", options: [opt("EdgeIndex", "number", "0")] }),
  c({ name: "UnweldVertex", aliases: [], category: "Edit", summary: "Unweld a mesh vertex (Rhino 6)", prompt: "UnweldVertex options - VertexIndex or press Enter/Space (select a mesh)", options: [opt("VertexIndex", "number", "0")] }),
  c({ name: "Clash", aliases: [], category: "Analysis", summary: "Report clashes between two meshes (Rhino 6)", prompt: "Clash - select two meshes, press Enter/Space", options: [] }),
  c({ name: "Hydrostatics", aliases: [], category: "Analysis", summary: "Volume/buoyancy/waterplane analysis of a solid (Rhino 6)", prompt: "Hydrostatics options - Draft z or press Enter/Space (select a closed solid)", options: [opt("Draft", "number", "0")] }),
  c({ name: "AreaMoments", aliases: [], category: "Analysis", summary: "Area, centroid and second moments of a mesh (Rhino 6)", prompt: "AreaMoments - select a mesh, press Enter/Space", options: [] }),
  c({ name: "Audit", aliases: [], category: "Analysis", summary: "Audit mesh integrity: degenerates, boundary/non-manifold edges (Rhino 6)", prompt: "Audit options - Tolerance or press Enter/Space (select meshes)", options: [opt("Tolerance", "number", "0.0001")] }),
  c({ name: "CheckNewObjects", aliases: [], category: "Analysis", summary: "List objects created since the last check (Rhino 6)", prompt: "CheckNewObjects - press Enter/Space", options: [] }),
  c({ name: "ShowEnds", aliases: [], category: "Analysis", summary: "Mark open curve ends and naked-edge ends (Rhino 6)", prompt: "ShowEnds options - Size or press Enter/Space", options: [opt("Size", "number", "0.3")] }),
  c({ name: "ShowEndsOff", aliases: [], category: "Analysis", summary: "Remove ShowEnds markers (Rhino 6)", prompt: "ShowEndsOff - press Enter/Space", options: [] }),
  c({ name: "JoinCopy", aliases: [], category: "Solid", summary: "Join copies of selected meshes into a new mesh (Rhino 6)", prompt: "JoinCopy - select meshes, press Enter/Space", options: [] }),
  c({ name: "JoinEdge", aliases: [], category: "Edit", summary: "Join curves edge-to-edge, or join/weld meshes (Rhino 6)", prompt: "JoinEdge options - Tolerance or press Enter/Space (select curves or meshes)", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Boolean2Objects", aliases: [], category: "Boolean", summary: "Legacy two-object Boolean; no verified closed result is available", prompt: "Boolean2Objects is unavailable. No geometry changes.", options: [] }),
  c({ name: "FlatShade", aliases: [], category: "Display", summary: "Set flat (per-face) shading on meshes (Rhino 6)", prompt: "FlatShade - select a mesh, press Enter/Space", options: [] }),

  // ---- Wave R6-9A: Rhino 6.0 Workflow, Viewports, Layers, Blocks & Drafting Order (workflowCommandsR69.ts) ----
  // Layers / blocks / selection / history / tools
  c({ name: "ChangeLayer", aliases: [], category: "Visibility", summary: "Move selected objects to a layer (Rhino 6)", prompt: "ChangeLayer Layer=Target (quote names with spaces; select ordinary objects first)", options: [opt("Layer", "string", "Default")] }),
  c({ name: "ChangeToCurrentLayer", aliases: [], category: "Visibility", summary: "Move selected objects to the current layer (Rhino 6)", prompt: "ChangeToCurrentLayer - select objects, press Enter/Space", options: [] }),
  c({ name: "CopyToLayer", aliases: [], category: "Visibility", summary: "Copy selected objects to a layer, keeping originals (Rhino 6)", prompt: "CopyToLayer options - Layer or press Enter/Space (select objects)", options: [opt("Layer", "string", "Default")] }),
  c({ name: "DupLayer", aliases: [], category: "Visibility", summary: "Duplicate a layer definition (Rhino 6)", prompt: "DupLayer options - Source/Name or press Enter/Space (current layer)", options: [opt("Source", "string", "Default"), opt("Name", "string", "")] }),
  c({ name: "MatchLayer", aliases: [], category: "Visibility", summary: "Match target objects to the source object's layer (Rhino 6)", prompt: "MatchLayer options - Layer or press Enter/Space (first selected is source)", options: [opt("Layer", "string", "")] }),
  c({ name: "OneLayerOff", aliases: [], category: "Visibility", summary: "Turn off all layers except those of selected objects (Rhino 6)", prompt: "OneLayerOff options - Layer or press Enter/Space (select objects)", options: [opt("Layer", "string", "")] }),
  c({ name: "OneLayerOn", aliases: [], category: "Visibility", summary: "Turn on all layers except those of selected objects (Rhino 6)", prompt: "OneLayerOn options - Layer or press Enter/Space (select objects)", options: [opt("Layer", "string", "")] }),
  c({ name: "HighlightObjectLayers", aliases: [], category: "Visibility", summary: "Select all objects on the selected objects' layers (Rhino 6)", prompt: "HighlightObjectLayers options - Layer or press Enter/Space (select objects)", options: [opt("Layer", "string", "")] }),
  c({ name: "LayerStateManager", aliases: [], category: "Visibility", summary: "Save/restore named layer states (Rhino 6)", prompt: "LayerStateManager options - Action=Save|Restore|List Name or press Enter/Space", options: [opt("Action", "string", "List"), opt("Name", "string", "Default")] }),
  c({ name: "MatchProperties", aliases: [], category: "Edit", summary: "Match layer/colour from the first selected object to targets (Rhino 6)", prompt: "MatchProperties - select a source then targets, press Enter/Space", options: [] }),
  c({ name: "NamedSelections", aliases: [], category: "Select", summary: "Save/restore named selections (Rhino 6)", prompt: "NamedSelections options - Action=Save|Restore|List Name or press Enter/Space", options: [opt("Action", "string", "List"), opt("Name", "string", "Selection 1")] }),
  c({ name: "BlockEdit", aliases: [], category: "Block", summary: "Edit a block definition's contents (Rhino 6)", prompt: "BlockEdit options - Name or press Enter/Space (select block contents)", options: [opt("Name", "string", ""), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "BlockResetScale", aliases: [], category: "Block", summary: "Reset block instance scale to 1 (Rhino 6)", prompt: "BlockResetScale - select block instances, press Enter/Space", options: [] }),
  c({ name: "AddObjectsToBlock", aliases: [], category: "Block", summary: "Add selected objects to a block definition (Rhino 6)", prompt: "AddObjectsToBlock options - Name/BasePoint or press Enter/Space (select objects)", options: [opt("Name", "string", "Block 1"), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "CreateUniqueBlock", aliases: [], category: "Block", summary: "Create a unique (unlinked) block from selection (Rhino 6)", prompt: "CreateUniqueBlock options - Name/BasePoint or press Enter/Space (select objects)", options: [opt("Name", "string", "Block 1"), opt("BasePoint", "vec3", "0,0,0")] }),
  c({ name: "ExportLinkedBlocks", aliases: [], category: "Block", summary: "Export linked block definitions as a manifest (Rhino 6)", prompt: "ExportLinkedBlocks - press Enter/Space", options: [] }),
  c({ name: "HistoryUpdate", aliases: [], category: "Edit", summary: "Update record-history for selected objects (Rhino 6)", prompt: "HistoryUpdate - select objects, press Enter/Space", options: [] }),
  c({ name: "HistoryPurge", aliases: [], category: "Edit", summary: "Purge all record-history links (Rhino 6)", prompt: "HistoryPurge - press Enter/Space", options: [] }),
  c({ name: "InvertPt", aliases: [], category: "Edit", summary: "Toggle inverted point picking (Rhino 6)", prompt: "InvertPt - press Enter/Space to toggle", options: [] }),
  c({ name: "HidePt", aliases: [], category: "Visibility", summary: "Hide selected point objects (Rhino 6)", prompt: "HidePt - select point objects, press Enter/Space", options: [] }),
  c({ name: "PtOffSelected", aliases: [], category: "Visibility", summary: "Hide point objects on the selected objects (Rhino 6)", prompt: "PtOffSelected - select objects, press Enter/Space", options: [] }),
  c({ name: "IsolateLock", aliases: [], category: "Visibility", summary: "Lock everything except the selection (Rhino 6)", prompt: "IsolateLock - select objects to keep unlocked, press Enter/Space (re-run with empty selection to release)", options: [] }),
  c({ name: "ModelBasePoint", aliases: [], category: "Edit", summary: "Set the model base point (Rhino 6)", prompt: "ModelBasePoint options - Point or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NextU", aliases: [], category: "Edit", summary: "Step the UV cursor in +U (Rhino 6)", prompt: "NextU options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "PrevU", aliases: [], category: "Edit", summary: "Step the UV cursor in -U (Rhino 6)", prompt: "PrevU options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "NextV", aliases: [], category: "Edit", summary: "Step the UV cursor in +V (Rhino 6)", prompt: "NextV options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "PrevV", aliases: [], category: "Edit", summary: "Step the UV cursor in -V (Rhino 6)", prompt: "PrevV options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddNextU", aliases: [], category: "Edit", summary: "Step +U and add the UV cell to the UV selection (Rhino 6)", prompt: "AddNextU options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddPrevU", aliases: [], category: "Edit", summary: "Step -U and add the UV cell to the UV selection (Rhino 6)", prompt: "AddPrevU options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddNextV", aliases: [], category: "Edit", summary: "Step +V and add the UV cell to the UV selection (Rhino 6)", prompt: "AddNextV options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "AddPrevV", aliases: [], category: "Edit", summary: "Step -V and add the UV cell to the UV selection (Rhino 6)", prompt: "AddPrevV options - UCount/VCount or press Enter/Space (select a mesh)", options: [opt("UCount", "number", "8"), opt("VCount", "number", "8")] }),
  c({ name: "DocumentProperties", aliases: [], category: "File", summary: "Report document properties: counts, layers, viewports (Rhino 6)", prompt: "DocumentProperties - press Enter/Space", options: [] }),
  c({ name: "DocumentPropertiesPage", aliases: [], category: "File", summary: "Open a document properties page (Rhino 6)", prompt: "DocumentPropertiesPage options - Page or press Enter/Space", options: [opt("Page", "string", "General")] }),
  c({ name: "OptionsPage", aliases: [], category: "File", summary: "Open Rhino Options at a page (Rhino 6)", prompt: "OptionsPage options - Page or press Enter/Space", options: [opt("Page", "string", "")] }),
  c({ name: "ClearUndo", aliases: [], category: "Edit", summary: "Clear the undo/redo history (Rhino 6)", prompt: "ClearUndo - press Enter/Space", options: [] }),
  c({ name: "ClearAllMeshes", aliases: [], category: "Edit", summary: "Remove all meshes from the document (Rhino 6)", prompt: "ClearAllMeshes - press Enter/Space", options: [] }),
  c({ name: "ClearAnalysisMeshes", aliases: [], category: "Edit", summary: "Remove analysis meshes (named/layered *analysis*) (Rhino 6)", prompt: "ClearAnalysisMeshes - press Enter/Space", options: [] }),
  c({ name: "CommandHistory", aliases: [], category: "Edit", summary: "List this session's command history (Rhino 6)", prompt: "CommandHistory - press Enter/Space", options: [] }),
  c({ name: "CommandHelp", aliases: [], category: "Edit", summary: "Help for a command (Rhino 6)", prompt: "CommandHelp options - Command or press Enter/Space", options: [opt("Command", "string", "")] }),
  c({ name: "Commands", aliases: [], category: "Edit", summary: "List available commands (Rhino 6)", prompt: "Commands - press Enter/Space", options: [] }),
  c({ name: "AutoSave", aliases: [], category: "File", summary: "Autosave the document state (Rhino 6)", prompt: "AutoSave - press Enter/Space", options: [] }),
  c({ name: "IncrementalSave", aliases: [], category: "File", summary: "Save an incremental document snapshot (Rhino 6)", prompt: "IncrementalSave - press Enter/Space", options: [] }),
  c({ name: "CopyToClipBoard", aliases: [], category: "Edit", summary: "Copy selected objects to the clipboard (Rhino 6)", prompt: "CopyToClipBoard - select objects, press Enter/Space", options: [] }),
  c({ name: "Paste", aliases: [], category: "Edit", summary: "Paste clipboard objects with an offset (Rhino 6)", prompt: "Paste options - Offset/Delta or press Enter/Space", options: [opt("Offset", "vec3", "10,0,0")] }),
  c({ name: "Cut", aliases: [], category: "Edit", summary: "Cut selected objects to the clipboard (Rhino 6)", prompt: "Cut - select objects, press Enter/Space", options: [] }),
  c({ name: "ExportWithOrigin", aliases: [], category: "File", summary: "Mark the export origin in the scene (Rhino 6)", prompt: "ExportWithOrigin options - Point/Origin or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ExportBitmaps", aliases: [], category: "File", summary: "Export viewport bitmaps (Rhino 6)", prompt: "ExportBitmaps options - Count or press Enter/Space", options: [opt("Count", "number", "1")] }),
  c({ name: "Calc", aliases: [], category: "Edit", summary: "Evaluate an arithmetic expression (Rhino 6)", prompt: "Calc options - Expression or press Enter/Space (e.g. Calc 2+3*sqrt(4))", options: [opt("Expression", "string", "")] }),
  c({ name: "CalcRPN", aliases: [], category: "Edit", summary: "Evaluate a reverse-Polish expression (Rhino 6)", prompt: "CalcRPN options - Expression or press Enter/Space (e.g. CalcRPN 3 4 +)", options: [opt("Expression", "string", "")] }),
  c({ name: "Notes", aliases: [], category: "Edit", summary: "Add/list document notes (Rhino 6)", prompt: "Notes options - Text or press Enter/Space to list", options: [opt("Text", "string", "")] }),
  c({ name: "MacroEditor", aliases: [], category: "Edit", summary: "Open the macro editor (Rhino 6)", prompt: "MacroEditor - press Enter/Space", options: [] }),
  c({ name: "Macros", aliases: [], category: "Edit", summary: "Define/run/list macros (Rhino 6)", prompt: "Macros options - Name/Text or press Enter/Space to list/run", options: [opt("Name", "string", ""), opt("Text", "string", "")] }),
  c({ name: "RunPythonScript", aliases: [], category: "Edit", summary: "Queue a Python script (Rhino 6)", prompt: "RunPythonScript options - File or press Enter/Space", options: [opt("File", "string", "")] }),
  c({ name: "EditScript", aliases: [], category: "Edit", summary: "Edit the current/last script (Rhino 6)", prompt: "EditScript options - File or press Enter/Space", options: [opt("File", "string", "")] }),
  c({ name: "PackageManager", aliases: [], category: "File", summary: "List/install/uninstall packages (Rhino 6)", prompt: "PackageManager options - Action/Name or press Enter/Space to list", options: [opt("Action", "string", "List"), opt("Name", "string", "")] }),
  c({ name: "GrasshopperPlayer", aliases: [], category: "Blueprint", summary: "Play/stop a Grasshopper definition (Rhino 6)", prompt: "GrasshopperPlayer options - Definition or press Enter/Space to toggle", options: [opt("Definition", "string", ""), opt("Enabled", "bool", "true")] }),
  c({ name: "GrasshopperPlugInList", aliases: [], category: "Blueprint", summary: "Report Grasshopper plug-in inventory availability", prompt: "GrasshopperPlugInList - press Enter/Space", options: [] }),
  c({ name: "EarthAnchorPoint", aliases: [], category: "Drafting", summary: "Set the earth anchor point (Rhino 6)", prompt: "EarthAnchorPoint options - Point/Latitude/Longitude or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0"), opt("Latitude", "string", ""), opt("Longitude", "string", "")] }),
  c({ name: "Picture", aliases: [], category: "Drafting", summary: "Place a picture plane in the scene (Rhino 6)", prompt: "Picture options - Point/Width/Height or press Enter/Space (cursor)", options: [opt("Point", "vec3", "0,0,0"), opt("Width", "number", "20"), opt("Height", "number", "12")] }),
  c({ name: "Hyperlink", aliases: [], category: "Drafting", summary: "Attach/open a hyperlink on an object (Rhino 6)", prompt: "Hyperlink options - Url or press Enter/Space (select an object)", options: [opt("Url", "string", "")] }),
  // Viewports & display controls
  c({ name: "MaxViewport", aliases: [], category: "View", summary: "Maximize/restore the active viewport (Rhino 6)", prompt: "MaxViewport - press Enter/Space to toggle", options: [] }),
  c({ name: "CloseViewport", aliases: [], category: "View", summary: "Close the active viewport (Rhino 6)", prompt: "CloseViewport - press Enter/Space", options: [] }),
  c({ name: "NewViewport", aliases: [], category: "View", summary: "Create a new viewport (Rhino 6)", prompt: "NewViewport options - Name/Preset or press Enter/Space", options: [opt("Name", "string", ""), opt("Preset", "string", "perspective")] }),
  c({ name: "NewFloatingViewport", aliases: [], category: "View", summary: "Create a new floating viewport (Rhino 6)", prompt: "NewFloatingViewport options - Name/Preset or press Enter/Space", options: [opt("Name", "string", ""), opt("Preset", "string", "perspective")] }),
  c({ name: "ToggleFloatingViewport", aliases: [], category: "View", summary: "Toggle floating/docked for the active viewport (Rhino 6)", prompt: "ToggleFloatingViewport - press Enter/Space", options: [] }),
  c({ name: "SplitViewportHorizontal", aliases: [], category: "View", summary: "Split viewports horizontally (4-view) (Rhino 6)", prompt: "SplitViewportHorizontal - press Enter/Space", options: [] }),
  c({ name: "SplitViewportVertical", aliases: [], category: "View", summary: "Split viewports vertically (4-view) (Rhino 6)", prompt: "SplitViewportVertical - press Enter/Space", options: [] }),
  c({ name: "SynchronizeViews", aliases: [], category: "View", summary: "Synchronize/unsynchronize viewport cameras (Rhino 6)", prompt: "SynchronizeViews options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "LockViewport", aliases: [], category: "View", summary: "Lock/unlock the active viewport camera (Rhino 6)", prompt: "LockViewport options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ViewportProperties", aliases: [], category: "View", summary: "Show active viewport properties (Rhino 6)", prompt: "ViewportProperties - press Enter/Space", options: [] }),
  c({ name: "ViewportTabs", aliases: [], category: "View", summary: "Show/hide viewport tabs (Rhino 6)", prompt: "ViewportTabs options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "TabVisibility", aliases: [], category: "View", summary: "Show/hide the active viewport tab (Rhino 6)", prompt: "TabVisibility options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "OneView", aliases: [], category: "View", summary: "Show a single Perspective viewport (Rhino 6)", prompt: "OneView - press Enter/Space", options: [] }),
  c({ name: "Pan", aliases: [], category: "View", summary: "Pan the camera by a delta (Rhino 6)", prompt: "Pan options - Delta/Distance+Direction or press Enter/Space", options: [opt("Delta", "vec3", "10,0,0")] }),
  c({ name: "DollyZoom", aliases: [], category: "View", summary: "Dolly the camera toward the selection (Rhino 6)", prompt: "DollyZoom options - Distance/Factor or press Enter/Space", options: [opt("Distance", "number", "10")] }),
  c({ name: "Lens", aliases: [], category: "View", summary: "Set lens focal length in mm (Rhino 6)", prompt: "Lens options - FocalLength or press Enter/Space", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "PerspectiveAngle", aliases: [], category: "View", summary: "Set the perspective field-of-view angle (Rhino 6)", prompt: "PerspectiveAngle options - Angle or press Enter/Space", options: [opt("Angle", "number", "39.6")] }),
  c({ name: "PerspectiveMatch", aliases: [], category: "View", summary: "Match perspective to a focal length/angle (Rhino 6)", prompt: "PerspectiveMatch options - FocalLength/Angle or press Enter/Space", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "MoveTargetToObjects", aliases: [], category: "View", summary: "Move the camera target to selected objects (Rhino 6)", prompt: "MoveTargetToObjects - select objects, press Enter/Space", options: [] }),
  c({ name: "OrientCameraToSrf", aliases: [], category: "View", summary: "Orient the camera to a surface normal (Rhino 6)", prompt: "OrientCameraToSrf - select a surface, press Enter/Space", options: [] }),
  c({ name: "EnableClippingPlane", aliases: [], category: "Display", summary: "Enable the clipping plane (Rhino 6)", prompt: "EnableClippingPlane options - Axis/Position/Flip or press Enter/Space", options: [opt("Axis", "string", "z"), opt("Position", "number", "18")] }),
  c({ name: "DisableClippingPlane", aliases: [], category: "Display", summary: "Disable the clipping plane (Rhino 6)", prompt: "DisableClippingPlane - press Enter/Space", options: [] }),
  c({ name: "PrintDisplay", aliases: [], category: "Display", summary: "Toggle print-display (Pen) preview (Rhino 6)", prompt: "PrintDisplay options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "SetObjectDisplayMode", aliases: [], category: "Display", summary: "Set per-object (or global) display mode (Rhino 6)", prompt: "SetObjectDisplayMode options - Mode or press Enter/Space (select objects)", options: [opt("Mode", "string", "shaded")] }),
  c({ name: "Shade", aliases: [], category: "Display", summary: "Shaded display mode (Rhino 6)", prompt: "Shade - press Enter/Space", options: [] }),
  c({ name: "ShadeSelected", aliases: [], category: "Display", summary: "Shade the selected objects (Rhino 6)", prompt: "ShadeSelected - select objects, press Enter/Space", options: [] }),
  c({ name: "ViewCaptureToClipboard", aliases: [], category: "Display", summary: "Capture the viewport (Rhino 6)", prompt: "ViewCaptureToClipboard - press Enter/Space", options: [] }),
  c({ name: "BackgroundBitmap", aliases: [], category: "Display", summary: "Set the viewport background bitmap (Rhino 6)", prompt: "BackgroundBitmap options - File or press Enter/Space", options: [opt("File", "string", "")] }),
  c({ name: "MPlane", aliases: [], category: "CPlane", summary: "Align the CPlane to a selected surface (Rhino 6)", prompt: "MPlane options - Point/Normal or press Enter/Space (select a surface)", options: [opt("Point", "vec3", "0,0,0"), opt("Normal", "vec3", "0,0,1")] }),
  c({ name: "AutoAlignCPlane", aliases: [], category: "CPlane", summary: "Auto-align the CPlane to the nearest/selected surface (Rhino 6)", prompt: "AutoAlignCPlane - select a surface, press Enter/Space", options: [] }),
  c({ name: "WalkAbout", aliases: [], category: "View", summary: "Walk-about/orbit camera mode (Rhino 6)", prompt: "WalkAbout options - Enabled=true|false or press Enter/Space", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ReadViewportsFromFile", aliases: [], category: "View", summary: "Read viewport layout from file data (Rhino 6)", prompt: "ReadViewportsFromFile options - Data=<JSON names> or press Enter/Space", options: [opt("Data", "string", "")] }),
  c({ name: "Enter", aliases: [], category: "Edit", summary: "Repeat the last command (Rhino 6)", prompt: "Enter - press Enter/Space to repeat the last command", options: [] }),
  // Drafting order, styles, detail & mapping controls
  c({ name: "Arrowhead", aliases: [], category: "Drafting", summary: "Set arrowhead size/style (Rhino 6)", prompt: "Arrowhead options - Size/Style or press Enter/Space", options: [opt("Size", "number", "1"), opt("Style", "string", "Filled")] }),
  c({ name: "BringForward", aliases: [], category: "Drafting", summary: "Bring selected objects forward in draw order (Rhino 6)", prompt: "BringForward - select objects, press Enter/Space", options: [] }),
  c({ name: "BringtoFront", aliases: [], category: "Drafting", summary: "Bring selected objects to the front of draw order (Rhino 6)", prompt: "BringtoFront - select objects, press Enter/Space", options: [] }),
  c({ name: "SendBackward", aliases: [], category: "Drafting", summary: "Send selected objects backward in draw order (Rhino 6)", prompt: "SendBackward - select objects, press Enter/Space", options: [] }),
  c({ name: "SendToback", aliases: [], category: "Drafting", summary: "Send selected objects to the back of draw order (Rhino 6)", prompt: "SendToback - select objects, press Enter/Space", options: [] }),
  c({ name: "ClearDrawOrder", aliases: [], category: "Drafting", summary: "Clear the draw order (Rhino 6)", prompt: "ClearDrawOrder - press Enter/Space", options: [] }),
  c({ name: "ChangeSpace", aliases: [], category: "Drafting", summary: "Move objects between model and layout space (Rhino 6)", prompt: "ChangeSpace options - Space=Model|Layout or press Enter/Space (select objects)", options: [opt("Space", "string", "Layout")] }),
  c({ name: "ConvertDots", aliases: [], category: "Drafting", summary: "Convert dot annotations to point curves (Rhino 6)", prompt: "ConvertDots - press Enter/Space", options: [] }),
  c({ name: "CopyDetailToViewport", aliases: [], category: "Drafting", summary: "Copy the first layout detail's view to the viewport (Rhino 6)", prompt: "CopyDetailToViewport - press Enter/Space", options: [] }),
  c({ name: "CopyViewportToDetail", aliases: [], category: "Drafting", summary: "Copy the current viewport into a layout detail (Rhino 6)", prompt: "CopyViewportToDetail - press Enter/Space", options: [] }),
  c({ name: "CopyLayout", aliases: [], category: "Drafting", summary: "Copy the layout sheet to the layout clipboard (Rhino 6)", prompt: "CopyLayout - press Enter/Space", options: [] }),
  c({ name: "ImportLayout", aliases: [], category: "Drafting", summary: "Import a copied/JSON layout sheet (Rhino 6)", prompt: "ImportLayout options - Data=<JSON> or press Enter/Space", options: [opt("Data", "string", "")] }),
  c({ name: "DimCreaseAngle", aliases: [], category: "Drafting", summary: "Dimension the sharpest crease angle of a mesh (Rhino 6)", prompt: "DimCreaseAngle options - Tolerance or press Enter/Space (select a mesh)", options: [opt("Tolerance", "number", "5")] }),
  c({ name: "DimRecenterText", aliases: [], category: "Drafting", summary: "Recompute/recenter dimension text (Rhino 6)", prompt: "DimRecenterText - press Enter/Space", options: [] }),
  c({ name: "DupAnnotationStyle", aliases: [], category: "Drafting", summary: "Duplicate an annotation style (Rhino 6)", prompt: "DupAnnotationStyle options - Source/Name or press Enter/Space", options: [opt("Source", "string", "Default"), opt("Name", "string", "")] }),
  c({ name: "ImportAnnotationStyles", aliases: [], category: "Drafting", summary: "Import annotation styles by name (Rhino 6)", prompt: "ImportAnnotationStyles options - Names=<a,b> or press Enter/Space", options: [opt("Names", "string", "")] }),
  c({ name: "SetCurrentAnnotationStyle", aliases: [], category: "Drafting", summary: "Set the current annotation style (Rhino 6)", prompt: "SetCurrentAnnotationStyle options - Style or press Enter/Space", options: [opt("Style", "string", "Default")] }),
  c({ name: "FindText", aliases: [], category: "Drafting", summary: "Find annotation text (Rhino 6)", prompt: "FindText options - Text or press Enter/Space", options: [opt("Text", "string", "")] }),
  c({ name: "ScaleTextHeight", aliases: [], category: "Drafting", summary: "Scale text annotation heights (Rhino 6)", prompt: "ScaleTextHeight options - Factor/Height or press Enter/Space", options: [opt("Factor", "number", "1.5")] }),
  c({ name: "HatchBase", aliases: [], category: "Drafting", summary: "Create a hatch from a boundary curve/mesh (Rhino 6)", prompt: "HatchBase options - Spacing/Angle/Cross or press Enter/Space (select a curve)", options: [opt("Spacing", "number", "2"), opt("Angle", "number", "45"), opt("Cross", "bool", "false")] }),
  c({ name: "HideInDetail", aliases: [], category: "Drafting", summary: "Hide selected objects in details (Rhino 6)", prompt: "HideInDetail - select objects, press Enter/Space", options: [] }),
  c({ name: "HideLayersInDetail", aliases: [], category: "Drafting", summary: "Hide layers in details (Rhino 6)", prompt: "HideLayersInDetail options - Layer or press Enter/Space (select objects)", options: [opt("Layer", "string", "")] }),
  c({ name: "ShowInDetail", aliases: [], category: "Drafting", summary: "Show selected objects in details (Rhino 6)", prompt: "ShowInDetail - select objects, press Enter/Space", options: [] }),
  c({ name: "ShowLayersInDetail", aliases: [], category: "Drafting", summary: "Show layers in details (Rhino 6)", prompt: "ShowLayersInDetail options - Layer or press Enter/Space", options: [opt("Layer", "string", "")] }),
  c({ name: "ShowSelectedInDetail", aliases: [], category: "Drafting", summary: "Show the selected objects in details (Rhino 6)", prompt: "ShowSelectedInDetail - select objects, press Enter/Space", options: [] }),
  c({ name: "LineTypes", aliases: [], category: "Drafting", summary: "List line types (Rhino 6)", prompt: "LineTypes - press Enter/Space", options: [] }),
  c({ name: "LinetypeDisplay", aliases: [], category: "Drafting", summary: "Show/hide line-type patterns (Rhino 6)", prompt: "LinetypeDisplay options - Enabled=true|false or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "SetLineType", aliases: [], category: "Drafting", summary: "Set the line type for selected objects (Rhino 6)", prompt: "SetLineType options - LineType or press Enter/Space (select objects)", options: [opt("LineType", "string", "Continuous")] }),
  c({ name: "ExtractLineTypeSegments", aliases: [], category: "Drafting", summary: "Extract on-segments of a line type from a curve (Rhino 6)", prompt: "ExtractLineTypeSegments - select a curve, press Enter/Space", options: [] }),
  c({ name: "NestedClippingDrawing", aliases: [], category: "Drafting", summary: "Enable a nested clipping-plane drawing frame (Rhino 6)", prompt: "NestedClippingDrawing options - Position/Axis/Size or press Enter/Space", options: [opt("Position", "number", "18"), opt("Axis", "string", "z"), opt("Size", "number", "40")] }),
  c({ name: "ApplyCustomMapping", aliases: [], category: "Render", summary: "Apply a custom UV mapping mode to meshes (Rhino 6)", prompt: "ApplyCustomMapping options - Mode=box|planar|cylindrical|spherical|surface or press Enter/Space (select meshes)", options: [opt("Mode", "string", "surface")] }),
  c({ name: "ApplyOCSMapping", aliases: [], category: "Render", summary: "Apply OCS (object-coordinate) mapping (Rhino 6)", prompt: "ApplyOCSMapping - select meshes, press Enter/Space", options: [] }),
  c({ name: "BakeMapping", aliases: [], category: "Render", summary: "Bake UV mappings onto meshes (Rhino 6)", prompt: "BakeMapping - select meshes, press Enter/Space", options: [] }),
  c({ name: "MatchMapping", aliases: [], category: "Render", summary: "Match UV mapping from the first selected mesh (Rhino 6)", prompt: "MatchMapping - select source + target meshes, press Enter/Space", options: [] }),
  c({ name: "PackTextures", aliases: [], category: "Render", summary: "Pack texture mappings to a manifest (Rhino 6)", prompt: "PackTextures - press Enter/Space", options: [] }),
  c({ name: "ExtractCustomMappingObject", aliases: [], category: "Render", summary: "Extract the mapping-object frame of a mesh (Rhino 6)", prompt: "ExtractCustomMappingObject - select a mesh, press Enter/Space", options: [] }),
  c({ name: "EditLightByHighlight", aliases: [], category: "Render", summary: "Edit a light by its highlight point (Rhino 6)", prompt: "EditLightByHighlight options - Amount or press Enter/Space (select a light)", options: [opt("Amount", "number", "0.25")] }),
  c({ name: "EditLightByLooking", aliases: [], category: "Render", summary: "Edit a light by looking from it (Rhino 6)", prompt: "EditLightByLooking options - Angle or press Enter/Space (select a light)", options: [opt("Angle", "number", "20")] }),
  c({ name: "DragMode", aliases: [], category: "Edit", summary: "Set drag mode Free/Constrained (Rhino 6)", prompt: "DragMode options - Mode or press Enter/Space to toggle", options: [opt("Mode", "string", "Free")] }),
  c({ name: "DragStrength", aliases: [], category: "Edit", summary: "Set drag strength (Rhino 6)", prompt: "DragStrength options - Strength or press Enter/Space", options: [opt("Strength", "number", "0.5")] }),
  c({ name: "Lasso", aliases: [], category: "Select", summary: "Select objects inside a lasso polygon/box (Rhino 6)", prompt: "Lasso options - Points=x,y,z;... Size or press Enter/Space (cursor)", options: [opt("Points", "string", ""), opt("Size", "number", "20")] }),
  c({ name: "PointsFromUV", aliases: [], category: "Analysis", summary: "Extract UV grid lines from a mesh (Rhino 6)", prompt: "PointsFromUV options - U/V divisions or press Enter/Space (select a mesh)", options: [opt("U", "number", "4"), opt("V", "number", "4")] }),

  // ---- Wave R6-10B: Promoted 66 partials + Sel* suite + Animation/Render/Camera (gapFillR610.ts) ----
  c({ name: "BlendCrv", aliases: [], category: "Curve", summary: "Blend between two curves (or blend a curve inward) (Rhino 6)", prompt: "BlendCrv options - Radius or press Enter/Space (select two curves)", options: [opt("Radius", "number", "2")] }),
  c({ name: "BlendSrf", aliases: [], category: "Solid", summary: "Blend a surface between two surfaces (Rhino 6)", prompt: "BlendSrf - select two surfaces, press Enter/Space", options: [] }),
  c({ name: "Boss", aliases: [], category: "Solid", summary: "Add a cylindrical boss on a face (Rhino 6)", prompt: "Boss options - Radius/Height/Point or press Enter/Space (select a mesh)", options: [opt("Radius", "number", "3"), opt("Height", "number", "4"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Cage", aliases: [], category: "Solid", summary: "Create a bounding cage around the selection (Rhino 6)", prompt: "Cage options - Margin/Width/Depth/Height or press Enter/Space (select a mesh)", options: [opt("Margin", "number", "2"), opt("Width", "number", "20"), opt("Depth", "number", "20"), opt("Height", "number", "12")] }),
  c({ name: "CageEdit", aliases: [], category: "Solid", summary: "Deform a cage/mesh with distance falloff (Rhino 6)", prompt: "CageEdit options - Delta/Distance/Radius/Point or press Enter/Space (select a cage)", options: [opt("Delta", "vec3", "0,0,2"), opt("Distance", "number", "2"), opt("Radius", "number", "15")] }),
  c({ name: "ChamferSrf", aliases: [], category: "Solid", summary: "Chamfer a surface edge by pulling boundary in (Rhino 6)", prompt: "ChamferSrf options - Distance or press Enter/Space (select a surface)", options: [opt("Distance", "number", "0.6")] }),
  c({ name: "ChangeDegree", aliases: [], category: "Curve", summary: "Change curve degree by subdivision (Rhino 6)", prompt: "ChangeDegree options - Degree or press Enter/Space (select a curve)", options: [opt("Degree", "number", "3")] }),
  c({ name: "Conic", aliases: [], category: "Curve", summary: "Create a conic curve (ellipse/parabola/hyperbola) (Rhino 6)", prompt: "Conic options - Type/Radius/Eccentricity/Center or press Enter/Space", options: [opt("Type", "string", "Ellipse"), opt("Radius", "number", "6"), opt("Eccentricity", "number", "0.6"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Convert", aliases: [], category: "Edit", summary: "Convert curves to ribbon meshes or meshes to boundary curves (Rhino 6)", prompt: "Convert options - Width or press Enter/Space (select curves or meshes)", options: [opt("Width", "number", "0.4")] }),
  c({ name: "CPlane", aliases: [], category: "CPlane", summary: "Set the construction plane by name, normal or object (Rhino 6)", prompt: "CPlane options - Name/Normal/Origin or press Enter/Space (Top/Front/Right)", options: [opt("Name", "string", "Top"), opt("Normal", "vec3", "0,0,1"), opt("Origin", "vec3", "0,0,0")] }),
  c({ name: "Crv2View", aliases: [], category: "Curve", summary: "Project a curve onto a view plane (Rhino 6)", prompt: "Crv2View options - View=Top|Front|Right or press Enter/Space (select a curve)", options: [opt("View", "string", "Top")] }),
  c({ name: "CrvDeviation", aliases: [], category: "Analysis", summary: "Measure deviation between two curves (Rhino 6)", prompt: "CrvDeviation - select two curves, press Enter/Space", options: [] }),
  c({ name: "Curvature", aliases: [], category: "Analysis", summary: "Analyze curve curvature / mesh face angles (Rhino 6)", prompt: "Curvature - select a curve or mesh, press Enter/Space", options: [] }),
  c({ name: "Domain", aliases: [], category: "Curve", summary: "Report or rebuild a curve parameter domain (Rhino 6)", prompt: "Domain options - Count or press Enter/Space (select a curve/mesh)", options: [opt("Count", "number", "0")] }),
  c({ name: "EdgeSrf", aliases: [], category: "Solid", summary: "Create a surface through edge curves (Rhino 6)", prompt: "EdgeSrf - select edge curves (or a mesh with two loops), press Enter/Space", options: [] }),
  c({ name: "ExtendSrf", aliases: [], category: "Solid", summary: "Extend a surface outward in its longest directions (Rhino 6)", prompt: "ExtendSrf options - Length or press Enter/Space (select a surface)", options: [opt("Length", "number", "3")] }),
  c({ name: "ExtractIsoCurve", aliases: [], category: "Curve", summary: "Extract a U/V isocurve slice from a mesh (Rhino 6)", prompt: "ExtractIsoCurve options - U or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5")] }),
  c({ name: "ExtractSrf", aliases: [], category: "Solid", summary: "Extract a standalone copy surface (Rhino 6)", prompt: "ExtractSrf - select a surface, press Enter/Space", options: [] }),
  c({ name: "ExtractWireframe", aliases: [], category: "Curve", summary: "Extract mesh edges as wireframe curves (Rhino 6)", prompt: "ExtractWireframe options - Limit or press Enter/Space (select a mesh)", options: [opt("Limit", "number", "400")] }),
  c({ name: "ExtrudeCrvTapered", aliases: [], category: "Solid", summary: "Extrude a curve with a taper (Rhino 6)", prompt: "ExtrudeCrvTapered options - Height/Taper or press Enter/Space (select a profile curve)", options: [opt("Height", "number", "12"), opt("Taper", "number", "0.6")] }),
  c({ name: "ExtrudeCrvToPoint", aliases: [], category: "Solid", summary: "Extrude a curve to an apex point (Rhino 6)", prompt: "ExtrudeCrvToPoint options - Point/Apex/Height or press Enter/Space (select a profile curve)", options: [opt("Point", "vec3", "0,0,15"), opt("Height", "number", "15")] }),
  c({ name: "File", aliases: [], category: "File", summary: "File operations: document info, save manifest, print (Rhino 6)", prompt: "File options - Action=Info|Save|Export|Print|New|Open or press Enter/Space", options: [opt("Action", "string", "Info"), opt("File", "string", "")] }),
  c({ name: "FilletSrf", aliases: [], category: "Solid", summary: "Fillet a surface by softening its edges (Rhino 6)", prompt: "FilletSrf options - Radius/Iterations or press Enter/Space (select a surface)", options: [opt("Radius", "number", "1"), opt("Iterations", "number", "2")] }),
  c({ name: "Fin", aliases: [], category: "Solid", summary: "Add a thin vertical fin plate (Rhino 6)", prompt: "Fin options - Height/Thickness/Width or press Enter/Space (select a mesh)", options: [opt("Height", "number", "8"), opt("Thickness", "number", "0.6"), opt("Width", "number", "16")] }),
  c({ name: "Flat", aliases: [], category: "Edit", summary: "Flatten objects onto their dominant plane (Rhino 6)", prompt: "Flat - select meshes/curves, press Enter/Space", options: [] }),
  c({ name: "Flow", aliases: [], category: "Transform", summary: "Flow curves/meshes onto a target surface (Rhino 6)", prompt: "Flow - select a target surface plus curve(s), press Enter/Space", options: [] }),
  c({ name: "InsertKnot", aliases: [], category: "Curve", summary: "Insert a knot into a curve (Rhino 6)", prompt: "InsertKnot options - U/Point or press Enter/Space (select a curve)", options: [opt("U", "number", "0.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "InsertPoint", aliases: [], category: "Curve", summary: "Insert a control point into a curve (Rhino 6)", prompt: "InsertPoint options - U/Point or press Enter/Space (select a curve)", options: [opt("U", "number", "0.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Intersect", aliases: [], category: "Analysis", summary: "Intersect two curves or two meshes (Rhino 6)", prompt: "Intersect - select two curves or two meshes, press Enter/Space", options: [] }),
  c({ name: "Lines", aliases: [], category: "Curve", summary: "Break a curve into line segments, or make a line grid (Rhino 6)", prompt: "Lines options - Count/Size or press Enter/Space (select a curve, or cursor grid)", options: [opt("Count", "number", "5"), opt("Size", "number", "20")] }),
  c({ name: "List", aliases: [], category: "File", summary: "List selected (or all) object properties (Rhino 6)", prompt: "List - press Enter/Space (selection listed, else whole document)", options: [] }),
  c({ name: "MakeHole", aliases: [], category: "Solid", summary: "Preview a rectangular mesh through-opening; round and blind cuts unavailable", prompt: "Preselect one vertical box wall and a closed rectangle inside its face. Both layers must be visible and unlocked. Model unchanged until Confirm.", options: [] }),
  c({ name: "MeshTrim", aliases: [], category: "Solid", summary: "Trim a mesh with a box (Rhino 6)", prompt: "MeshTrim options - Size/Keep/Center or press Enter/Space (select a mesh)", options: [opt("Size", "number", "10"), opt("Keep", "string", "Outside")] }),
  c({ name: "MoveFace", aliases: [], category: "Edit", summary: "Move the face nearest the cursor along its normal (Rhino 6)", prompt: "MoveFace options - Distance/Point or press Enter/Space (select a mesh)", options: [opt("Distance", "number", "2"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "NetworkSrf", aliases: [], category: "Solid", summary: "Create a network surface through curve sets (Rhino 6)", prompt: "NetworkSrf - select U/V network curves, press Enter/Space", options: [] }),
  c({ name: "New", aliases: [], category: "File", summary: "Start a new blank document (Rhino 6)", prompt: "New — start a blank project after confirming any existing work", options: [] }),
  c({ name: "OffsetMesh", aliases: [], category: "Solid", summary: "Offset a mesh along its vertex normals (Rhino 6)", prompt: "OffsetMesh options - Distance or press Enter/Space (select a mesh)", options: [opt("Distance", "number", "1")] }),
  c({ name: "OffsetSrf", aliases: [], category: "Solid", summary: "Offset a surface along its normals (Rhino 6)", prompt: "OffsetSrf options - Distance or press Enter/Space (select a surface)", options: [opt("Distance", "number", "1")] }),
  c({ name: "On", aliases: [], category: "Visibility", summary: "Turn on hidden objects, or toggle control points (Rhino 6)", prompt: "On options - Target=Points or press Enter/Space (unhides selection)", options: [opt("Target", "string", "")] }),
  c({ name: "Orient", aliases: [], category: "Transform", summary: "Orient a copy of the first mesh onto the second (Rhino 6)", prompt: "Orient options - Point or press Enter/Space (select source + target meshes)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Orient3Pt", aliases: [], category: "Transform", summary: "Orient by three points (Rhino 6)", prompt: "Orient3Pt options - Point/To1/To2 or press Enter/Space (select a mesh)", options: [opt("Point", "vec3", "0,0,0"), opt("To2", "vec3", "0,0,0")] }),
  c({ name: "Plan", aliases: [], category: "Edit", summary: "Planarize objects onto their best-fit plane (Rhino 6)", prompt: "Plan - select meshes/curves, press Enter/Space", options: [] }),
  c({ name: "PlanarSrf", aliases: ["srf"], category: "Solid", summary: "Create a planar surface from one closed outline", prompt: "PlanarSrf: select one closed outline, or explicitly enter Width and Height with no selection.", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "PointDeviation", aliases: [], category: "Analysis", summary: "Measure curve-point deviation to a surface (Rhino 6)", prompt: "PointDeviation - select a curve and a mesh, press Enter/Space", options: [] }),
  c({ name: "Project", aliases: [], category: "Curve", summary: "Project lines or polylines onto one selected display mesh or SubD", prompt: "Preselect lines or polylines, Shift-click one mesh or SubD, then run Project. View=Top (world Z, default), Front (Y), Right (X) or Direction=CPlaneZ", options: [opt("View", "string", ""), opt("Direction", "string", "")] }),
  c({ name: "Projection", aliases: [], category: "Drafting", summary: "Create projection outlines/curves (Rhino 6)", prompt: "Projection options - View=Top|Front|Right or press Enter/Space (select objects)", options: [opt("View", "string", "Top")] }),
  c({ name: "Pull", aliases: [], category: "Curve", summary: "Pull lines or polylines to a planar target only", prompt: "Preselect lines or polylines, Shift-click one planar mesh or flat SubD, then run Pull. Entire path must land inside.", options: [] }),
  c({ name: "RailRevolve", aliases: [], category: "Solid", summary: "Revolve a profile around an axis (Rhino 6)", prompt: "RailRevolve options - Angle/Axis/Origin/Segments or press Enter/Space (select a profile)", options: [opt("Angle", "number", "360"), opt("Axis", "vec3", "0,0,1"), opt("Origin", "vec3", "0,0,0"), opt("Segments", "number", "24")] }),
  c({ name: "Rebuild", aliases: [], category: "Curve", summary: "Rebuild a curve to a point count (Rhino 6)", prompt: "Rebuild options - Count or press Enter/Space (select a curve)", options: [opt("Count", "number", "16")] }),
  c({ name: "Render", aliases: [], category: "Render", summary: "Render the viewport (Rendered mode + capture) (Rhino 6)", prompt: "Render - press Enter/Space to render the current view", options: [] }),
  c({ name: "Rib", aliases: [], category: "Solid", summary: "Add a rib plate spanning a solid (Rhino 6)", prompt: "Rib options - Thickness/Direction or press Enter/Space (select a mesh)", options: [opt("Thickness", "number", "0.8"), opt("Direction", "string", "y")] }),
  c({ name: "ShrinkTrimmedSrf", aliases: [], category: "Solid", summary: "Shrink a trimmed surface UV domain (Rhino 6)", prompt: "ShrinkTrimmedSrf options - Factor or press Enter/Space (select a surface)", options: [opt("Factor", "number", "0.9")] }),
  c({ name: "SimplifyCrv", aliases: [], category: "Curve", summary: "Simplify a curve within a tolerance (Rhino 6)", prompt: "SimplifyCrv options - Tolerance or press Enter/Space (select a curve)", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Slab", aliases: [], category: "Solid", summary: "Create a flat floor slab (architectural) (Rhino 6)", prompt: "Slab options - Width/Depth/Thickness/Elevation or press Enter/Space (select a mesh)", options: [opt("Width", "number", "24"), opt("Depth", "number", "16"), opt("Thickness", "number", "0.8"), opt("Elevation", "number", "0")] }),
  c({ name: "Smooth", aliases: [], category: "Edit", summary: "Smooth selected meshes (Rhino 6)", prompt: "Smooth options - Iterations/Strength or press Enter/Space (select meshes)", options: [opt("Iterations", "number", "2"), opt("Strength", "number", "0.4")] }),
  c({ name: "Split", aliases: [], category: "Edit", summary: "Cut one selected mesh into two open meshes (no caps)", prompt: "Split Axis=Z Point=0,0,0 — select one mesh; document units, no caps", options: [opt("Axis", "string", "z"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "SplitDisjointMesh", aliases: [], category: "Edit", summary: "Split a mesh into disjoint components (Rhino 6)", prompt: "SplitDisjointMesh - select a mesh, press Enter/Space", options: [] }),
  c({ name: "Sweep1", aliases: [], category: "Solid", summary: "Sweep a profile along one rail curve (Rhino 6)", prompt: "Sweep1 - select rail then profile curves, press Enter/Space", options: [] }),
  c({ name: "Sweep2", aliases: [], category: "Solid", summary: "Sweep a profile between two rails (Rhino 6)", prompt: "Sweep2 - select rail, rail, profile curves, press Enter/Space", options: [] }),
  c({ name: "Trim", aliases: [], category: "Edit", summary: "Clip one selected mesh with an explicit axis plane (no caps or curve trimming)", prompt: "Trim Axis=X Point=0,0,0 Keep=Positive — select one mesh; no caps", options: [opt("Axis", "string", "z"), opt("Point", "vec3", "0,0,0"), opt("Keep", "string", "Positive")] }),
  c({ name: "TweenCurves", aliases: [], category: "Curve", summary: "Create tween curves between two curves (Rhino 6)", prompt: "TweenCurves options - Count or press Enter/Space (select two curves)", options: [opt("Count", "number", "3")] }),
  c({ name: "UnifyMeshNormals", aliases: [], category: "Edit", summary: "Unify mesh face winding and normals (Rhino 6)", prompt: "UnifyMeshNormals - select meshes, press Enter/Space", options: [] }),
  c({ name: "UnrollSrf", aliases: [], category: "Solid", summary: "Unroll/develop a surface onto the XY plane (Rhino 6)", prompt: "UnrollSrf - select a surface, press Enter/Space", options: [] }),
  c({ name: "Untrim", aliases: [], category: "Solid", summary: "Restore trimmed openings of a surface (Rhino 6)", prompt: "Untrim - select a trimmed surface, press Enter/Space", options: [] }),
  c({ name: "View", aliases: ["SetView"], category: "View", summary: "Switch to a world camera preset; orthographic presets open a single viewport", prompt: "View Top / SetView World Top — Top, Bottom, Left, Right, Front, Back, Perspective, Isometric; CPlane not supported", options: [opt("View", "string", "Perspective")] }),
  c({ name: "Weight", aliases: [], category: "Curve", summary: "Set curve control-point weights (Rhino 6)", prompt: "Weight options - Weight or press Enter/Space (select a curve)", options: [opt("Weight", "number", "1")] }),
  // Selection suite (Sel*)
  c({ name: "SelAnnotationStyle", aliases: [], category: "Select", summary: "Select objects by annotation style (Rhino 6)", prompt: "SelAnnotationStyle options - Style or press Enter/Space", options: [opt("Style", "string", "Default")] }),
  c({ name: "SelBadObjects", aliases: [], category: "Select", summary: "Select bad/open/degenerate objects (Rhino 6)", prompt: "SelBadObjects - press Enter/Space", options: [] }),
  c({ name: "SelBlockInstanceNamed", aliases: [], category: "Select", summary: "Select block instances by name (Rhino 6)", prompt: "SelBlockInstanceNamed options - Name or press Enter/Space", options: [opt("Name", "string", "")] }),
  c({ name: "SelBoundary", aliases: [], category: "Select", summary: "Select objects with boundary edges (Rhino 6)", prompt: "SelBoundary - press Enter/Space", options: [] }),
  c({ name: "SelBox", aliases: [], category: "Select", summary: "Select objects inside a box (Rhino 6)", prompt: "SelBox options - Size/Center or press Enter/Space (cursor)", options: [opt("Size", "vec3", "20,20,20"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "SelBrush", aliases: [], category: "Select", summary: "Brush-select objects near the cursor (Rhino 6)", prompt: "SelBrush options - Radius or press Enter/Space (cursor)", options: [opt("Radius", "number", "12")] }),
  c({ name: "SelBrushPoints", aliases: [], category: "Select", summary: "Brush-select point objects near the cursor (Rhino 6)", prompt: "SelBrushPoints options - Radius or press Enter/Space (cursor)", options: [opt("Radius", "number", "12")] }),
  c({ name: "SelChain", aliases: [], category: "Select", summary: "Select a positional chain of open curves", prompt: "SelChain - preselect one open curve; Direction=Forward|Backward|Both GapTolerance=0.05", options: [opt("Direction", "string", "Both"), opt("GapTolerance", "number", "0.05"), opt("ChainContinuity", "string", "Position")] }),
  c({ name: "SelChildren", aliases: [], category: "Select", summary: "Select record-history children of the selection (Rhino 6)", prompt: "SelChildren - select parents, press Enter/Space", options: [] }),
  c({ name: "SelCircular", aliases: [], category: "Select", summary: "Select circular curves and round solids (Rhino 6)", prompt: "SelCircular - press Enter/Space", options: [] }),
  c({ name: "SelClippingPlaneInViewport", aliases: [], category: "Select", summary: "Select the clipping plane in the viewport (Rhino 6)", prompt: "SelClippingPlaneInViewport - press Enter/Space", options: [] }),
  c({ name: "SelClosedMesh", aliases: [], category: "Select", summary: "Select closed (watertight) meshes (Rhino 6)", prompt: "SelClosedMesh - press Enter/Space", options: [] }),
  c({ name: "SelClosedSrf", aliases: [], category: "Select", summary: "Select closed surfaces (Rhino 6)", prompt: "SelClosedSrf - press Enter/Space", options: [] }),
  c({ name: "SelConnected", aliases: [], category: "Select", summary: "Select meshes connected to the selection (Rhino 6)", prompt: "SelConnected - select a seed mesh, press Enter/Space", options: [] }),
  c({ name: "SelControlPoint", aliases: [], category: "Select", summary: "Select control-point objects (Rhino 6)", prompt: "SelControlPoint - press Enter/Space", options: [] }),
  c({ name: "SelControlPointRegion", aliases: [], category: "Select", summary: "Select control points in a region (Rhino 6)", prompt: "SelControlPointRegion options - Width/Height/Center or press Enter/Space", options: [opt("Width", "number", "20"), opt("Height", "number", "20")] }),
  c({ name: "SelDimAngular", aliases: [], category: "Select", summary: "Select angular dimensions (Rhino 6)", prompt: "SelDimAngular - press Enter/Space", options: [] }),
  c({ name: "SelDimCentermark", aliases: [], category: "Select", summary: "Select centermark dimensions (Rhino 6)", prompt: "SelDimCentermark - press Enter/Space", options: [] }),
  c({ name: "SelDimLinear", aliases: [], category: "Select", summary: "Select linear dimensions (Rhino 6)", prompt: "SelDimLinear - press Enter/Space", options: [] }),
  c({ name: "SelDimOrdinate", aliases: [], category: "Select", summary: "Select ordinate dimensions (Rhino 6)", prompt: "SelDimOrdinate - press Enter/Space", options: [] }),
  c({ name: "SelDimOverride", aliases: [], category: "Select", summary: "Select dimensions with overrides (Rhino 6)", prompt: "SelDimOverride options - Value or press Enter/Space", options: [opt("Value", "string", "")] }),
  c({ name: "SelDimRadial", aliases: [], category: "Select", summary: "Select radial dimensions (Rhino 6)", prompt: "SelDimRadial - press Enter/Space", options: [] }),
  c({ name: "SelDimTextOverride", aliases: [], category: "Select", summary: "Select dimensions with text overrides (Rhino 6)", prompt: "SelDimTextOverride - press Enter/Space", options: [] }),
  c({ name: "SelDupAll", aliases: [], category: "Select", summary: "Select all duplicate geometry (Rhino 6)", prompt: "SelDupAll - press Enter/Space", options: [] }),
  c({ name: "SelectionFilter", aliases: [], category: "Select", summary: "Set the object selection filter (Rhino 6)", prompt: "SelectionFilter options - Filter/Enabled or press Enter/Space", options: [opt("Filter", "string", "All"), opt("Enabled", "bool", "true")] }),
  c({ name: "SelEdgeLoop", aliases: [], category: "Select", summary: "Select a SubD control edge loop", prompt: "SelEdgeLoop - pick SubD edges, Ctrl-click a seed to remove, Enter accepts", options: [] }),
  c({ name: "SelEdgeRing", aliases: [], category: "Select", summary: "Select a SubD control edge ring", prompt: "SelEdgeRing - pick SubD edges, Ctrl-click a seed to remove, Enter accepts", options: [] }),
  c({ name: "SelExtrusion", aliases: [], category: "Select", summary: "Select extruded solids (Rhino 6)", prompt: "SelExtrusion - press Enter/Space", options: [] }),
  c({ name: "SelFaceLoop", aliases: [], category: "Select", summary: "Select a SubD quad face strip", prompt: "SelFaceLoop - pick an edge shared by two SubD quads, Enter accepts", options: [] }),
  c({ name: "SelFence", aliases: [], category: "Select", summary: "Fence-select objects crossing a fence (Rhino 6)", prompt: "SelFence options - Width/Height/Center or press Enter/Space (cursor)", options: [opt("Width", "number", "24"), opt("Height", "number", "24")] }),
  c({ name: "SelFontUse", aliases: [], category: "Select", summary: "Select text by font use (Rhino 6)", prompt: "SelFontUse options - Font or press Enter/Space", options: [opt("Font", "string", "")] }),
  c({ name: "SelID", aliases: [], category: "Select", summary: "Select an object by id or name (Rhino 6)", prompt: "SelID options - Id or press Enter/Space", options: [opt("Id", "string", "")] }),
  c({ name: "SelKey", aliases: [], category: "Select", summary: "Select objects by user-data key (Rhino 6)", prompt: "SelKey options - Key or press Enter/Space", options: [opt("Key", "string", "")] }),
  c({ name: "SelKeyValue", aliases: [], category: "Select", summary: "Select (or set) user-data key/value pairs (Rhino 6)", prompt: "SelKeyValue options - Key/Value/Set or press Enter/Space", options: [opt("Key", "string", ""), opt("Value", "string", ""), opt("Set", "bool", "false")] }),
  c({ name: "SelLayerNumber", aliases: [], category: "Select", summary: "Select objects on a layer by number (Rhino 6)", prompt: "SelLayerNumber options - Number/Layer or press Enter/Space", options: [opt("Number", "number", "1"), opt("Layer", "string", "")] }),
  c({ name: "SelLineType", aliases: [], category: "Select", summary: "Select objects by line type (Rhino 6)", prompt: "SelLineType options - LineType or press Enter/Space", options: [opt("LineType", "string", "Continuous")] }),
  c({ name: "SelMirroredBlocks", aliases: [], category: "Select", summary: "Select mirrored block instances (Rhino 6)", prompt: "SelMirroredBlocks - press Enter/Space", options: [] }),
  c({ name: "SelNakedMeshEdgePt", aliases: [], category: "Select", summary: "Select meshes/points at naked mesh edges (Rhino 6)", prompt: "SelNakedMeshEdgePt - press Enter/Space", options: [] }),
  c({ name: "SelNonManifold", aliases: [], category: "Select", summary: "Select non-manifold meshes (Rhino 6)", prompt: "SelNonManifold - press Enter/Space", options: [] }),
  c({ name: "SelObjectsWithHistory", aliases: [], category: "Select", summary: "Select objects with record history (Rhino 6)", prompt: "SelObjectsWithHistory - press Enter/Space", options: [] }),
  c({ name: "SelOpenMesh", aliases: [], category: "Select", summary: "Select open meshes (Rhino 6)", prompt: "SelOpenMesh - press Enter/Space", options: [] }),
  c({ name: "SelOpenSrf", aliases: [], category: "Select", summary: "Select open surfaces (Rhino 6)", prompt: "SelOpenSrf - press Enter/Space", options: [] }),
  c({ name: "SelParents", aliases: [], category: "Select", summary: "Select record-history parents of the selection (Rhino 6)", prompt: "SelParents - select children, press Enter/Space", options: [] }),
  c({ name: "SelPicture", aliases: [], category: "Select", summary: "Select picture-plane objects (Rhino 6)", prompt: "SelPicture - press Enter/Space", options: [] }),
  c({ name: "SelPlanarCrv", aliases: [], category: "Select", summary: "Select planar curves (Rhino 6)", prompt: "SelPlanarCrv - press Enter/Space", options: [] }),
  c({ name: "SelPlanarSrf", aliases: [], category: "Select", summary: "Select planar surfaces (Rhino 6)", prompt: "SelPlanarSrf - press Enter/Space", options: [] }),
  c({ name: "SelPtCloud", aliases: [], category: "Select", summary: "Select point clouds (Rhino 6)", prompt: "SelPtCloud - press Enter/Space", options: [] }),
  c({ name: "SelRectangular", aliases: [], category: "Select", summary: "Select rectangular curves/solids (Rhino 6)", prompt: "SelRectangular - press Enter/Space", options: [] }),
  c({ name: "SelSelfIntersectingCrv", aliases: [], category: "Select", summary: "Select self-intersecting curves (Rhino 6)", prompt: "SelSelfIntersectingCrv - press Enter/Space", options: [] }),
  c({ name: "SelTrimmedSrf", aliases: [], category: "Select", summary: "Select trimmed surfaces (Rhino 6)", prompt: "SelTrimmedSrf - press Enter/Space", options: [] }),
  c({ name: "SelU", aliases: [], category: "Select", summary: "Select a U-row sub-object (parent mesh) (Rhino 6)", prompt: "SelU options - U/V or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5")] }),
  c({ name: "SelUntrimmedSrf", aliases: [], category: "Select", summary: "Select untrimmed surfaces (Rhino 6)", prompt: "SelUntrimmedSrf - press Enter/Space", options: [] }),
  c({ name: "SelUV", aliases: [], category: "Select", summary: "Select a UV cell sub-object (parent mesh) (Rhino 6)", prompt: "SelUV options - U/V or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5"), opt("V", "number", "0.5")] }),
  c({ name: "SelV", aliases: [], category: "Select", summary: "Select a V-column sub-object (parent mesh) (Rhino 6)", prompt: "SelV options - V or press Enter/Space (select a mesh)", options: [opt("V", "number", "0.5")] }),
  c({ name: "SelValue", aliases: [], category: "Select", summary: "Select objects by user-data value (Rhino 6)", prompt: "SelValue options - Value or press Enter/Space", options: [opt("Value", "string", "")] }),
  c({ name: "SelVolumeObject", aliases: [], category: "Select", summary: "Select volume (closed solid) objects (Rhino 6)", prompt: "SelVolumeObject options - MinVolume or press Enter/Space", options: [opt("MinVolume", "number", "0")] }),
  c({ name: "SelVolumeSphere", aliases: [], category: "Select", summary: "Select sphere-like volume objects (Rhino 6)", prompt: "SelVolumeSphere - press Enter/Space", options: [] }),
  // Animation, render & camera
  c({ name: "PlayAnimation", aliases: [], category: "Render", summary: "Play/pause the current animation (Rhino 6)", prompt: "PlayAnimation - press Enter/Space to toggle playback", options: [] }),
  c({ name: "RecordAnimation", aliases: [], category: "Render", summary: "Record animation frames (Rhino 6)", prompt: "RecordAnimation - press Enter/Space to toggle recording", options: [] }),
  c({ name: "SetFlythroughAnimation", aliases: [], category: "Render", summary: "Set a flythrough camera animation (Rhino 6)", prompt: "SetFlythroughAnimation options - Frames/Fps or press Enter/Space", options: [opt("Frames", "number", "48"), opt("Fps", "number", "30")] }),
  c({ name: "SetOneDaySunAnimation", aliases: [], category: "Render", summary: "Set a one-day sun animation (Rhino 6)", prompt: "SetOneDaySunAnimation options - Fps or press Enter/Space", options: [opt("Fps", "number", "30")] }),
  c({ name: "SetPathAnimation", aliases: [], category: "Render", summary: "Set a path camera animation from a curve (Rhino 6)", prompt: "SetPathAnimation options - Frames/Fps or press Enter/Space (select a path curve)", options: [opt("Frames", "number", "48"), opt("Fps", "number", "30")] }),
  c({ name: "SetSeasonalSunAnimation", aliases: [], category: "Render", summary: "Set a seasonal sun animation (Rhino 6)", prompt: "SetSeasonalSunAnimation options - Fps or press Enter/Space", options: [opt("Fps", "number", "30")] }),
  c({ name: "SetTurnTableAnimation", aliases: [], category: "Render", summary: "Set a turntable orbit animation (Rhino 6)", prompt: "SetTurnTableAnimation options - Frames/Fps or press Enter/Space", options: [opt("Frames", "number", "36"), opt("Fps", "number", "30")] }),
  c({ name: "ViewFirstFrame", aliases: [], category: "View", summary: "Go to the first animation frame (Rhino 6)", prompt: "ViewFirstFrame - press Enter/Space", options: [] }),
  c({ name: "ViewFrameNumber", aliases: [], category: "View", summary: "Go to a numbered animation frame (Rhino 6)", prompt: "ViewFrameNumber options - Frame or press Enter/Space", options: [opt("Frame", "number", "1")] }),
  c({ name: "ViewLastFrame", aliases: [], category: "View", summary: "Go to the last animation frame (Rhino 6)", prompt: "ViewLastFrame - press Enter/Space", options: [] }),
  c({ name: "ViewNextFrame", aliases: [], category: "View", summary: "Go to the next animation frame (Rhino 6)", prompt: "ViewNextFrame - press Enter/Space", options: [] }),
  c({ name: "ViewPreviousFrame", aliases: [], category: "View", summary: "Go to the previous animation frame (Rhino 6)", prompt: "ViewPreviousFrame - press Enter/Space", options: [] }),
  c({ name: "RenderedViewport", aliases: [], category: "Render", summary: "Set the viewport to Rendered mode (Rhino 6)", prompt: "RenderedViewport - press Enter/Space", options: [] }),
  c({ name: "RenderInWindow", aliases: [], category: "Render", summary: "Render in a render window (Rhino 6)", prompt: "RenderInWindow options - Width/Height or press Enter/Space", options: [opt("Width", "number", "1280"), opt("Height", "number", "720")] }),
  c({ name: "RenderMergeIdenticalMaterials", aliases: [], category: "Render", summary: "Merge identical materials when rendering (Rhino 6)", prompt: "RenderMergeIdenticalMaterials options - Enabled or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "RenderPreview", aliases: [], category: "Render", summary: "Render a quick preview (Rhino 6)", prompt: "RenderPreview options - Width/Height or press Enter/Space", options: [opt("Width", "number", "640"), opt("Height", "number", "360")] }),
  c({ name: "RenderWindow", aliases: [], category: "Render", summary: "Open the render window (Rhino 6)", prompt: "RenderWindow options - Width/Height or press Enter/Space", options: [opt("Width", "number", "1280"), opt("Height", "number", "720")] }),
  c({ name: "SaveRenderWindowAs", aliases: [], category: "Render", summary: "Save the render window image (Rhino 6)", prompt: "SaveRenderWindowAs options - File or press Enter/Space", options: [opt("File", "string", "tomo3d-render.png")] }),
  c({ name: "SetSpotlightToView", aliases: [], category: "Render", summary: "Aim/move a spotlight to the current view (Rhino 6)", prompt: "SetSpotlightToView options - Target/Intensity/Angle or press Enter/Space", options: [opt("Target", "vec3", "0,0,0"), opt("Intensity", "number", "2"), opt("Angle", "number", "45")] }),
  c({ name: "SetViewToSpotlight", aliases: [], category: "View", summary: "Move the camera to a spotlight (Rhino 6)", prompt: "SetViewToSpotlight - press Enter/Space (selected/first spotlight)", options: [] }),
  c({ name: "RotateView", aliases: [], category: "View", summary: "Rotate the view by an angle (Rhino 6)", prompt: "RotateView options - Angle or press Enter/Space", options: [opt("Angle", "number", "45")] }),
  c({ name: "TiltView", aliases: [], category: "View", summary: "Tilt the view above the horizon (Rhino 6)", prompt: "TiltView options - Angle or press Enter/Space", options: [opt("Angle", "number", "35")] }),
  c({ name: "UndoView", aliases: [], category: "View", summary: "Undo the last camera/view change (Rhino 6)", prompt: "UndoView - press Enter/Space", options: [] }),
  c({ name: "RedoView", aliases: [], category: "View", summary: "Redo a camera/view change (Rhino 6)", prompt: "RedoView - press Enter/Space", options: [] }),
  c({ name: "Zoom1To1Calibrate", aliases: [], category: "View", summary: "Calibrate 1:1 zoom scale (Rhino 6)", prompt: "Zoom1To1Calibrate options - PixelsPerUnit/KnownLength or press Enter/Space", options: [opt("PixelsPerUnit", "number", "96"), opt("KnownLength", "number", "0")] }),
  c({ name: "ZoomLens", aliases: [], category: "View", summary: "Set the camera lens focal length (Rhino 6)", prompt: "ZoomLens options - FocalLength or press Enter/Space", options: [opt("FocalLength", "number", "50")] }),
  c({ name: "ZoomNaked", aliases: [], category: "View", summary: "Zoom to meshes with naked edges (Rhino 6)", prompt: "ZoomNaked - press Enter/Space", options: [] }),

  // ---- Wave R6-11B: Final 134 Rhino 6.0 commands (gapFillR611.ts) ----
  c({ name: "AddMissingBlockAttributeKeys", aliases: [], category: "Block", summary: "Add missing attribute keys to block instances (Rhino 6)", prompt: "AddMissingBlockAttributeKeys options - Keys or press Enter/Space (select blocks)", options: [opt("Keys", "string", "Tag,Value,Type")] }),
  c({ name: "AddNgonsToMesh", aliases: [], category: "Edit", summary: "Merge coplanar triangles into n-gon faces (Rhino 6)", prompt: "AddNgonsToMesh options - Angle or press Enter/Space (select a mesh)", options: [opt("Angle", "number", "5")] }),
  c({ name: "ApplyMesh", aliases: [], category: "Edit", summary: "Apply a source mesh onto target meshes (Rhino 6)", prompt: "ApplyMesh - select source then target mesh(es), press Enter/Space", options: [] }),
  c({ name: "ApplyMeshUVN", aliases: [], category: "Edit", summary: "Apply a mesh flattened onto its UVN plane (Rhino 6)", prompt: "ApplyMeshUVN - select source then target mesh(es), press Enter/Space", options: [] }),
  c({ name: "AttachGHSData", aliases: [], category: "File", summary: "Attach Grasshopper data to objects (Rhino 6)", prompt: "AttachGHSData options - File or press Enter/Space (select objects)", options: [opt("File", "string", "grasshopper.gh")] }),
  c({ name: "Bounce", aliases: [], category: "Edit", summary: "Bounce selected meshes (gravity cycle) (Rhino 6)", prompt: "Bounce options - Height or press Enter/Space (select meshes)", options: [opt("Height", "number", "2")] }),
  c({ name: "Cancel", aliases: [], category: "Edit", summary: "Cancel the current command (Rhino 6)", prompt: "Cancel - press Enter/Space", options: [] }),
  c({ name: "Containers", aliases: [], category: "File", summary: "List geometry containers/plugins (Rhino 6)", prompt: "Containers - press Enter/Space to list containers", options: [] }),
  c({ name: "ConvertTextToBlockAttribute", aliases: [], category: "Block", summary: "Convert text objects to block attributes (Rhino 6)", prompt: "ConvertTextToBlockAttribute options - Key or press Enter/Space (select text + block)", options: [opt("Key", "string", "Text")] }),
  c({ name: "CSec", aliases: [], category: "Analysis", summary: "Cross-section curve of a mesh at a plane (Rhino 6)", prompt: "CSec options - Z or press Enter/Space (select a mesh)", options: [opt("Z", "number", "0")] }),
  c({ name: "CullControlPolygon", aliases: [], category: "Curve", summary: "Remove curve points near the chord (Rhino 6)", prompt: "CullControlPolygon options - Tolerance or press Enter/Space (select a curve)", options: [opt("Tolerance", "number", "0.1")] }),
  c({ name: "Current", aliases: [], category: "Edit", summary: "Show or set the current layer (Rhino 6)", prompt: "Current options - Layer or press Enter/Space to report", options: [opt("Layer", "string", "")] }),
  c({ name: "DeleteMeshNgons", aliases: [], category: "Edit", summary: "Delete triangles inside n-gon faces (Rhino 6)", prompt: "DeleteMeshNgons - select a mesh, press Enter/Space", options: [] }),
  c({ name: "DivideAlongCreases", aliases: [], category: "Edit", summary: "Split mesh vertices along crease edges (Rhino 6)", prompt: "DivideAlongCreases options - Angle or press Enter/Space (select a mesh)", options: [opt("Angle", "number", "35")] }),
  c({ name: "EditPtOn", aliases: [], category: "Edit", summary: "Show edit points on selected objects (Rhino 6)", prompt: "EditPtOn - press Enter/Space (select objects)", options: [] }),
  c({ name: "Enable", aliases: [], category: "Edit", summary: "Enable/disable subsequent operations (Rhino 6)", prompt: "Enable options - Enabled or press Enter/Space to toggle", options: [opt("Enabled", "bool", "true")] }),
  c({ name: "ExportRUIFile", aliases: [], category: "File", summary: "Export the UI (toolbar) file (Rhino 6)", prompt: "ExportRUIFile options - File or press Enter/Space", options: [opt("File", "string", "tomo3d-ui.rui")] }),
  c({ name: "ExtendCrvOnSrf", aliases: [], category: "Curve", summary: "Extend a curve along a surface (Rhino 6)", prompt: "ExtendCrvOnSrf options - Length or press Enter/Space (select a curve)", options: [opt("Length", "number", "3")] }),
  c({ name: "ExtendDynamic", aliases: [], category: "Curve", summary: "Dynamically extend curve ends (Rhino 6)", prompt: "ExtendDynamic options - Distance or press Enter/Space (select a curve)", options: [opt("Distance", "number", "3")] }),
  c({ name: "FileExplorer", aliases: [], category: "File", summary: "Open the file explorer panel (Rhino 6)", prompt: "FileExplorer - press Enter/Space", options: [] }),
  c({ name: "FilletCorners", aliases: [], category: "Curve", summary: "Fillet polyline corners with arcs (Rhino 6)", prompt: "FilletCorners options - Radius/Segments or press Enter/Space (select a polyline)", options: [opt("Radius", "number", "1"), opt("Segments", "number", "4")] }),
  c({ name: "FitCurveToSurface", aliases: [], category: "Curve", summary: "Fit curve points onto a surface (Rhino 6)", prompt: "FitCurveToSurface - select curve + target mesh, press Enter/Space", options: [] }),
  c({ name: "HandleCurve", aliases: [], category: "Curve", summary: "Create a handle curve offset from a curve (Rhino 6)", prompt: "HandleCurve options - Offset or press Enter/Space (select a curve)", options: [opt("Offset", "vec3", "0,0,2")] }),
  c({ name: "HBar", aliases: [], category: "View", summary: "Open the horizontal toolbar panel (Rhino 6)", prompt: "HBar - press Enter/Space", options: [] }),
  c({ name: "InsertEditPoint", aliases: [], category: "Curve", summary: "Insert an edit point near the cursor (Rhino 6)", prompt: "InsertEditPoint options - Point or press Enter/Space (cursor, select a curve)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "InsertLineIntoCrv", aliases: [], category: "Curve", summary: "Insert interpolated points into curve segments (Rhino 6)", prompt: "InsertLineIntoCrv options - Count or press Enter/Space (select a curve)", options: [opt("Count", "number", "3")] }),
  c({ name: "LimitReferenceModel", aliases: [], category: "File", summary: "Limit a reference model attachment (Rhino 6)", prompt: "LimitReferenceModel options - File or press Enter/Space", options: [opt("File", "string", "reference.3dm")] }),
  c({ name: "MakeUniformUV", aliases: [], category: "Render", summary: "Write a uniform planar UV channel (Rhino 6)", prompt: "MakeUniformUV - select a mesh, press Enter/Space", options: [] }),
  c({ name: "MergeAllEdges", aliases: [], category: "Edit", summary: "Collapse all short mesh edges (Rhino 6)", prompt: "MergeAllEdges options - Tolerance or press Enter/Space (select meshes)", options: [opt("Tolerance", "number", "0.25")] }),
  c({ name: "MergeEdge", aliases: [], category: "Edit", summary: "Collapse the shortest mesh edge (Rhino 6)", prompt: "MergeEdge - select a mesh, press Enter/Space", options: [] }),
  c({ name: "MeshEllipsoid", aliases: [], category: "Solid", summary: "Create an ellipsoid mesh (Rhino 6)", prompt: "MeshEllipsoid options - Center/RadiusX/RadiusY/RadiusZ or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("RadiusX", "number", "5"), opt("RadiusY", "number", "5"), opt("RadiusZ", "number", "5")] }),
  c({ name: "MeshFromLines", aliases: [], category: "Solid", summary: "Build ribbon meshes from line curves (Rhino 6)", prompt: "MeshFromLines options - Width or press Enter/Space (select curves)", options: [opt("Width", "number", "0.6")] }),
  c({ name: "MeshPatch", aliases: [], category: "Solid", summary: "Create a bulged patch mesh (Rhino 6)", prompt: "MeshPatch options - Width/Height/Bulge/Center or press Enter/Space", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Bulge", "number", "2"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "MeshPolyline", aliases: [], category: "Solid", summary: "Create a ribbon mesh through points (Rhino 6)", prompt: "MeshPolyline options - Width or press Enter/Space (points or select a curve)", options: [opt("Width", "number", "0.6")] }),
  c({ name: "MeshSplit", aliases: [], category: "Edit", summary: "MeshSplit unavailable: reliable clipping is not implemented", prompt: "MeshSplit unavailable. Model unchanged.", options: [] }),
  c({ name: "MeshTruncatedCone", aliases: [], category: "Solid", summary: "Create a truncated cone (frustum) mesh (Rhino 6)", prompt: "MeshTruncatedCone options - Center/Radius1/Radius2/Height or press Enter/Space", options: [opt("Center", "vec3", "0,0,0"), opt("Radius1", "number", "4"), opt("Radius2", "number", "2"), opt("Height", "number", "8")] }),
  c({ name: "MoveExtractedIsocurve", aliases: [], category: "Curve", summary: "Extract an isocurve and move it (Rhino 6)", prompt: "MoveExtractedIsocurve options - U/Distance or press Enter/Space (select a mesh)", options: [opt("U", "number", "0.5"), opt("Distance", "number", "2")] }),
  c({ name: "NoEcho", aliases: [], category: "Edit", summary: "Suppress command echo (Rhino 6)", prompt: "NoEcho - press Enter/Space", options: [] }),
  c({ name: "OffsetCrvOnSrf", aliases: [], category: "Curve", summary: "Offset a curve along a surface normal (Rhino 6)", prompt: "OffsetCrvOnSrf options - Distance or press Enter/Space (select curve + mesh)", options: [opt("Distance", "number", "1")] }),
  c({ name: "OffsetMultiple", aliases: [], category: "Transform", summary: "Offset multiple copies along normals (Rhino 6)", prompt: "OffsetMultiple options - Distance/Count or press Enter/Space (select objects)", options: [opt("Distance", "number", "1"), opt("Count", "number", "3")] }),
  c({ name: "OffsetNormal", aliases: [], category: "Transform", summary: "Offset objects along their normals (Rhino 6)", prompt: "OffsetNormal options - Distance or press Enter/Space (select objects)", options: [opt("Distance", "number", "1")] }),
  c({ name: "Output", aliases: [], category: "File", summary: "Print text to the command output (Rhino 6)", prompt: "Output options - Text or press Enter/Space", options: [opt("Text", "string", "")] }),
  c({ name: "Pause", aliases: [], category: "Edit", summary: "Pause/resume command execution (Rhino 6)", prompt: "Pause - press Enter/Space to toggle", options: [] }),
  c({ name: "PlanarDifference", aliases: [], category: "Boolean", summary: "PlanarDifference unavailable: reliable clipping is not implemented", prompt: "PlanarDifference unavailable. Model unchanged.", options: [] }),
  c({ name: "PlanarIntersection", aliases: [], category: "Boolean", summary: "PlanarIntersection unavailable: reliable clipping is not implemented", prompt: "PlanarIntersection unavailable. Model unchanged.", options: [] }),
  c({ name: "PlanarUnion", aliases: [], category: "Boolean", summary: "PlanarUnion unavailable: reliable clipping is not implemented", prompt: "PlanarUnion unavailable. Model unchanged.", options: [] }),
  c({ name: "PlaneThroughPt", aliases: [], category: "CPlane", summary: "Create a plane through selected points (Rhino 6)", prompt: "PlaneThroughPt options - Width/Height/Point or press Enter/Space (select points/curve/mesh)", options: [opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Plugin", aliases: [], category: "File", summary: "Open the TOMO3D Plug-in Manager", prompt: "Plugin - press Enter/Space", options: [] }),
  c({ name: "PointCloudSection", aliases: [], category: "Analysis", summary: "Section a point cloud at a plane (Rhino 6)", prompt: "PointCloudSection options - Z/Tolerance or press Enter/Space (select point curves)", options: [opt("Z", "number", "0"), opt("Tolerance", "number", "1")] }),
  c({ name: "PolygonCount", aliases: [], category: "Analysis", summary: "Count vertices/triangles/edges (Rhino 6)", prompt: "PolygonCount - press Enter/Space (selection or whole document)", options: [] }),
  c({ name: "PolylineOnMesh", aliases: [], category: "Curve", summary: "Drape a polyline onto a mesh (Rhino 6)", prompt: "PolylineOnMesh - select a mesh (and optional curve), press Enter/Space", options: [] }),
  c({ name: "PropertiesPage", aliases: [], category: "View", summary: "Open the properties panel (Rhino 6)", prompt: "PropertiesPage - press Enter/Space", options: [] }),
  c({ name: "Purge", aliases: [], category: "File", summary: "Purge unused document data (Rhino 6)", prompt: "Purge - press Enter/Space", options: [] }),
  c({ name: "QuadrangulateMesh", aliases: [], category: "Edit", summary: "Smooth a mesh toward quad flow (Rhino 6)", prompt: "QuadrangulateMesh options - Iterations or press Enter/Space (select a mesh)", options: [opt("Iterations", "number", "1")] }),
  c({ name: "Radius", aliases: [], category: "Analysis", summary: "Measure curve/mesh radius (Rhino 6)", prompt: "Radius - select a curve or mesh, press Enter/Space", options: [] }),
  c({ name: "ReadCommandFile", aliases: [], category: "File", summary: "Execute commands from a command file (Rhino 6)", prompt: "ReadCommandFile - commands separated by ';', press Enter/Space", options: [] }),
  c({ name: "RebuildCrvNonUniform", aliases: [], category: "Curve", summary: "Rebuild a curve with non-uniform spacing (Rhino 6)", prompt: "RebuildCrvNonUniform options - Count/Bias or press Enter/Space (select a curve)", options: [opt("Count", "number", "16"), opt("Bias", "number", "1.8")] }),
  c({ name: "RebuildEdges", aliases: [], category: "Edit", summary: "Rebuild mesh edge lists (Rhino 6)", prompt: "RebuildEdges - select meshes, press Enter/Space", options: [] }),
  c({ name: "RebuildMesh", aliases: [], category: "Edit", summary: "Rebuild a mesh by smoothing (Rhino 6)", prompt: "RebuildMesh options - Iterations or press Enter/Space (select a mesh)", options: [opt("Iterations", "number", "2")] }),
  c({ name: "RebuildMeshNormals", aliases: [], category: "Edit", summary: "Recompute mesh vertex normals (Rhino 6)", prompt: "RebuildMeshNormals - select meshes, press Enter/Space", options: [] }),
  c({ name: "RebuildUV", aliases: [], category: "Render", summary: "Rebuild a mesh UV channel (Rhino 6)", prompt: "RebuildUV - select a mesh, press Enter/Space", options: [] }),
  c({ name: "RedoMultiple", aliases: [], category: "Edit", summary: "Redo multiple steps (Rhino 6)", prompt: "RedoMultiple options - Count or press Enter/Space", options: [opt("Count", "number", "1")] }),
  c({ name: "ReducePointCloud", aliases: [], category: "Analysis", summary: "Decimate a point cloud (Rhino 6)", prompt: "ReducePointCloud options - Ratio or press Enter/Space", options: [opt("Ratio", "number", "0.5")] }),
  c({ name: "RefitTrim", aliases: [], category: "Solid", summary: "Refit a trimmed surface boundary (Rhino 6)", prompt: "RefitTrim options - Iterations or press Enter/Space (select a surface)", options: [opt("Iterations", "number", "2")] }),
  c({ name: "RefreshAllTextures", aliases: [], category: "Render", summary: "Refresh all textures (Rhino 6)", prompt: "RefreshAllTextures - press Enter/Space", options: [] }),
  c({ name: "RemoveAllNakedMicroEdges", aliases: [], category: "Edit", summary: "Delete degenerate micro-edge triangles (Rhino 6)", prompt: "RemoveAllNakedMicroEdges options - MinLength or press Enter/Space (select a mesh)", options: [opt("MinLength", "number", "0.01")] }),
  c({ name: "RemoveControlPoint", aliases: [], category: "Curve", summary: "Remove the control point nearest the cursor (Rhino 6)", prompt: "RemoveControlPoint options - Index or press Enter/Space (cursor, select a curve)", options: [opt("Index", "number", "-1")] }),
  c({ name: "RemoveGuide", aliases: [], category: "Edit", summary: "Remove guide curves (Rhino 6)", prompt: "RemoveGuide - press Enter/Space", options: [] }),
  c({ name: "RemoveMappingChannel", aliases: [], category: "Render", summary: "Remove a UV mapping channel (Rhino 6)", prompt: "RemoveMappingChannel - select a mesh, press Enter/Space", options: [] }),
  c({ name: "RemoveMultiKnot", aliases: [], category: "Curve", summary: "Remove duplicate curve points/multi-knots (Rhino 6)", prompt: "RemoveMultiKnot - select a curve, press Enter/Space", options: [] }),
  c({ name: "RemovePerFaceColors", aliases: [], category: "Render", summary: "Remove per-face vertex colors (Rhino 6)", prompt: "RemovePerFaceColors - select meshes, press Enter/Space", options: [] }),
  c({ name: "Repeat", aliases: [], category: "Edit", summary: "Repeat the previous command (Rhino 6)", prompt: "Repeat - press Enter/Space", options: [] }),
  c({ name: "ReplaceBlock", aliases: [], category: "Block", summary: "Replace block instances with another block (Rhino 6)", prompt: "ReplaceBlock options - Block or press Enter/Space (select instances)", options: [opt("Block", "string", "Block1")] }),
  c({ name: "ReplaceEdge", aliases: [], category: "Edit", summary: "Replace the edge nearest the cursor (Rhino 6)", prompt: "ReplaceEdge options - Point or press Enter/Space (cursor, select a mesh)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Rescue3dmFile", aliases: [], category: "File", summary: "Rescue/recover a 3dm file manifest (Rhino 6)", prompt: "Rescue3dmFile options - File or press Enter/Space", options: [opt("File", "string", "rescue.3dm")] }),
  c({ name: "Reset", aliases: [], category: "Edit", summary: "Reset session settings to defaults (Rhino 6)", prompt: "Reset - press Enter/Space", options: [] }),
  c({ name: "Restore", aliases: [], category: "File", summary: "Restore a document from backup (Rhino 6)", prompt: "Restore options - File or press Enter/Space", options: [opt("File", "string", "backup.3dm")] }),
  c({ name: "Revert", aliases: [], category: "File", summary: "Revert to the last saved state (Rhino 6)", prompt: "Revert - press Enter/Space", options: [] }),
  c({ name: "Save", aliases: ["SaveProject"], category: "File", summary: "Save the current TOMO3D project", prompt: "Save the project (.tomo3d.json)", options: [] }),
  c({ name: "SaveACopy", aliases: [], category: "File", summary: "Save a copy of the document (Rhino 6)", prompt: "SaveACopy options - File or press Enter/Space", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveAs", aliases: [], category: "File", summary: "Save the document under a new name (Rhino 6)", prompt: "SaveAs options - File or press Enter/Space", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveAsTemplate", aliases: [], category: "File", summary: "Save the document as a template (Rhino 6)", prompt: "SaveAsTemplate options - File or press Enter/Space", options: [opt("File", "string", "untitled.3dmt")] }),
  c({ name: "SaveSmall", aliases: [], category: "File", summary: "Save a small (header-only) copy (Rhino 6)", prompt: "SaveSmall options - File or press Enter/Space", options: [opt("File", "string", "untitled.3dm")] }),
  c({ name: "SaveWindowLayout", aliases: [], category: "View", summary: "Save the window layout by name (Rhino 6)", prompt: "SaveWindowLayout options - Name or press Enter/Space", options: [opt("Name", "string", "Default")] }),
  c({ name: "ScriptEditor", aliases: [], category: "File", summary: "Open the script editor (Rhino 6)", prompt: "ScriptEditor - press Enter/Space", options: [] }),
  c({ name: "SetDimensionLayer", aliases: [], category: "Drafting", summary: "Set the layer for dimensions (Rhino 6)", prompt: "SetDimensionLayer options - Layer or press Enter/Space", options: [opt("Layer", "string", "Dimensions")] }),
  c({ name: "SetGroupName", aliases: [], category: "Group", summary: "Name the selection's group (Rhino 6)", prompt: "SetGroupName options - Name or press Enter/Space (select objects)", options: [opt("Name", "string", "Group1")] }),
  c({ name: "SetLayerToObject", aliases: [], category: "Edit", summary: "Move objects to the first object's layer (Rhino 6)", prompt: "SetLayerToObject - select objects, press Enter/Space", options: [] }),
  c({ name: "SetPerFaceColorByFacePack", aliases: [], category: "Render", summary: "Color faces from a color pack (Rhino 6)", prompt: "SetPerFaceColorByFacePack options - Pack or press Enter/Space (select meshes)", options: [opt("Pack", "string", "Accent")] }),
  c({ name: "SetRedrawOff", aliases: [], category: "View", summary: "Turn viewport redraw off (Rhino 6)", prompt: "SetRedrawOff - press Enter/Space", options: [] }),
  c({ name: "SetRedrawOn", aliases: [], category: "View", summary: "Turn viewport redraw on (Rhino 6)", prompt: "SetRedrawOn - press Enter/Space", options: [] }),
  c({ name: "SetSurfaceTangent", aliases: [], category: "Solid", summary: "Set a surface tangent direction (Rhino 6)", prompt: "SetSurfaceTangent options - Tangent or press Enter/Space (select a surface)", options: [opt("Tangent", "vec3", "0,0,1")] }),
  c({ name: "SetWorkingFolder", aliases: [], category: "File", summary: "Set the working folder (Rhino 6)", prompt: "SetWorkingFolder options - Folder or press Enter/Space", options: [opt("Folder", "string", "")] }),
  c({ name: "ShortPath", aliases: [], category: "File", summary: "Show a shortened path (Rhino 6)", prompt: "ShortPath options - Path/MaxLength or press Enter/Space", options: [opt("Path", "string", ""), opt("MaxLength", "number", "42")] }),
  c({ name: "ShowEdgesOff", aliases: [], category: "Display", summary: "Hide mesh edge display (Rhino 6)", prompt: "ShowEdgesOff - press Enter/Space", options: [] }),
  c({ name: "ShowPanel", aliases: [], category: "View", summary: "Show a named panel (Rhino 6)", prompt: "ShowPanel options - Panel or press Enter/Space", options: [opt("Panel", "string", "Properties")] }),
  c({ name: "ShowPt", aliases: [], category: "Display", summary: "Show control points (Rhino 6)", prompt: "ShowPt - press Enter/Space (select objects)", options: [] }),
  c({ name: "ShowSelectedInViewport", aliases: [], category: "Visibility", summary: "Unhide and zoom to the selection (Rhino 6)", prompt: "ShowSelectedInViewport - select objects, press Enter/Space", options: [] }),
  c({ name: "ShrinkTrimmedSrfToEdge", aliases: [], category: "Solid", summary: "Shrink a trimmed surface to its edges (Rhino 6)", prompt: "ShrinkTrimmedSrfToEdge - select a surface, press Enter/Space", options: [] }),
  c({ name: "Smash", aliases: [], category: "Edit", summary: "Smash meshes flat (Rhino 6)", prompt: "Smash options - Factor or press Enter/Space (select meshes)", options: [opt("Factor", "number", "0.25")] }),
  c({ name: "SolidPtOn", aliases: [], category: "Display", summary: "Turn solid control points on (Rhino 6)", prompt: "SolidPtOn - press Enter/Space (select objects)", options: [] }),
  c({ name: "SplitEdge", aliases: [], category: "Edit", summary: "Split the edge nearest the cursor (Rhino 6)", prompt: "SplitEdge - press Enter/Space (cursor, select a mesh)", options: [] }),
  c({ name: "SplitMeshEdge", aliases: [], category: "Edit", summary: "Split the mesh edge nearest the cursor (Rhino 6)", prompt: "SplitMeshEdge - press Enter/Space (cursor, select a mesh)", options: [] }),
  c({ name: "SplitRefitSurface", aliases: [], category: "Solid", summary: "Split and refit a surface (Rhino 6)", prompt: "SplitRefitSurface - select a surface, press Enter/Space", options: [] }),
  c({ name: "Splop", aliases: [], category: "Edit", summary: "Splat meshes downward (Rhino 6)", prompt: "Splop - select meshes, press Enter/Space", options: [] }),
  c({ name: "Squish", aliases: [], category: "Edit", summary: "Squish meshes flat (recoverable) (Rhino 6)", prompt: "Squish options - Factor or press Enter/Space (select meshes)", options: [opt("Factor", "number", "0.5")] }),
  c({ name: "SquishBack", aliases: [], category: "Edit", summary: "Restore squished meshes (Rhino 6)", prompt: "SquishBack - select squished meshes, press Enter/Space", options: [] }),
  c({ name: "SrfSeam", aliases: [], category: "Solid", summary: "Mark/edit a surface seam edge (Rhino 6)", prompt: "SrfSeam options - Edge/Side or press Enter/Space (select a surface)", options: [opt("Edge", "string", "U0")] }),
  c({ name: "SubCrv", aliases: [], category: "Curve", summary: "Extract a sub-curve by parameter range (Rhino 6)", prompt: "SubCrv options - U1/U2/Count or press Enter/Space (select a curve)", options: [opt("U1", "number", "0.25"), opt("U2", "number", "0.75"), opt("Count", "number", "12")] }),
  c({ name: "SwapMeshEdge", aliases: [], category: "Edit", summary: "Swap a mesh edge diagonal (Rhino 6)", prompt: "SwapMeshEdge - press Enter/Space (cursor, select a mesh)", options: [] }),
  c({ name: "Symmetry", aliases: [], category: "Transform", summary: "Create mirrored symmetry copies (Rhino 6)", prompt: "Symmetry options - Axis/Plane or press Enter/Space (select meshes)", options: [opt("Axis", "string", "x"), opt("Plane", "number", "0")] }),
  c({ name: "SynchronizeRenderColors", aliases: [], category: "Render", summary: "Synchronize render/material colors (Rhino 6)", prompt: "SynchronizeRenderColors - press Enter/Space", options: [] }),
  c({ name: "SystemInfo", aliases: [], category: "File", summary: "Print system/document information (Rhino 6)", prompt: "SystemInfo - press Enter/Space", options: [] }),
  c({ name: "TextObject", aliases: [], category: "Drafting", summary: "Create text as letter geometry (Rhino 6)", prompt: "TextObject options - Text/Height/Point or press Enter/Space", options: [opt("Text", "string", "RHINO"), opt("Height", "number", "4"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Toolbar", aliases: [], category: "View", summary: "Toggle/open the toolbar (Rhino 6)", prompt: "Toolbar - press Enter/Space to toggle", options: [] }),
  c({ name: "TriangulateMesh", aliases: [], category: "Edit", summary: "Triangulate mesh faces (Rhino 6)", prompt: "TriangulateMesh - select meshes, press Enter/Space", options: [] }),
  c({ name: "TriangulateNonPlanarQuads", aliases: [], category: "Edit", summary: "Triangulate non-planar quads by shorter diagonal (Rhino 6)", prompt: "TriangulateNonPlanarQuads - select meshes, press Enter/Space", options: [] }),
  c({ name: "TweenSurfaces", aliases: [], category: "Solid", summary: "Create a tween surface between two surfaces (Rhino 6)", prompt: "TweenSurfaces options - Factor/T or press Enter/Space (select two surfaces)", options: [opt("Factor", "number", "0.5")] }),
  c({ name: "UndoMultiple", aliases: [], category: "Edit", summary: "Undo multiple steps (Rhino 6)", prompt: "UndoMultiple options - Count or press Enter/Space", options: [opt("Count", "number", "1")] }),
  c({ name: "UndoSelected", aliases: [], category: "Edit", summary: "Undo the last selection operation (Rhino 6)", prompt: "UndoSelected - press Enter/Space", options: [] }),
  c({ name: "UngroupAll", aliases: [], category: "Group", summary: "Dissolve all groups (Rhino 6)", prompt: "UngroupAll - press Enter/Space", options: [] }),
  c({ name: "UnisolateLock", aliases: [], category: "Visibility", summary: "Release locks from isolation (Rhino 6)", prompt: "UnisolateLock - press Enter/Space", options: [] }),
  c({ name: "UnpackTextures", aliases: [], category: "Render", summary: "Unpack embedded textures (Rhino 6)", prompt: "UnpackTextures - press Enter/Space", options: [] }),
  c({ name: "UntrimAll", aliases: [], category: "Solid", summary: "Remove all surface trims (Rhino 6)", prompt: "UntrimAll - select a surface, press Enter/Space", options: [] }),
  c({ name: "Unwrap", aliases: [], category: "Render", summary: "Unwrap UVs onto the dominant plane (Rhino 6)", prompt: "Unwrap - select a mesh, press Enter/Space", options: [] }),
  c({ name: "Update", aliases: [], category: "File", summary: "Update the document (Rhino 6)", prompt: "Update - press Enter/Space", options: [] }),
  c({ name: "UVEditor", aliases: [], category: "Render", summary: "Open the UV editor panel (Rhino 6)", prompt: "UVEditor - press Enter/Space", options: [] }),
  c({ name: "VariableBlendSrf", aliases: [], category: "Solid", summary: "Variable blend surface (distance varies) (Rhino 6)", prompt: "VariableBlendSrf options - Distance/Variation or press Enter/Space (select a surface)", options: [opt("Distance", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableChamferSrf", aliases: [], category: "Solid", summary: "Variable chamfer surface (Rhino 6)", prompt: "VariableChamferSrf options - Distance/Variation or press Enter/Space (select a surface)", options: [opt("Distance", "number", "0.6"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableFilletSrf", aliases: [], category: "Solid", summary: "Variable fillet surface (Rhino 6)", prompt: "VariableFilletSrf options - Radius/Variation or press Enter/Space (select a surface)", options: [opt("Radius", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VariableOffsetSrf", aliases: [], category: "Solid", summary: "Variable offset surface (Rhino 6)", prompt: "VariableOffsetSrf options - Distance/Variation or press Enter/Space (select a surface)", options: [opt("Distance", "number", "1"), opt("Variation", "number", "0.6")] }),
  c({ name: "VolumeMoments", aliases: [], category: "Analysis", summary: "Compute volume and centroid moments (Rhino 6)", prompt: "VolumeMoments - select meshes, press Enter/Space", options: [] }),
  c({ name: "WindowLayout", aliases: [], category: "View", summary: "Apply a saved window layout (Rhino 6)", prompt: "WindowLayout options - Name or press Enter/Space", options: [opt("Name", "string", "Default")] }),
  c({ name: "Worksession", aliases: [], category: "File", summary: "Attach a worksession file (Rhino 6)", prompt: "Worksession options - File or press Enter/Space", options: [opt("File", "string", "worksession.3dw")] }),
  // ---- Wave R9-2B: 83 remaining Rhino 9.0 commands (gapFillR92.ts) ----
  c({ name: "AddGuide", aliases: [], category: "Curve", summary: "Add a construction guide line (Rhino 9)", prompt: "AddGuide options - From/To or press Enter/Space (uses cursor or selected line)", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "Advanced", aliases: [], category: "File", summary: "Open advanced Rhino options (Rhino 9)", prompt: "Advanced - press Enter/Space to open advanced options", options: [] }),
  c({ name: "AlignClippingDrawings", aliases: [], category: "Drafting", summary: "Align clipping drawings in a row along X (Rhino 9)", prompt: "AlignClippingDrawings options - X/Spacing or press Enter/Space", options: [opt("X", "number", "0"), opt("Spacing", "number", "5")] }),
  c({ name: "ArrayCrv", aliases: ["arr"], category: "Transform", summary: "Array copies of objects along a curve (Rhino 9)", prompt: "ArrayCrv options - Count or press Enter/Space (select path curve last)", options: [opt("Count", "number", "4")] }),
  c({ name: "Attach", aliases: [], category: "File", summary: "Attach a reference file to selected objects (Rhino 9)", prompt: "Attach options - File or press Enter/Space", options: [opt("File", "string", "reference.3dm")] }),
  c({ name: "Audit3dmFile", aliases: [], category: "Analysis", summary: "Audit the document for degenerate/zero-normal faces (Rhino 9)", prompt: "Audit3dmFile options - Download or press Enter/Space", options: [opt("Download", "bool", "false")] }),
  c({ name: "BlockContent", aliases: [], category: "Block", summary: "Show block definitions and their content (Rhino 9)", prompt: "BlockContent - press Enter/Space", options: [] }),
  c({ name: "CameraTarget", aliases: [], category: "View", summary: "Set the camera orbit target to a point (Rhino 9)", prompt: "CameraTarget options - Point or press Enter/Space (selected centroid or cursor)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ClearUndoSelection", aliases: [], category: "Edit", summary: "Clear the selection undo/redo history (Rhino 9)", prompt: "ClearUndoSelection - press Enter/Space", options: [] }),
  c({ name: "CopyToClipboardAt", aliases: [], category: "Edit", summary: "Copy selected objects to the clipboard at a base point (Rhino 9)", prompt: "CopyToClipboardAt options - Point or press Enter/Space (select objects)", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CreaseSubDEdge", aliases: ["SubDCrease"], category: "SubD", summary: "Preview a constant soft crease weight on interior SubD edges", prompt: "Select interior edges, Enter, then set 0–100% and apply", options: [opt("Weight","number","","Constant weight (%)")] }),
  c({ name: "CreateClippingDrawingTemplate", aliases: [], category: "Drafting", summary: "Create a clipping-drawing sheet template (Rhino 9)", prompt: "CreateClippingDrawingTemplate options - Width/Height/Name or press Enter/Space", options: [opt("Width", "number", "30"), opt("Height", "number", "21"), opt("Name", "string", "ClippingDrawingTemplate"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "CutAt", aliases: [], category: "Edit", summary: "Cut objects at an axis plane, keeping one side (Rhino 9)", prompt: "CutAt options - Axis/Position/Keep or press Enter/Space (select objects)", options: [opt("Axis", "string", "Z"), opt("Position", "number", "0"), opt("Keep", "string", "Below")] }),
  c({ name: "DigCalibrate", aliases: [], category: "Curve", summary: "Record a digitizer calibration point (Rhino 9)", prompt: "DigCalibrate options - Point/KnownLength or press Enter/Space", options: [opt("Point", "vec3", "0,0,0"), opt("KnownLength", "number", "100")] }),
  c({ name: "DigClick", aliases: [], category: "Curve", summary: "Record one digitizer point at the cursor (Rhino 9)", prompt: "DigClick options - Point or press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "DigDisconnect", aliases: [], category: "Edit", summary: "Disconnect the digitizer, keeping recorded points (Rhino 9)", prompt: "DigDisconnect - press Enter/Space", options: [] }),
  c({ name: "Digitize", aliases: [], category: "Curve", summary: "Start a digitizer session (Rhino 9)", prompt: "Digitize - press Enter/Space to start recording points", options: [] }),
  c({ name: "DigLine", aliases: [], category: "Curve", summary: "Create a line through the last two digitized points (Rhino 9)", prompt: "DigLine options - From/To or press Enter/Space", options: [opt("From", "vec3", "0,0,0"), opt("To", "vec3", "10,0,0")] }),
  c({ name: "DigPause", aliases: [], category: "Edit", summary: "Pause/resume digitizer recording (Rhino 9)", prompt: "DigPause - press Enter/Space to toggle pause", options: [] }),
  c({ name: "DigScale", aliases: [], category: "Curve", summary: "Set the digitizer scale factor (Rhino 9)", prompt: "DigScale options - Scale/KnownLength or press Enter/Space", options: [opt("Scale", "number", "1"), opt("KnownLength", "number", "100")] }),
  c({ name: "DigSection", aliases: [], category: "Curve", summary: "Section curve at a plane from mesh or digitized points (Rhino 9)", prompt: "DigSection options - Axis/Position or press Enter/Space (select a mesh)", options: [opt("Axis", "string", "Z"), opt("Position", "number", "0")] }),
  c({ name: "DigSketch", aliases: [], category: "Curve", summary: "Build a sketch curve from digitized points (Rhino 9)", prompt: "DigSketch options - Closed or press Enter/Space", options: [opt("Closed", "bool", "false")] }),
  c({ name: "DimUserText", aliases: [], category: "Drafting", summary: "Place dimension user text at the cursor (Rhino 9)", prompt: "DimUserText options - Text/Height/Point or press Enter/Space", options: [opt("Text", "string", "USER"), opt("Height", "number", "2.5"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "EditClippingDrawings", aliases: [], category: "Drafting", summary: "Edit clipping drawings in the layout (Rhino 9)", prompt: "EditClippingDrawings - press Enter/Space", options: [] }),
  c({ name: "ExpandSubDEdges", aliases: [], category: "SubD", summary: "Expand a SubD edge selection to its face loop (Rhino 9)", prompt: "ExpandSubDEdges - select a SubD object, press Enter/Space", options: [] }),
  c({ name: "ExportBlockAttributes", aliases: [], category: "Block", summary: "Export block attributes as CSV (Rhino 9)", prompt: "ExportBlockAttributes options - File or press Enter/Space", options: [opt("File", "string", "block-attributes.csv")] }),
  c({ name: "ExportLayout", aliases: [], category: "Drafting", summary: "Export the current layout sheet (Rhino 9)", prompt: "ExportLayout options - File or press Enter/Space", options: [opt("File", "string", "layout-export.json")] }),
  c({ name: "Fill", aliases: [], category: "Solid", summary: "Fill an explicitly selected SubD boundary loop", prompt: "Fill — select one closed naked loop; Mode=SingleFace, Triangulated or TriangleFan", options: [opt("Mode", "string", "SingleFace")] }),
  c({ name: "GeometricTolerance", aliases: [], category: "Drafting", summary: "Draw a GD&T feature-control frame (Rhino 9)", prompt: "GeometricTolerance options - Symbol/Tolerance/Datum/Point or press Enter/Space", options: [opt("Symbol", "string", "⌵"), opt("Tolerance", "string", "0.10"), opt("Datum", "string", "A"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "GH2", aliases: [], category: "Blueprint", summary: "Open the Grasshopper 2 panel (Rhino 9)", prompt: "GH2 - press Enter/Space to open Grasshopper options", options: [] }),
  c({ name: "HatchPattern", aliases: [], category: "Drafting", summary: "Hatch a closed boundary curve (Rhino 9)", prompt: "HatchPattern options - Pattern/Spacing/Angle or press Enter/Space (select a closed curve)", options: [opt("Pattern", "string", "ANSI31"), opt("Spacing", "number", "2"), opt("Angle", "number", "45"), opt("Cross", "bool", "false")] }),
  c({ name: "HideInViewports", aliases: [], category: "Visibility", summary: "Hide selected objects in a viewport (Rhino 9)", prompt: "HideInViewports options - Viewport or press Enter/Space (select objects)", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "ImportGuides", aliases: [], category: "File", summary: "Import guide lines from a file (Rhino 9)", prompt: "ImportGuides options - File or press Enter/Space", options: [opt("File", "string", "guides.txt")] }),
  c({ name: "InterpcrvOnSrf", aliases: [], category: "Curve", summary: "Interpolate a curve on a surface (Rhino 9)", prompt: "InterpcrvOnSrf - select surface + curve, press Enter/Space", options: [] }),
  c({ name: "IsolateInViewports", aliases: [], category: "Visibility", summary: "Isolate selected objects in a viewport (Rhino 9)", prompt: "IsolateInViewports options - Viewport or press Enter/Space (select objects)", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "Layerbook", aliases: [], category: "Display", summary: "List every layer with its object counts (Rhino 9)", prompt: "Layerbook - press Enter/Space", options: [] }),
  c({ name: "Layouts", aliases: [], category: "View", summary: "Open the layout sheets (Rhino 9)", prompt: "Layouts - press Enter/Space to open layouts", options: [] }),
  c({ name: "Markup", aliases: [], category: "Drafting", summary: "Place a markup leader note (Rhino 9)", prompt: "Markup options - Text/Point or press Enter/Space", options: [opt("Text", "string", "Markup"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Next", aliases: [], category: "Select", summary: "Step the selection to the next object (Rhino 9)", prompt: "Next - press Enter/Space", options: [] }),
  c({ name: "NextDetail", aliases: [], category: "View", summary: "Activate the next layout detail (Rhino 9)", prompt: "NextDetail - press Enter/Space", options: [] }),
  c({ name: "OptionsExport", aliases: [], category: "File", summary: "Export Rhino options to a JSON file (Rhino 9)", prompt: "OptionsExport options - File or press Enter/Space", options: [opt("File", "string", "tomo3d-options.json")] }),
  c({ name: "OptionsImport", aliases: [], category: "File", summary: "Import Rhino options from a file (Rhino 9)", prompt: "OptionsImport options - File or press Enter/Space", options: [opt("File", "string", "tomo3d-options.json")] }),
  c({ name: "OptionsMigrate", aliases: [], category: "File", summary: "Migrate older Rhino options to the Rhino 9 profile (Rhino 9)", prompt: "OptionsMigrate options - From or press Enter/Space", options: [opt("From", "string", "Rhino8")] }),
  c({ name: "Overlap", aliases: [], category: "Analysis", summary: "Find meshes whose bounding boxes overlap (Rhino 9)", prompt: "Overlap - select meshes (or all), press Enter/Space", options: [] }),
  c({ name: "PackSubDFaces", aliases: [], category: "SubD", summary: "Pack SubD faces toward their centroids (Rhino 9)", prompt: "PackSubDFaces options - Ratio or press Enter/Space (select a SubD object)", options: [opt("Ratio", "number", "0.25")] }),
  c({ name: "PasteAsBlock", aliases: [], category: "Block", summary: "Paste the clipboard as a block instance (Rhino 9)", prompt: "PasteAsBlock options - Name/Point or press Enter/Space", options: [opt("Name", "string", "Block1"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "PasteAt", aliases: [], category: "Edit", summary: "Paste the clipboard at a point (Rhino 9)", prompt: "PasteAt options - Point or press Enter/Space", options: [opt("Point", "vec3", "0,0,0")] }),
  c({ name: "Patch", aliases: [], category: "Solid", summary: "Create a patch surface from boundary curves (Rhino 9)", prompt: "Patch options - Height or press Enter/Space (select 1+ boundary curves)", options: [opt("Height", "number", "2")] }),
  c({ name: "PrevDetail", aliases: [], category: "View", summary: "Activate the previous layout detail (Rhino 9)", prompt: "PrevDetail - press Enter/Space", options: [] }),
  c({ name: "Previous", aliases: [], category: "Select", summary: "Step the selection to the previous object (Rhino 9)", prompt: "Previous - press Enter/Space", options: [] }),
  c({ name: "PurgeOrphanDrawings", aliases: [], category: "Drafting", summary: "Purge orphan clipping-drawing curves (Rhino 9)", prompt: "PurgeOrphanDrawings - press Enter/Space", options: [] }),
  c({ name: "Radiate", aliases: [], category: "Curve", summary: "Radiate lines from a point through selected geometry (Rhino 9)", prompt: "Radiate options - Point/Distance or press Enter/Space (select curves)", options: [opt("Point", "vec3", "0,0,0"), opt("Distance", "number", "5")] }),
  c({ name: "RadiateFind", aliases: [], category: "Select", summary: "Find/select lines radiating through a point (Rhino 9)", prompt: "RadiateFind options - Point/Tolerance or press Enter/Space", options: [opt("Point", "vec3", "0,0,0"), opt("Tolerance", "number", "1")] }),
  c({ name: "RedoSelection", aliases: [], category: "Edit", summary: "Redo the last undone selection change (Rhino 9)", prompt: "RedoSelection - press Enter/Space", options: [] }),
  c({ name: "RemoveSymmetry", aliases: [], category: "SubD", summary: "Remove symmetry from selected SubD objects (Rhino 9)", prompt: "RemoveSymmetry - select a SubD object, press Enter/Space", options: [] }),
  c({ name: "RepairSubD", aliases: [], category: "SubD", summary: "Repair degenerate SubD faces/vertices (Rhino 9)", prompt: "RepairSubD - select a SubD object, press Enter/Space", options: [] }),
  c({ name: "RotateCamera", aliases: [], category: "View", summary: "Rotate the camera by an angle (Rhino 9)", prompt: "RotateCamera options - Angle or press Enter/Space", options: [opt("Angle", "number", "45")] }),
  c({ name: "ScaleEach", aliases: [], category: "Transform", summary: "Scale each selected object about its own centroid (Rhino 9)", prompt: "ScaleEach options - Factor or press Enter/Space (select objects)", options: [opt("Factor", "number", "1.5")] }),
  c({ name: "SelectionFilterEdges", aliases: [], category: "Select", summary: "Restrict mouse picking to edges (Rhino 9)", prompt: "SelectionFilterEdges - press Enter/Space", options: [] }),
  c({ name: "SelectionFilterFaces", aliases: [], category: "Select", summary: "Restrict mouse picking to faces (Rhino 9)", prompt: "SelectionFilterFaces - press Enter/Space", options: [] }),
  c({ name: "SelectionFilterNone", aliases: [], category: "Select", summary: "Clear the sub-object selection filter (Rhino 9)", prompt: "SelectionFilterNone - press Enter/Space", options: [] }),
  c({ name: "SelectionFilterVertices", aliases: [], category: "Select", summary: "Restrict mouse picking to vertices (Rhino 9)", prompt: "SelectionFilterVertices - press Enter/Space", options: [] }),
  c({ name: "SelFacesToBoundary", aliases: [], category: "Select", summary: "Add SubD face regions bounded by selected faces and borders", prompt: "SelFacesToBoundary - preselect boundary faces, pick inside regions, Enter accepts", options: [] }),
  c({ name: "SelOrphanDrawings", aliases: [], category: "Select", summary: "Select orphan clipping-drawing curves (Rhino 9)", prompt: "SelOrphanDrawings - press Enter/Space", options: [] }),
  c({ name: "SelSubDCrv", aliases: [], category: "Select", summary: "Select curves lying on SubD cages (Rhino 9)", prompt: "SelSubDCrv options - Tolerance or press Enter/Space (select a SubD object)", options: [opt("Tolerance", "number", "1.5")] }),
  c({ name: "SelSubDEdges", aliases: [], category: "Select", summary: "Select authored SubD edges by type", prompt: "Select SubDs, then choose edge types (Yes/No)", options: ["Smooth","Weighted","Crease","Boundary"].map(k=>opt(k,"bool","No")) }),
  c({ name: "SetDetailBorder", aliases: [], category: "View", summary: "Show/hide the active detail border (Rhino 9)", prompt: "SetDetailBorder options - Border/Width/Height or press Enter/Space", options: [opt("Border", "bool", "true"), opt("Width", "number", "24"), opt("Height", "number", "16"), opt("Point", "vec3", "0,0,0")] }),
  c({ name: "ShowInViewports", aliases: [], category: "Visibility", summary: "Show selected objects in a viewport (Rhino 9)", prompt: "ShowInViewports options - Viewport or press Enter/Space (select objects)", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "SnapToSubDObject", aliases: [], category: "SubD", summary: "Toggle snapping to SubD vertices/edges (Rhino 9)", prompt: "SnapToSubDObject options - On or press Enter/Space (select a SubD object)", options: [opt("On", "bool", "true")] }),
  c({ name: "SpinSubDEdge", aliases: [], category: "SubD", summary: "Spin the SubD/mesh edge nearest the cursor (Rhino 9)", prompt: "SpinSubDEdge - select an object, press Enter/Space", options: [] }),
  c({ name: "SplitPointCloud", aliases: [], category: "Edit", summary: "Split a point-cloud mesh into octant clusters (Rhino 9)", prompt: "SplitPointCloud - select a mesh, press Enter/Space", options: [] }),
  c({ name: "SubDEllipsoid", aliases: [], category: "SubD", summary: "Create a SubD ellipsoid (Rhino 9)", prompt: "SubDEllipsoid options - RadiusX/RadiusY/RadiusZ or press Enter/Space", options: [opt("RadiusX", "number", "8"), opt("RadiusY", "number", "5.2"), opt("RadiusZ", "number", "5.2"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Subdivide", aliases: [], category: "SubD", summary: "Subdivide a SubD cage / mesh one level (Rhino 9)", prompt: "Subdivide - select a SubD object or mesh, press Enter/Space", options: [] }),
  c({ name: "SubDTruncatedCone", aliases: [], category: "SubD", summary: "Create a SubD truncated cone / frustum (Rhino 9)", prompt: "SubDTruncatedCone options - Radius/TopRadius/Height or press Enter/Space", options: [opt("Radius", "number", "6"), opt("TopRadius", "number", "2.7"), opt("Height", "number", "10"), opt("Center", "vec3", "0,0,0")] }),
  c({ name: "Sweep1SubD", aliases: [], category: "SubD", summary: "One-rail SubD sweep of a profile along a path (Rhino 9)", prompt: "Sweep1SubD options - Radius or press Enter/Space (select profile + path curves)", options: [opt("Radius", "number", "2")] }),
  c({ name: "Sweep2SubD", aliases: [], category: "SubD", summary: "Two-rail SubD sweep between two rail curves (Rhino 9)", prompt: "Sweep2SubD options - Radius or press Enter/Space (select two rail curves)", options: [opt("Radius", "number", "2")] }),
  c({ name: "ToggleSubDFaceEdgeVertex", aliases: [], category: "SubD", summary: "Cycle SubD picking mode Face-Edge-Vertex (Rhino 9)", prompt: "ToggleSubDFaceEdgeVertex — cycles the SubD pick filter", options: [] }),
  c({ name: "ToNurbsCrv", aliases: [], category: "Curve", summary: "Convert curves (or a mesh boundary) to NURBS curves (Rhino 9)", prompt: "ToNurbsCrv - select curves or a mesh, press Enter/Space", options: [] }),
  c({ name: "ToSubDCrv", aliases: [], category: "SubD", summary: "Convert curves to SubD curve strips (Rhino 9)", prompt: "ToSubDCrv options - Thickness or press Enter/Space (select curves)", options: [opt("Thickness", "number", "0.5")] }),
  c({ name: "UndoSelection", aliases: [], category: "Edit", summary: "Undo the last selection change (Rhino 9)", prompt: "UndoSelection - press Enter/Space", options: [] }),
  c({ name: "UnisolateInViewports", aliases: [], category: "Visibility", summary: "Undo a viewport isolation (Rhino 9)", prompt: "UnisolateInViewports options - Viewport or press Enter/Space", options: [opt("Viewport", "string", "Perspective")] }),
  c({ name: "Visible", aliases: [], category: "Visibility", summary: "Make selected objects visible (Rhino 9)", prompt: "Visible - select objects, press Enter/Space", options: [] }),
  c({ name: "ZoomClippingDrawings", aliases: [], category: "View", summary: "Zoom to the clipping drawings (Rhino 9)", prompt: "ZoomClippingDrawings - press Enter/Space", options: [] }),
  // ---- Q-26B2 Urban Microclimate & Solar plug-in (official plug-in #3) ----
  c({
    name: "SolarRadiation", aliases: [], category: "Analysis",
    summary: "Compute the annual solar radiation grid heatmap with the Urban Microclimate plug-in (Turbo, kWh/m2)",
    prompt: "SolarRadiation options - Width/Depth/Cols/Rows/Latitude or press Enter/Space (current scene meshes become obstacles)",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Cols", "number", "20"), opt("Rows", "number", "16"), opt("Latitude", "number", "39.9")],
  }),
  c({
    name: "WindCanyon", aliases: [], category: "Analysis",
    summary: "Compute pedestrian wind speeds in the urban wind canyon with the Urban Microclimate plug-in (Viridis heatmap + streamlines)",
    prompt: "WindCanyon options - Width/Depth/WindSpeed/WindDir or press Enter/Space (current scene meshes become obstacles)",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Cols", "number", "20"), opt("Rows", "number", "16"), opt("WindSpeed", "number", "4.5"), opt("WindDir", "number", "315")],
  }),
  c({
    name: "SolarCourtyard", aliases: [], category: "Solid",
    summary: "Generate a solar-optimized stepped courtyard block with the Urban Microclimate plug-in (achieved FAR, courtyard sun hours, PV yield)",
    prompt: "SolarCourtyard options - Width/Depth/Far/Latitude or press Enter/Space",
    options: [opt("Width", "number", "100"), opt("Depth", "number", "80"), opt("Far", "number", "2.6"), opt("Latitude", "number", "39.9"), opt("SouthStepRatio", "number", "0.45")],
  }),
  // ---- Q-27B2 Building Code & Fire Egress plug-in (official plug-in #4) ----
  c({
    name: "EgressAnalyze", aliases: [], category: "Analysis",
    summary: "Compute multi-source Dijkstra fire egress travel distances with the Building Code plug-in (depthmapX heatmap, IBC 60 m sprinklered / 30 m unsprinklered)",
    prompt: "EgressAnalyze options - Width/Depth/Cols/Rows/Sprinklered or press Enter/Space (current scene meshes become obstacles)",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("Sprinklered", "bool", "true")],
  }),
  c({
    name: "DaylightDepth", aliases: [], category: "Analysis",
    summary: "Compute perimeter daylight depth with the Building Code plug-in (Viridis heatmap, EN 17037 threshold 2.5 x floor height)",
    prompt: "DaylightDepth options - Width/Depth/Cols/Rows/FloorHeight or press Enter/Space (current scene meshes become obstacles)",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("FloorHeight", "number", "4")],
  }),
  c({
    name: "TowerCorePlan", aliases: [], category: "Solid",
    summary: "Generate a high-rise central-core leasing floorplan with the Building Code plug-in (core efficiency, IBC egress heatmap, corridor loop)",
    prompt: "TowerCorePlan options - Width/Depth/Floors/FloorHeight/LeaseBays or press Enter/Space",
    options: [opt("Width", "number", "48"), opt("Depth", "number", "36"), opt("Floors", "number", "24"), opt("FloorHeight", "number", "4"), opt("LeaseBays", "number", "8")],
  }),
  c({
    name: "ParkingLayout", aliases: [], category: "Solid",
    summary: "Generate a double-loaded 90-degree underground parking layout with the Building Code plug-in (ADA bays, 8.1 m column grid, drive aisles)",
    prompt: "ParkingLayout options - Width/Depth/StallWidth/StallDepth/AisleWidth or press Enter/Space",
    options: [opt("Width", "number", "72"), opt("Depth", "number", "54"), opt("StallWidth", "number", "2.5"), opt("StallDepth", "number", "5.2"), opt("AisleWidth", "number", "6")],
  }),
  // ---- Q-28B2 Structural Topology & Timber Shells plug-in (official plug-in #5) ----
  c({
    name: "TrussFEA", aliases: [], category: "Analysis",
    summary: "Compute 3D truss member forces and utilization with the Structural Karamba plug-in (Turbo utilization heatmap)",
    prompt: "TrussFEA options - Span/Width/Depth/Bays/LoadKn/MaterialCode or press Enter/Space",
    options: [opt("Span", "number", "24"), opt("Width", "number", "4"), opt("Depth", "number", "2.4"), opt("Bays", "number", "8"), opt("LoadKn", "number", "120"), opt("MaterialCode", "number", "0")],
  }),
  c({
    name: "FunicularVault", aliases: [], category: "Solid",
    summary: "Generate a funicular thrust-network vault shell with the Structural Karamba plug-in (Turbo compression heatmap + thrust ribs)",
    prompt: "FunicularVault options - SpanX/SpanY/Nx/Ny/LoadKnM2/ForceDensity/OculusRatio or press Enter/Space",
    options: [opt("SpanX", "number", "28"), opt("SpanY", "number", "24"), opt("Nx", "number", "14"), opt("Ny", "number", "12"), opt("LoadKnM2", "number", "6.5"), opt("ForceDensity", "number", "16"), opt("OculusRatio", "number", "0.18")],
  }),
  c({
    name: "TimberGridshell", aliases: [], category: "Solid",
    summary: "Generate a timber gridshell with the Structural Karamba plug-in (Viridis utilization heatmap + lamella curves)",
    prompt: "TimberGridshell options - SpanX/SpanY/Rise/GridU/GridV/SectionM or press Enter/Space",
    options: [opt("SpanX", "number", "32"), opt("SpanY", "number", "22"), opt("Rise", "number", "6.5"), opt("GridU", "number", "10"), opt("GridV", "number", "8"), opt("SectionM", "number", "0.24")],
  }),
  c({
    name: "TopoOptCantilever", aliases: [], category: "Solid",
    summary: "Run SIMP topology optimization on a cantilever with the Structural Karamba plug-in (Turbo density heatmap)",
    prompt: "TopoOptCantilever options - Length/Height/Thickness/Nx/Ny/VolumeFraction or press Enter/Space",
    options: [opt("Length", "number", "18"), opt("Height", "number", "6"), opt("Thickness", "number", "1.2"), opt("Nx", "number", "18"), opt("Ny", "number", "6"), opt("VolumeFraction", "number", "0.45")],
  }),
  c({
    name: "EmbodiedCarbon", aliases: [], category: "Analysis",
    summary: "Compute embodied carbon LCA with the Structural Karamba plug-in (kgCO2e/m2, RIBA 2030 compliance, system comparison)",
    prompt: "EmbodiedCarbon options - GfaM2/Floors/SpanM/SystemCode or press Enter/Space",
    options: [opt("GfaM2", "number", "4800"), opt("Floors", "number", "6"), opt("SpanM", "number", "9"), opt("SystemCode", "number", "0")],
  }),
  // ---- Q-29B2b Concert Hall Acoustics plug-in (official plug-in #6) ----
  c({
    name: "SabineRT60", aliases: [], category: "Analysis",
    summary: "Compute Sabine/Eyring reverberation time with the Acoustics ODEON plug-in (RT60 per octave band, per-band absorption)",
    prompt: "SabineRT60 options - Volume/SurfaceArea/Absorption/Audience/HallType or press Enter/Space",
    options: [opt("Volume", "number", "18000"), opt("SurfaceArea", "number", "3200"), opt("Absorption", "number", "0.18"), opt("Audience", "number", "1200"), opt("HallType", "number", "0")],
  }),
  c({
    name: "AuditoriumRaytrace", aliases: [], category: "Analysis",
    summary: "Trace auditorium specular rays with the Acoustics ODEON plug-in (ray curves, early decay heatmap, C80 / clarity stats)",
    prompt: "AuditoriumRaytrace options - Length/Width/Height/Cols/Rows/CanopyTilt or press Enter/Space",
    options: [opt("Length", "number", "32"), opt("Width", "number", "20"), opt("Height", "number", "12"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("CanopyTilt", "number", "18")],
  }),
  c({
    name: "ConcertHall", aliases: [], category: "Solid",
    summary: "Generate a shoebox concert hall shell with the Acoustics ODEON plug-in (raked seating, canopy panels, RT60 estimate)",
    prompt: "ConcertHall options - Length/Width/Height/RakeDeg/CanopyPanels/CanopyTilt or press Enter/Space",
    options: [opt("Length", "number", "32"), opt("Width", "number", "20"), opt("Height", "number", "12"), opt("RakeDeg", "number", "12"), opt("CanopyPanels", "number", "9"), opt("CanopyTilt", "number", "18")],
  }),
  c({
    name: "AcousticCanopy", aliases: [], category: "Solid",
    summary: "Generate a focused acoustic canopy array with the Acoustics ODEON plug-in (curved reflector panels + focus curves)",
    prompt: "AcousticCanopy options - SpanX/SpanY/MountHeight/PanelRows/PanelCols/FocusY or press Enter/Space",
    options: [opt("SpanX", "number", "18"), opt("SpanY", "number", "14"), opt("MountHeight", "number", "9"), opt("PanelRows", "number", "4"), opt("PanelCols", "number", "6"), opt("FocusY", "number", "2")],
  }),
  c({
    name: "ExportGHX", aliases: [], category: "File",
    summary: "Export current Blueprint graph as Grasshopper .ghx XML file",
    prompt: "ExportGHX - press Enter/Space",
    options: [],
  }),
  // ---- Q-30B2c 15-Minute City & TOD Morphology plug-in (official plug-in #7) ----
  c({
    name: "WalkshedIsochrone", aliases: [], category: "Analysis",
    summary: "Compute 15-minute walkshed isochrones with the 15-Minute City plug-in (Dijkstra street grid, Viridis walk-time heatmap, 5/10/15-min contours)",
    prompt: "WalkshedIsochrone options - Width/Depth/Cols/Rows/WalkSpeed/TransitStops or press Enter/Space",
    options: [opt("Width", "number", "600"), opt("Depth", "number", "480"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("WalkSpeed", "number", "1.35"), opt("TransitStops", "number", "2")],
  }),
  c({
    name: "LandUseEntropy", aliases: [], category: "Analysis",
    summary: "Compute mixed-use Shannon entropy and 15-minute city score with the 15-Minute City plug-in (jobs/housing ratio, net FAR, green per capita)",
    prompt: "LandUseEntropy options - Residential/Commercial/Office/Civic/Park/SiteArea or press Enter/Space",
    options: [opt("Residential", "number", "45000"), opt("Commercial", "number", "18000"), opt("Office", "number", "24000"), opt("Civic", "number", "9000"), opt("Park", "number", "16000"), opt("SiteArea", "number", "120000")],
  }),
  c({
    name: "TodMasterplan", aliases: [], category: "Solid",
    summary: "Generate a transit-oriented 15-minute district masterplan with the 15-Minute City plug-in (mixed-use blocks, parks, walkshed heatmap, greenways)",
    prompt: "TodMasterplan options - SiteW/SiteD/TargetFar/GridCols/GridRows/ParkRatio or press Enter/Space",
    options: [opt("SiteW", "number", "360"), opt("SiteD", "number", "280"), opt("TargetFar", "number", "3.2"), opt("GridCols", "number", "6"), opt("GridRows", "number", "4"), opt("ParkRatio", "number", "0.22")],
  }),
  c({
    name: "TransitCorridor", aliases: [], category: "Solid",
    summary: "Generate a transit corridor with stepped streetwall blocks with the 15-Minute City plug-in (stations, Turbo catchment heatmap, corridor curves)",
    prompt: "TransitCorridor options - Length/Width/StationSpacing/MaxFloors/StreetWidth or press Enter/Space",
    options: [opt("Length", "number", "320"), opt("Width", "number", "140"), opt("StationSpacing", "number", "160"), opt("MaxFloors", "number", "18"), opt("StreetWidth", "number", "24")],
  }),
  // ---- Q-31B Adaptive Facade & Robotics plug-in (official plug-in #8) ----
  c({
    name: "AdaptiveShading", aliases: [], category: "Analysis",
    summary: "Compute adaptive solar shading with the Adaptive Facade & Robotics plug-in (sun-altitude/azimuth driven lux heatmap, target lux compliance)",
    prompt: "AdaptiveShading options - Width/Height/Cols/Rows/SunAlt/SunAz/TargetLux or press Enter/Space",
    options: [opt("Width", "number", "24"), opt("Height", "number", "18"), opt("Cols", "number", "16"), opt("Rows", "number", "12"), opt("SunAlt", "number", "42"), opt("SunAz", "number", "180"), opt("TargetLux", "number", "450")],
  }),
  c({
    name: "RoboticToolpath", aliases: [], category: "Analysis",
    summary: "Compute a robotic fabrication toolpath with the Adaptive Facade & Robotics plug-in (bays, kerf compensation, feed-rate stats)",
    prompt: "RoboticToolpath options - Span/Bays/Depth/KerfMm/FeedRate or press Enter/Space",
    options: [opt("Span", "number", "8"), opt("Bays", "number", "10"), opt("Depth", "number", "2.4"), opt("KerfMm", "number", "3"), opt("FeedRate", "number", "1200")],
  }),
  c({
    name: "KineticOrigamiFacade", aliases: [], category: "Solid",
    summary: "Generate a kinetic origami facade with the Adaptive Facade & Robotics plug-in (folded panels, solar shading response)",
    prompt: "KineticOrigamiFacade options - Width/Height/Cols/Rows/SunAlt/SunAz or press Enter/Space",
    options: [opt("Width", "number", "24"), opt("Height", "number", "18"), opt("Cols", "number", "14"), opt("Rows", "number", "10"), opt("SunAlt", "number", "42"), opt("SunAz", "number", "180")],
  }),
  c({
    name: "RoboticTimberPavilion", aliases: [], category: "Solid",
    summary: "Generate a robotic timber pavilion with the Adaptive Facade & Robotics plug-in (rings, sectors, rise)",
    prompt: "RoboticTimberPavilion options - SpanX/SpanY/Rise/Rings/Sectors or press Enter/Space",
    options: [opt("SpanX", "number", "16"), opt("SpanY", "number", "16"), opt("Rise", "number", "5.5"), opt("Rings", "number", "6"), opt("Sectors", "number", "16")],
  }),
  // ---- Q-32B Crowd Pedestrian Simulation plug-in (official plug-in #9) ----
  c({
    name: "SocialForceCrowd", aliases: [], category: "Analysis",
    summary: "Simulate a crowd with the Crowd Pedestrian Simulation plug-in (Helbing social force model, density heatmap, evacuation time, Fruin LOS grade)",
    prompt: "SocialForceCrowd options - Width/Depth/Agents/ExitWidth/Steps or press Enter/Space",
    options: [opt("Width", "number", "40"), opt("Depth", "number", "24"), opt("Agents", "number", "320"), opt("ExitWidth", "number", "2.4"), opt("Steps", "number", "600")],
  }),
  c({
    name: "FruinLosAudit", aliases: [], category: "Analysis",
    summary: "Audit pedestrian level of service with the Crowd Pedestrian Simulation plug-in (Fruin LOS, specific flow, NFPA 130 compliance)",
    prompt: "FruinLosAudit options - Occupants/CorridorWidth/Exits/ExitWidth/Area or press Enter/Space",
    options: [opt("Occupants", "number", "1200"), opt("CorridorWidth", "number", "4.2"), opt("Exits", "number", "4"), opt("ExitWidth", "number", "1.8"), opt("Area", "number", "850")],
  }),
  c({
    name: "TransitConcourse", aliases: [], category: "Solid",
    summary: "Generate a transit concourse hub with the Crowd Pedestrian Simulation plug-in (gate rows, platform slabs, crowd heatmap, evacuation stats)",
    prompt: "TransitConcourse options - Length/Width/Height/Gates/Agents or press Enter/Space",
    options: [opt("Length", "number", "60"), opt("Width", "number", "32"), opt("Height", "number", "7.5"), opt("Gates", "number", "6"), opt("Agents", "number", "480")],
  }),
  c({
    name: "StadiumVomitory", aliases: [], category: "Solid",
    summary: "Generate a stadium vomitory bowl with the Crowd Pedestrian Simulation plug-in (tiers, seat bowls, flow paths, clearance time)",
    prompt: "StadiumVomitory options - OuterRadius/InnerRadius/Tiers/Vomitories/Occupants or press Enter/Space",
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
const exactDetails: ReadonlyMap<string, ExactCommandDetails> = new Map<string, ExactCommandDetails>([
  ["FilletEdge",{summary:"Round one selected exact edge",prompt:"FilletEdge — select an exact edge and enter Radius=.",options:[exactOption("Radius","number")]}],
  ["ChamferEdge",{summary:"Bevel one selected exact edge",prompt:"ChamferEdge — select an exact edge and enter Distance=.",options:[exactOption("Distance","number")]}],
  ["Shell",{summary:"Shell a selected exact body or open selected exact faces",prompt:"Shell — select a body or face, enter Thickness= [Boundary=Closed|Open].",options:[exactOption("Thickness","number"),exactOption("Boundary","string")]}],
  ["Angle",{summary:"Measure two world directions in the exact Rust session",
    prompt:"Angle — From1=x,y,z To1=x,y,z From2=x,y,z To2=x,y,z (world metres).",
    options:["From1","To1","From2","To2"].map(key=>exactOption(key,"vec3"))}],
  ["Length",{summary:"Measure a selected supported exact curve in Rust",
    prompt:"Length — select one supported standalone exact curve. No sampled approximation.",options:[]}],
  ["Polyline",{summary:'Author an exact planar or spatial polyline',prompt:"Polyline — Points=x,y,z|x,y,z [Closed=true|false].",options:[exactOption("Points","string"),exactOption("Closed","bool")]}],
  ["Rectangle",{summary:'Create an exact rectangle on the construction plane',prompt:"Rectangle — Width= Height= [Origin=x,y,z].",options:[exactOption("Width","number"),exactOption("Height","number"),exactOption("Origin","vec3")]}],
  ["Circle",{summary:'Create an exact analytic circle',prompt:"Circle — Radius= [Center=x,y,z].",options:[exactOption("Radius","number"),exactOption("Center","vec3")]}],
  ["Arc",{summary:'Create an exact analytic arc',prompt:"Arc — Radius= Start=degrees End=degrees [Center=x,y,z].",options:[exactOption("Radius","number"),exactOption("Start","number"),exactOption("End","number"),exactOption("Center","vec3")]}],
  ["Revolve",{summary:'Revolve a picked exact profile around an explicit axis',prompt:"Revolve — Origin=x,y,z Axis=x,y,z Angle=degrees then pick a curve.",options:[exactOption("Origin","vec3"),exactOption("Axis","vec3"),exactOption("Angle","number")]}],
  ["Line", {
    summary: "Create one exact straight curve in world coordinates",
    prompt: "Line — specify both endpoints, for example Line From=0,0,0 To=1000mm,0,0.",
    options: [exactOption("From", "vec3"), exactOption("To", "vec3")],
  }],
  ...(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"] as const).map(name => [name, {
    summary: name==="BooleanSplit" ? "Split one solid and retain the cutter" : "Replace selected operands with the exact Boolean result",
    prompt: name+" — click the first solid, Shift-click the second, then run the command.",
  }] as const),
  ["ExportSTEP", {
    summary: "Export the selected exact body or sheet in AP242 or AP214",
    prompt: "ExportSTEP — select one exact body or sheet. Default AP242; optionally enter Schema=AP214.",
    options: [exactOption("Schema","string")],
  }],
  ["Split", {
    summary: "Split one selected exact solid using a world plane",
    prompt: "Split — select one exact body and specify Point= and Normal=, for example Split Point=1000mm,0,0 Normal=1,0,0.",
    options: [point, normal],
  }],
  ["Rotate", {
    summary: "Rotate one selected exact body about a world axis",
    prompt: "Rotate — specify Angle= in degrees and the world Center= and Axis=.",
    options: turn,
  }],
  ["Rotate3D", {
    summary: "Rotate one selected exact body about a world axis",
    prompt: "Rotate3D — specify Angle= in degrees and the world Center= and Axis=.",
    options: turn,
  }],
  ["Scale", {
    summary: "Uniformly scale one selected exact body",
    prompt: "Scale — specify a positive Factor= and the world Center=.",
    options: [factor, center],
  }],
  ["Scale1D", {
    summary: "Scale one selected exact body along an aligned axis",
    prompt: "Scale1D — specify a positive Factor= and world Center= and Axis=. The direction must align with a body axis.",
    options: [factor, center, axis],
  }],
  ["Scale2D", {
    summary: "Scale one selected exact body in world XY",
    prompt: "Scale2D — specify a positive Factor= and the world Center=. A body axis must align with world Z.",
    options: [factor, center],
  }],
  ["ScaleNU", {
    extraAliases: ["Scale3D"],
    summary: "Scale one selected exact body by explicit world XYZ factors",
    prompt: "Scale3D / ScaleNU — specify positive Factors=x,y,z and the world Center=. The factors must be representable on the current body axes.",
    options: [exactOption("Factors", "vec3"), center],
  }],
  ["Mirror", {
    summary: "Mirror one selected exact body across an aligned plane",
    prompt: "Mirror — specify the world Point= and Normal=. The normal must align with a body axis.",
    options: [point, normal],
  }],
  ["PushPull", {
    summary: "Push or pull one selected exact face by a signed distance",
    prompt: "PushPull — select one exact face and specify a signed distance, for example PushPull -250mm.",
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
  summary:"Offset one selected exact solid",prompt:"OffsetSolid — select a body and enter signed Distance=.",
  options:[exactOption("Distance","number")]});
const exactMassProperties = c({
  name:"MassProperties", aliases:[], category:"Analysis",
  summary:"Read the Rust-certified area, volume, centroid and bounds of one exact body",
  prompt:"MassProperties — select one whole exact body, then run without arguments.",
});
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
    const details = exactDetails.get(spec.name);
    if (!details) return spec;
    const { extraAliases, ...copy } = details;
    return { ...spec, ...copy, options: details.options, interactive: undefined,
      aliases: extraAliases ? [...spec.aliases, ...extraAliases] : spec.aliases };
  }), exactOffsetFace, exactCutOpening, exactMassProperties, exactOffsetSolid, ...exactCurveCommands];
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

export function findCommandSpec(
  token: string,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): RhinoCommandSpec | null {
  const t = normalizeToken(token).toLowerCase();
  if (!t) return null;
  // User-defined aliases from Rhino Options -> Aliases (backwards-compatible
  // optional parameter): keys are the typed alias, values the target command
  // name/token, e.g. { "BB": "Box", "mymove": "Move" }.
  if (customAliases) {
    for (const [alias, target] of Object.entries(customAliases)) {
      if (normalizeToken(alias).toLowerCase() !== t) continue;
      const targetToken = normalizeToken(target).toLowerCase();
      if (!targetToken || targetToken === t) break;
      const direct = findCatalogSpec(targetToken, context);
      if (direct) return direct;
      // One hop through another custom alias, with a loop guard.
      for (const [alias2, target2] of Object.entries(customAliases)) {
        if (normalizeToken(alias2).toLowerCase() !== targetToken) continue;
        const next = findCatalogSpec(normalizeToken(target2).toLowerCase(), context);
        if (next) return next;
      }
      break;
    }
  }
  return findCatalogSpec(t, context);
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
  const spec = findCommandSpec(head, customAliases, context);
  if (!spec) return null;

  const rawArgs = firstSpace === -1 ? "" : trimmed.slice(firstSpace).trim();
  const options = defaultOptions(spec);
  const explicit = new Set<string>();

  if (rawArgs) {
    const tokens = rawArgs
      .replace(/\s*=\s*/g, "=")
      .split(/\s+/)
      .filter(Boolean);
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
  return { spec, rawArgs, options, hasExplicitArgs: rawArgs.length > 0, explicitOptions:explicit };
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
