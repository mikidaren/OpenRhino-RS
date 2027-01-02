/*
 * Browser-preview fallback node catalog and presets — mirrors
 * `tomo-blueprint::node_catalog()` / `preset_blueprints()`. Extracted
 * verbatim from `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization).
 */
import type {
  BlueprintGraph,
  NodeCategory,
  NodeInstance,
  NodeSpec,
  PinDef,
  PinDirection,
  PinType,
  PinValue,
  Wire,
} from "../../types/blueprint";
import { emptyCurveData, emptyMeshData } from "../geometry/math";
import { buildVectorDisplayCatalog } from "./vectorDisplayCatalog";
import { buildVectorCatalog } from "./vectorCatalog";
import { buildPointTreeCatalog } from "./pointTreeCatalog";
import { buildNativeTopologyCatalog } from "./nativeTopologyCatalog";
import { buildNativeEditCatalog } from "./nativeEditCatalog";
import { buildPhysicsCatalog } from "./physicsCatalog";
import { buildPhysicsMeshCatalog } from "./physicsMeshCatalog";
import { buildNativeCurveEditCatalog } from "./nativeCurveEditCatalog";
import { applyNativeTypedPorts } from "./nativeTypedPorts";

/* ===================================================================== */
/* PinValue constructors (shared by catalog + presets)                    */
/* ===================================================================== */

export const fv = (value: number): PinValue => ({ kind: "Float", value });
export const iv = (value: number): PinValue => ({ kind: "Int", value });
export const bv = (value: boolean): PinValue => ({ kind: "Bool", value });
export const sv = (value: string): PinValue => ({ kind: "String", value });
export const vecPin = (x: number, y: number, z: number): PinValue => ({
  kind: "Vec3",
  value: { x, y, z },
});

export const emptyCurvePin = (): PinValue => ({ kind: "Curve", value: emptyCurveData() });
export const emptyGeometryPin = (): PinValue => ({ kind: "Geometry", value: emptyMeshData("") });

/* ===================================================================== */
/* Browser catalog — mirrors `tomo-blueprint::node_catalog()`       */
/* ===================================================================== */

function humanize(id: string): string {
  return id
    .split("_")
    .map((word) => (word ? word.charAt(0).toUpperCase() + word.slice(1) : word))
    .join(" ");
}

function pinDef(
  id: string,
  pinType: PinType,
  direction: PinDirection,
  defaultValue: PinValue | null,
  name?: string,
): PinDef {
  return {
    id,
    name: name ?? humanize(id),
    pin_type: pinType,
    direction,
    default_value: defaultValue,
  };
}

const inp = (id: string, pinType: PinType, def: PinValue | null = null): PinDef =>
  pinDef(id, pinType, "Input", def);
/* Explicitly named input — used for the Vec3 starting-point pins so the
   canvas reads “Center” / “Origin” / “Start” instead of a raw id. */
const inpNamed = (
  id: string,
  pinType: PinType,
  name: string,
  def: PinValue | null = null,
): PinDef => pinDef(id, pinType, "Input", def, name);
const outp = (id: string, pinType: PinType, def: PinValue | null = null): PinDef =>
  pinDef(id, pinType, "Output", def);

function spec(
  kind: string,
  title: string,
  category: NodeCategory,
  isPure: boolean,
  description: string,
  inputs: PinDef[],
  outputs: PinDef[],
): NodeSpec {
  return { kind, title, category, is_pure: isPure, description, inputs, outputs };
}

export function buildCatalog(): NodeSpec[] {
  return applyNativeTypedPorts([
    ...buildVectorCatalog(),
    ...buildVectorDisplayCatalog(),
    ...buildNativeEditCatalog(),
    ...buildNativeTopologyCatalog(),
    ...buildPointTreeCatalog(),
    ...buildPhysicsCatalog(),
    ...buildPhysicsMeshCatalog(),
    ...buildNativeCurveEditCatalog(),
    spec("input.float_tree", "Number Tree", "Input", true,
      "Ordered numeric branches including empty paths.", [],
      [outp("values", "FloatTree", {kind:"FloatTree", value:[]})]),
    spec("input.bool_tree", "Boolean Tree", "Input", true,
      "Ordered branch masks including empty paths.", [],
      [outp("values", "BoolTree", {kind:"BoolTree", value:[]})]),
    spec("tree.make_vec3", "Tree Make Vec3", "List", true,
      "Match branches by path and repeat the shorter nonempty sequence within each match.",
      [inp("xs", "FloatTree", {kind:"FloatTree", value:[]}), inp("ys", "FloatTree", {kind:"FloatTree", value:[]}), inp("z", "Float", fv(0))],
      [outp("points", "Vec3Tree", {kind:"Vec3Tree", value:[]})]),
    spec("tree.cull_points", "Cull Point Tree", "List", true,
      "Keep points using a mask repeated independently within each matching branch.",
      [inp("points", "Vec3Tree", {kind:"Vec3Tree", value:[]}), inp("pattern", "BoolTree", {kind:"BoolTree", value:[]}), inp("invert", "Bool", bv(false))],
      [outp("points", "Vec3Tree", {kind:"Vec3Tree", value:[]})]),
    spec("tree.sphere", "Tree Spheres", "Solid", true,
      "Exact spheres at each tree point, with one scalar radius.",
      [inp("centers", "Vec3Tree", {kind:"Vec3Tree", value:[]}), inp("radius", "Float", fv(1))],
      [outp("geometry", "Geometry")]),
    spec(
      "event.on_build", "Event BeginBuild", "Event", false,
      "Entry point of a blueprint. Fires the exec chain when the graph builds.",
      [], [outp("exec", "Exec")],
    ),
    spec(
      "flow.branch", "Branch", "Flow", false,
      "Executes exactly one of its two exec outputs, depending on the condition input.",
      [inp("exec", "Exec"), inp("condition", "Bool", bv(false))],
      [outp("true_exec", "Exec"), outp("false_exec", "Exec")],
    ),
    spec(
      "flow.sequence", "Sequence", "Flow", false,
      "Executes its three exec outputs sequentially in pin order.",
      [inp("exec", "Exec")],
      [outp("then_0", "Exec"), outp("then_1", "Exec"), outp("then_2", "Exec")],
    ),
    spec(
      "input.float_slider", "Float Slider", "Input", true,
      "Pure float parameter. Configure value/min/max in the node params.",
      [], [outp("value", "Float", fv(0))],
    ),
    spec(
      "input.int_slider", "Int Slider", "Input", true,
      "Pure integer parameter. Configure value/min/max in the node params.",
      [], [outp("value", "Int", iv(0))],
    ),
    spec(
      "input.float_literal", "Number", "Input", true,
      "An editable number with no slider bounds.",
      [], [outp("value", "Float", fv(0))],
    ),
    spec(
      "input.int_literal", "Integer", "Input", true,
      "An editable integer with no slider bounds.",
      [], [outp("value", "Int", iv(0))],
    ),
    spec(
      "input.float_list", "Number List", "Input", true,
      "An editable ordered list of numeric literals.",
      [], [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "input.bool_list", "Boolean List", "Input", true,
      "An editable ordered list of Boolean values.",
      [], [outp("values", "BoolList", {kind:"BoolList",value:[]})],
    ),
    spec(
      "input.bool_toggle", "Bool Toggle", "Input", true,
      "Pure boolean parameter. Configure value in the node params.",
      [], [outp("value", "Bool", bv(false))],
    ),
    spec(
      "input.gh_boolean_relay", "Boolean Parameter", "Input", true,
      "Pass through a connected Boolean, or use its authored stored value.",
      [inp("value", "Bool")], [outp("value", "Bool")],
    ),
    spec(
      "input.vec3", "Vec3 Input", "Input", true,
      "Pure node combining three float inputs into a Vec3.",
      [inp("x", "Float", fv(0)), inp("y", "Float", fv(0)), inp("z", "Float", fv(0))],
      [outp("vec", "Vec3", vecPin(0, 0, 0))],
    ),
    spec(
      "input.plane", "Plane Input", "Input", true,
      "Pure node building a construction plane from an origin and a normal.",
      [inp("origin", "Vec3", vecPin(0, 0, 0)), inp("normal", "Vec3", vecPin(0, 0, 1))],
      [outp("plane", "Plane")],
    ),
    spec(
      "math.construct_domain", "Construct Domain", "Math", true,
      "Creates an oriented domain without sorting its endpoints.",
      [inp("start", "Float", fv(0)), inp("end", "Float", fv(1))],
      [outp("domain", "Interval")],
    ),
    spec(
      "math.deconstruct_domain", "Deconstruct Domain", "Math", true,
      "Reads the start and end of an oriented domain.",
      [inp("domain", "Interval")], [outp("start", "Float"), outp("end", "Float")],
    ),
    spec(
      "math.add", "Add", "Math", true, "Pure node: a + b.",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(0))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.sub", "Subtract", "Math", true, "Pure node: a - b.",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(0))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.mul", "Multiply", "Math", true, "Pure node: a * b.",
      [inp("a", "Float", fv(1)), inp("b", "Float", fv(1))], [outp("result", "Float", fv(1))],
    ),
    spec(
      "math.div", "Divide", "Math", true, "Pure node: a / b (0 when b is 0).",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(1))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.expression_scalar", "Scalar Expression", "Math", true,
      "Exact scalar arithmetic with up to two declared variables; no text or list evaluation.",
      [inp("v0", "Float"), inp("v1", "Float")], [outp("result", "Float")],
    ),
    spec(
      "math.pow", "Pow", "Math", true, "Pure node: base raised to the power exp.",
      [inp("base", "Float", fv(2)), inp("exp", "Float", fv(2))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.lerp", "Lerp", "Math", true,
      "Pure node linearly interpolating between a and b by t: a + (b - a) * t.",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(1)), inp("t", "Float", fv(0.5))],
      [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.clamp", "Clamp", "Math", true, "Pure node clamping value into the [min, max] range.",
      [
        inp("value", "Float", fv(0.5)), inp("min", "Float", fv(0)),
        inp("max", "Float", fv(1)),
      ],
      [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.remap", "Remap", "Math", true,
      "Pure node linearly remapping value from [in_min, in_max] to [out_min, out_max].",
      [
        inp("value", "Float", fv(0)), inp("in_min", "Float", fv(0)),
        inp("in_max", "Float", fv(1)), inp("out_min", "Float", fv(0)),
        inp("out_max", "Float", fv(1)),
      ],
      [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.sin_cos", "Sin/Cos", "Math", true,
      "Pure node computing sine and cosine of an angle given in degrees.",
      [inp("angle_deg", "Float", fv(0))],
      [outp("sin", "Float", fv(0)), outp("cos", "Float", fv(1))],
    ),
    spec(
      "math.make_vec3", "Make Vec3", "Math", true,
      "Pure node combining three float inputs into a Vec3.",
      [inp("x", "Float", fv(0)), inp("y", "Float", fv(0)), inp("z", "Float", fv(0))],
      [outp("vec", "Vec3", vecPin(0, 0, 0))],
    ),
    spec(
      "math.break_vec3", "Break Vec3", "Math", true,
      "Pure node splitting a Vec3 into its x, y and z components.",
      [inp("vec", "Vec3", vecPin(0, 0, 0))],
      [outp("x", "Float", fv(0)), outp("y", "Float", fv(0)), outp("z", "Float", fv(0))],
    ),
    spec(
      "curve.line", "Line", "Curve", true,
      "Pure node creating a straight line curve between start and end.",
      [
        inpNamed("start", "Vec3", "Start", vecPin(0, 0, 0)),
        inpNamed("end", "Vec3", "End", vecPin(1, 0, 0)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.circle", "Circle", "Curve", true,
      "Pure node creating a closed circular curve in the XY plane at a center.",
      [
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(5)),
        inp("segments", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.rectangle", "Rectangle", "Curve", true,
      "Pure node creating a closed rectangular curve in the XY plane at a center.",
      [
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
        inp("width", "Float", fv(10)),
        inp("depth", "Float", fv(10)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.polygon", "Polygon", "Curve", true,
      "Pure node creating a closed regular polygon curve at a center.",
      [inp("center", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(5)), inp("sides", "Int", iv(6))],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.arc", "Arc", "Curve", true,
      "Pure node creating an arc curve between start and end angles in degrees.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(5)),
        inp("start_deg", "Float", fv(0)), inp("end_deg", "Float", fv(180)),
        inp("segments", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.helix", "Helix", "Curve", true,
      "Pure node creating a helical curve rising along Z.",
      [
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(3)),
        inp("height", "Float", fv(10)), inp("turns", "Float", fv(3)),
        inp("segments", "Int", iv(64)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.nurbs_wave", "NURBS Wave", "Curve", true,
      "Pure node creating a smooth wavy arch (rib) curve from cubic NURBS control points.",
      [
        inp("span", "Float", fv(12)), inp("height", "Float", fv(4)),
        inp("amplitude", "Float", fv(0.5)), inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.arc_plane", "Arc on Plane", "Curve", true,
      "Pure node creating an arc curve on an arbitrary construction plane.",
      [
        inp("plane", "Plane"), inp("radius", "Float", fv(5)),
        inp("start_deg", "Float", fv(0)), inp("end_deg", "Float", fv(180)),
        inp("segments", "Int", iv(24)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.circle_plane", "Circle on Plane", "Curve", true,
      "Pure node creating a closed circular curve on an arbitrary construction plane.",
      [
        inp("plane", "Plane"), inp("radius", "Float", fv(5)),
        inp("segments", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.rectangle_plane", "Rectangle on Plane", "Curve", true,
      "Pure node creating a closed rectangular curve on an arbitrary construction plane.",
      [
        inp("plane", "Plane"), inp("width", "Float", fv(6)),
        inp("depth", "Float", fv(4)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.polyline", "Polyline", "Curve", true,
      "Pure node creating a polyline curve from a JSON array of [x,y,z] or {x,y,z} points.",
      [
        inp("points_json", "String", sv("[[0,0,0],[5,0,0],[5,0,5]]")),
        inp("closed", "Bool", bv(false)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.nurbs_points", "NURBS Points", "Curve", true,
      "Pure node creating a NURBS curve through control points parsed from a JSON array of [x,y,z] or {x,y,z} points.",
      [
        inp("points_json", "String", sv("[[0,0,0],[2,0,3],[5,0,4],[8,0,0]]")),
        inp("closed", "Bool", bv(false)), inp("samples", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.rotate_axis", "Rotate Curve Axis", "Curve", true,
      "Pure node rotating a curve around an arbitrary axis through an origin.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("axis", "Vec3", vecPin(0, 0, 1)),
        inp("angle_deg", "Float", fv(90)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.fillet_corner", "NURBS Fillet Corner", "Curve", true,
      "Pure node filleting the corner at `corner` between segments to `p0` and `p1` with an exact rational quadratic NURBS arc (tomo_nurbs::nurbs_fillet_corner); emits a warning and an empty curve when the corner cannot be filleted at the given radius.",
      [
        inp("p0", "Vec3", vecPin(4, 0, 0)),
        inp("corner", "Vec3", vecPin(0, 0, 0)),
        inp("p1", "Vec3", vecPin(0, 4, 0)),
        inp("radius", "Float", fv(1)), inp("samples", "Int", iv(24)),
      ],
      [
        outp("curve", "Curve", emptyCurvePin()),
        outp("t0", "Vec3", vecPin(0, 0, 0)), outp("t1", "Vec3", vecPin(0, 0, 0)),
      ],
    ),
    spec(
      "nurbs.offset_curve", "NURBS Offset Curve", "Curve", true,
      "Pure node offsetting a curve in its XY plane by `distance` along the left-hand tangent normal (tomo_nurbs::nurbs_offset_planar_curve), sampled back into a blueprint curve.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("distance", "Float", fv(0.5)), inp("samples", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.iso_curve", "NURBS Iso Curve", "Curve", true,
      "Pure node extracting an isoparametric curve from the grid surface built over a curve list (tomo_nurbs::nurbs_surface_iso_curve): along u at fixed v, or along v at fixed u.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("along_u", "Bool", bv(true)),
        inp("param", "Float", fv(0.5)), inp("samples", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.curvature_sample", "NURBS Curvature Sample", "Math", true,
      "Pure node sampling point, unit normal, Gaussian curvature and mean curvature of the grid surface built over a curve list at (u, v) (tomo_nurbs::nurbs_surface_curvature).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u", "Float", fv(0.5)), inp("v", "Float", fv(0.5)),
      ],
      [
        outp("point", "Vec3", vecPin(0, 0, 0)),
        outp("normal", "Vec3", vecPin(0, 0, 1)),
        outp("gaussian", "Float", fv(0)), outp("mean", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.box", "Box", "Solid", true,
      "Pure node creating a box solid centered at a point.",
      [
        inp("width", "Float", fv(2)), inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)),
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.cylinder", "Cylinder", "Solid", true,
      "Pure node creating a capped cylinder solid rising from a base point.",
      [
        inp("radius", "Float", fv(1)), inp("height", "Float", fv(2)),
        inp("segments", "Int", iv(32)),
        inpNamed("base", "Vec3", "Origin", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.sphere", "Sphere", "Solid", true,
      "Pure node creating a UV sphere solid at a center.",
      [
        inp("radius", "Float", fv(1)), inp("segments", "Int", iv(24)),
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.cone", "Cone", "Solid", true,
      "Pure node creating a capped cone solid rising from a base point to an apex.",
      [
        inp("radius", "Float", fv(4)), inp("height", "Float", fv(10)),
        inp("segments", "Int", iv(24)),
        inpNamed("base", "Vec3", "Origin", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.torus", "Torus", "Solid", true,
      "Pure node creating a torus solid around the Z axis through a center point.",
      [
        inp("major_radius", "Float", fv(6)), inp("minor_radius", "Float", fv(1.8)),
        inp("u_segments", "Int", iv(28)), inp("v_segments", "Int", iv(16)),
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.plane", "Plane", "Solid", true,
      "Rectangular native planar sheet. Connect an explicit Plane to orient its axes and origin; otherwise Center defines the original XY plane.",
      [
        inp("width", "Float", fv(20)), inp("depth", "Float", fv(20)),
        inpNamed("center", "Vec3", "Center", vecPin(0, 0, 0)),
        inpNamed("plane", "Plane", "Plane"),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.extrude", "Extrude", "Solid", true,
      "Exact Rust extrusion along a direction vector. Cap closes certified planar profiles; open curves produce sheets. Transformed native curves retain their authored geometry.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("direction", "Vec3", vecPin(0, 0, 1)), inp("cap", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.cap_holes", "Cap Holes", "Solid", true,
      "Exact Rust planar closure of open B-Rep boundaries.",
      [inp("geometry", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.revolve", "Revolve", "Solid", true,
      "Pure node revolving a curve around the Z axis into a solid.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("angle_deg", "Float", fv(360)), inp("segments", "Int", iv(32)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.pipe", "Pipe", "Solid", true,
      "Sweep a circular section along a rail. Exact mode supports lines and circles, including on an authored plane.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("radius", "Float", fv(0.25)), inp("segments", "Int", iv(12)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.loft_tower", "Loft Tower", "Solid", true,
      "Pure node lofting rotated, tapered polygon floor outlines into a tower facade. Also outputs the floor outline curves.",
      [
        inp("radius", "Float", fv(10)), inp("sides", "Int", iv(6)),
        inp("height", "Float", fv(48)), inp("floors", "Int", iv(16)),
        inp("twist_deg", "Float", fv(115)), inp("taper", "Float", fv(0.65)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin()), outp("curves", "CurveList")],
    ),
    spec(
      "solid.beam", "Beam", "Solid", true,
      "Build a closed rectangular beam between two spatial points. End width and depth default to their starting dimensions when zero and vary linearly when changed.",
      [
        inp("start", "Vec3", vecPin(0, 0, 0)), inp("end", "Vec3", vecPin(0, 0, 5)),
        inp("width", "Float", fv(0.4)), inp("depth", "Float", fv(0.4)),
        inp("end_width", "Float", fv(0)), inp("end_depth", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.sweep_rect", "Sweep Rect", "Solid", true,
      "Sweep a closed rectangular section along a native straight line or circular arc. For an arc, Up follows the rail plane normal.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("width", "Float", fv(0.4)), inp("depth", "Float", fv(0.2)),
        inp("up", "Vec3", vecPin(0, 0, 1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.loft_sections", "Loft Sections", "Solid", true,
      "Native ruled solid: ordered closed convex line-chain sections with matching authored corners and seams, parallel or independently tilted stations with certified non-crossing bands. A–D precede the optional ordered Sections list. Cap adds only end faces; intermediate bands retain folds. Web Smooth (Hermite) and automatic corner alignment are not native loft options.",
      [
        inp("a", "Curve", emptyCurvePin()), inp("b", "Curve", emptyCurvePin()),
        inp("c", "Curve", emptyCurvePin()), inp("d", "Curve", emptyCurvePin()),
        inpNamed("sections", "CurveList", "Sections", { kind: "CurveList", value: [] }),
        inp("cap", "Bool", bv(true)),
        inpNamed("smooth", "Bool", "Web Smooth (Hermite)", bv(false)),
        inpNamed("span_steps", "Int", "Steps per span", iv(8)),
        inpNamed("crease_columns", "String", "Creases (0, 4, …)", sv("")),
        inpNamed("align_corners", "Bool", "Align corners", bv(false)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.move", "Move", "Transform", true,
      "Pure node translating a geometry by an offset vector.",
      [inp("geometry", "Geometry", emptyGeometryPin()), inp("offset", "Vec3", vecPin(0, 0, 0))],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.rotate_z", "Rotate Z", "Transform", true,
      "Pure node rotating a geometry around Z through a center point.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("angle_deg", "Float", fv(0)), inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.rotate_axis", "Rotate Axis", "Transform", true,
      "Pure node rotating a geometry around an arbitrary axis through an origin.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("axis", "Vec3", vecPin(0, 0, 1)),
        inp("angle_deg", "Float", fv(90)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.scale", "Scale", "Transform", true,
      "Pure node scaling a geometry by a per-axis factor around a center point.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("factor", "Vec3", vecPin(1, 1, 1)), inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.twist", "Twist", "Transform", true,
      "Pure node twisting a geometry progressively along its height.",
      [inp("geometry", "Geometry", emptyGeometryPin()), inp("angle_deg", "Float", fv(0))],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.linear_array", "Linear Array", "Transform", true,
      "Repeat a geometry along a world step vector. Count includes the source station. Exact output preserves independent members.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("count", "Int", iv(3)), inp("step", "Vec3", vecPin(3, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.polar_array", "Polar Array", "Transform", true,
      "Repeat a geometry around the axis through Center. Count includes the source; full turns omit the duplicate end station.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("count", "Int", iv(8)), inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("total_angle_deg", "Float", fv(360)), inp("axis", "Vec3", vecPin(0, 0, 1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.mirror", "Mirror", "Transform", true,
      "Pure node mirroring a geometry across a plane through an origin with a normal.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("normal", "Vec3", vecPin(1, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.merge", "Merge", "Transform", true,
      "Pure node merging two geometries into one.",
      [inp("a", "Geometry", emptyGeometryPin()), inp("b", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.set_color", "Set Color", "Transform", true,
      "Pure node tagging a geometry with an RGB color (clamped to 0..=255) and, when non-empty, a new name. A GeometryList input is merged gracefully.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("r", "Float", fv(220)), inp("g", "Float", fv(220)), inp("b", "Float", fv(225)),
        inp("name", "String", sv("")),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.scale_xyz", "Scale XYZ", "Transform", true,
      "Pure node non-uniformly scaling a geometry by sx/sy/sz around a center point, flipping triangle winding when sx*sy*sz < 0 and recomputing outward normals.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("sx", "Float", fv(1)), inp("sy", "Float", fv(1)), inp("sz", "Float", fv(1)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "list.array_2d", "List Array 2D", "List", true,
      "Pure node replicating a geometry over a count_x by count_y grid with translation (ix*step_x, iy*step_y, iy*step_z), so step_y builds a plan grid and step_z stacks facade floors. merge=true exposes the same ordered native bodies through Geometry and List; false leaves Geometry empty.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("count_x", "Int", iv(4)), inp("count_y", "Int", iv(3)),
        inp("step_x", "Float", fv(3.6)), inp("step_y", "Float", fv(0)), inp("step_z", "Float", fv(3.2)),
        inp("merge", "Bool", bv(true)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("list", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
    ),
    spec(
      "list.collect_geometry", "List Collect Geometry", "List", true,
      "Collect list_a then wired g0..g7 in order. The List port preserves each exact native B-Rep in the native workbench; the legacy Geometry port optionally merges display geometry when merge is true.",
      [
        inp("list_a", "GeometryList", { kind: "GeometryList", value: [] }),
        inp("g0", "Geometry", emptyGeometryPin()), inp("g1", "Geometry", emptyGeometryPin()),
        inp("g2", "Geometry", emptyGeometryPin()), inp("g3", "Geometry", emptyGeometryPin()),
        inp("g4", "Geometry", emptyGeometryPin()), inp("g5", "Geometry", emptyGeometryPin()),
        inp("g6", "Geometry", emptyGeometryPin()), inp("g7", "Geometry", emptyGeometryPin()),
        inp("merge", "Bool", bv(true)),
      ],
      [
        outp("list", "GeometryList", { kind: "GeometryList", value: [] }),
        outp("geometry", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "panel.louvers", "Panel Louvers", "Solid", true,
      "Pure node building kinetic louver blades over lofted curves, or over a parametric cylinder ring (radius/height/center) when no curves are wired; open_angle_deg rotates each blade about its span axis.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_divs", "Int", iv(16)), inp("v_divs", "Int", iv(8)),
        inp("blade_d", "Float", fv(0.65)), inp("blade_t", "Float", fv(0.06)),
        inp("open_angle_deg", "Float", fv(35)), inp("along_u", "Bool", bv(true)),
        inp("radius", "Float", fv(18)), inp("height", "Float", fv(12)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.box_frame", "Arch Box Frame", "Solid", true,
      "Pure node creating a recessed structural bay / loggia box frame centered at an origin with its base at origin.z.",
      [
        inp("width", "Float", fv(3.6)), inp("depth", "Float", fv(2)), inp("height", "Float", fv(3)),
        inp("wall_t", "Float", fv(0.25)), inp("slab_t", "Float", fv(0.25)),
        inp("back_wall", "Bool", bv(true)), inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.window_bay", "Arch Window Bay", "Solid", true,
      "Pure node creating a recessed curtain-wall window bay with perimeter frame, mullions, transoms and recessed glass.",
      [
        inp("width", "Float", fv(3)), inp("height", "Float", fv(3.2)),
        inp("recess_depth", "Float", fv(0.45)), inp("frame_w", "Float", fv(0.12)),
        inp("cols", "Int", iv(3)), inp("rows", "Int", iv(2)),
        inp("mullion_w", "Float", fv(0.06)), inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("frame", "Geometry", emptyGeometryPin()), outp("glass", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.fluted_pier", "Arch Fluted Pier", "Solid", true,
      "Pure node creating a deeply fluted curved facade pier extruded from origin.z.",
      [
        inp("width", "Float", fv(0.85)), inp("depth", "Float", fv(0.65)), inp("height", "Float", fv(3.8)),
        inp("flute_depth", "Float", fv(0.22)), inp("segments", "Int", iv(12)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.tapered_piloti", "Arch Tapered Piloti", "Solid", true,
      "Pure node creating a sculpted tapered piloti frustum between bottom and top rectangles.",
      [
        inp("bottom_w", "Float", fv(0.9)), inp("bottom_d", "Float", fv(1.2)),
        inp("top_w", "Float", fv(1.6)), inp("top_d", "Float", fv(2.2)),
        inp("height", "Float", fv(7)), inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "material.pbr", "PBR Material", "Transform", true,
      "Pure node assigning PBR opacity/roughness/metalness to a geometry (plus RGB color when r, g and b are all >= 0, and a new name when non-empty). Preserved through output.viewport so translucent glass and brushed metal render in the browser viewport.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("r", "Float", fv(-1)), inp("g", "Float", fv(-1)), inp("b", "Float", fv(-1)),
        inp("opacity", "Float", fv(1)), inp("roughness", "Float", fv(0.55)), inp("metalness", "Float", fv(0)),
        inp("name", "String", sv("")),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.boolean_union", "Boolean Union", "Solid", true,
      "Combines two solids through exact Rust Boolean Union. Unsupported operands are reported without a mesh fallback.",
      [inp("a", "Geometry", emptyGeometryPin()), inp("b", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.boolean_difference", "Boolean Difference", "Solid", true,
      "Subtracts the second solid from the first with exact Rust Boolean Difference. Unsupported operands are reported without a mesh fallback.",
      [inp("a", "Geometry", emptyGeometryPin()), inp("b", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.boolean_intersection", "Boolean Intersection", "Solid", true,
      "Keeps the common volume of two solids through exact Rust Boolean Intersection. Unsupported operands are reported without a mesh fallback.",
      [inp("a", "Geometry", emptyGeometryPin()), inp("b", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.slice_plane", "Slice by Plane", "Solid", true,
      "Splits a supported solid into front and back at a plane. Exact Rust preview requires a supported native split. A closed solid uses Cap; an open planar sheet remains open and retains untouched holes and cuts transverse line/circular holes into real notches. Local Frame uses the source body coordinates and its exact rigid placement.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("normal", "Vec3", vecPin(0, 0, 1)),
        inp("cap", "Bool", bv(true)),
        inpNamed("local_frame", "Bool", "Local Frame", bv(false)),
      ],
      [outp("front", "Geometry", emptyGeometryPin()), outp("back", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.sweep_profile", "Arch Sweep Profile", "Solid", true,
      "Pure node sweeping a 2D profile_xy_json polygon along a 3D path curve (or path_points_json) with clean horizontal mitered corners and start/end caps.",
      [
        inp("profile_xy_json", "String", sv("[[0,0],[0.35,0],[0.35,0.6],[0,0.6]]")),
        inp("path", "Curve", emptyCurvePin()),
        inp("path_points_json", "String", sv("[[0,0,0],[10,0,0],[10,8,0],[0,8,0]]")),
        inp("closed_path", "Bool", bv(false)),
        inp("up", "Vec3", vecPin(0, 0, 1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.glass_curtain", "Arch Glass Curtain", "Solid", true,
      "Pure node lofting a panelized glass curtain wall over section curves: metallic mullion frames (roughness 0.28, metalness 0.65) and translucent glass panes (roughness 0.08, metalness 0.08).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_divs", "Int", iv(8)), inp("v_divs", "Int", iv(4)),
        inp("mullion_w", "Float", fv(0.08)), inp("mullion_d", "Float", fv(0.15)),
        inp("glass_opacity", "Float", fv(0.42)),
        inp("glass_r", "Float", fv(148)), inp("glass_g", "Float", fv(198)), inp("glass_b", "Float", fv(228)),
        inp("frame_r", "Float", fv(52)), inp("frame_g", "Float", fv(58)), inp("frame_b", "Float", fv(66)),
      ],
      [outp("frames", "Geometry", emptyGeometryPin()), outp("glass", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "block.instance_array", "Block Instance Array", "Transform", true,
      "Pure node duplicating a geometry at every transform in transforms_json ([x,y,z], [x,y,z,rot_z_deg] or {pos,rot_z,scale} entries), preserving the source color and PBR.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("transforms_json", "String", sv("[[0,0,0,0],[5,0,0,0]]")),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "output.viewport", "Viewport Output", "Output", false,
      "Executes: sends a geometry to the 3D viewport with a name, layer and RGB color.",
      [
        inp("exec", "Exec"), inp("geometry", "Geometry", emptyGeometryPin()),
        inp("name", "String", sv("")), inp("layer", "String", sv("")),
        inp("r", "Int", iv(0)), inp("g", "Int", iv(0)), inp("b", "Int", iv(0)),
      ],
      [outp("exec", "Exec")],
    ),
    spec(
      "output.curve_preview", "Curve Preview", "Output", false,
      "Executes: sends a curve to the viewport as a preview line.",
      [inp("exec", "Exec"), inp("curve", "Curve", emptyCurvePin())],
      [outp("exec", "Exec")],
    ),
    spec(
      "output.export_step", "Export STEP", "Output", false,
      "Executes: records a STEP export path in the evaluation result.",
      [inp("exec", "Exec"), inp("path", "String", sv(""))],
      [outp("exec", "Exec")],
    ),
    /* ================================================================= */
    /* R6-1e: the remaining Rust catalog nodes (exact-kernel-only pins   */
    /* such as NurbsCurve/NurbsSurface/Brep outputs are omitted; Brep    */
    /* inputs are accepted as tessellated Geometry in the browser).      */
    /* ================================================================= */
    /* ---- Math ---- */
    spec(
      "math.graph_mapper", "Graph Mapper", "Math", true,
      "Pure node remapping a float list through a normalized graph. Values are normalized to 0..1 by their own min/max, then mapped by kind and returned in graph units: bezier (cubic graph from (0,0) to (1,1) with lower handle (p0,0) and upper handle (p1,1); p0 = p1 = 0.5 is the identity), gaussian (bell exp(-((t - p0)^2) / (2 p1^2))), sine (sin(pi (p1 t + p0))) or power ((1 - |p1|) t^p0 + |p1| t). Unknown kinds warn and leave the values unchanged.",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("kind", "String", sv("bezier")),
        inp("p0", "Float", fv(0.5)),
        inp("p1", "Float", fv(0.5)),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    /* ---- Solid ---- */
    spec(
      "solid.chamfer_box", "Chamfer Box", "Solid", true,
      "Pure node creating a watertight architectural chamfered box: 6 inset flat faces, 12 crisp 45-degree edge chamfers and 8 triangular corner chamfers. bevel is clamped to at most 45% of the smallest dimension.",
      [
        inp("width", "Float", fv(2)),
        inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)),
        inp("bevel", "Float", fv(0.15)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.cylinder", "NURBS Cylinder", "Solid", true,
      "Pure node creating an exact rational NURBS cylinder solid (BrepSolid::cylinder) rising from a base point, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
      [
        inp("base", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(1)),
        inp("height", "Float", fv(2)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.sphere", "NURBS Sphere", "Solid", true,
      "Pure node creating an exact rational NURBS sphere solid (BrepSolid::sphere) at a center, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(1)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.torus", "NURBS Torus", "Solid", true,
      "Pure node creating an exact rational NURBS torus solid (BrepSolid::torus) around the Z axis through a center, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("major_radius", "Float", fv(6)),
        inp("minor_radius", "Float", fv(1.8)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.revolve", "NURBS Revolve", "Solid", true,
      "Pure node lifting a curve to a NurbsCurve and revolving it about an arbitrary axis (NurbsSurface::revolve), tessellated at u_steps x v_steps and emitting the exact single-face B-Rep alongside.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("axis_origin", "Vec3", vecPin(0, 0, 0)),
        inp("axis_dir", "Vec3", vecPin(0, 0, 1)),
        inp("angle_deg", "Float", fv(360)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.loft", "NURBS Loft", "Solid", true,
      "Native loft: exact open B-Rep and preview. chord_length uses chord-length stations for compatible translated open sections; default is uniform. polyline4_v1: linear U, smooth cubic V through four aligned horizontal convex closed polylines (translation and uniform scale only, up to 2:1). Samples override steps. For 129–144 corners set U to the corner count and V to 24.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
        inp("u_samples", "Int", iv(28)),
        inp("v_samples", "Int", iv(20)),
        inp("polyline4_v1", "Bool", bv(false)),
        inp("chord_length", "Bool", bv(false)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.sweep1", "NURBS Sweep1", "Solid", true,
      "Pure node lifting a rail and a profile curve to NurbsCurves and sweeping the profile along the rail (NurbsSurface::sweep1), tessellated at u_steps x v_steps and emitting the exact single-face B-Rep alongside.",
      [
        inp("rail", "Curve", emptyCurvePin()),
        inp("profile", "Curve", emptyCurvePin()),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.extrude", "NURBS Extrude", "Solid", true,
      "Pure node extruding a native curve along a direction. Certified closed planar profiles produce capped B-Reps; open curves produce sheets. Sampling counts remain display hints.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("direction", "Vec3", vecPin(0, 0, 1)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- Curve ---- */
    spec(
      "nurbs.curve_high_degree", "NURBS High-Degree Curve", "Curve", true,
      "Pure node building an exact rational NURBS curve of degree 1..7 from JSON control points and optional per-point weights (NurbsCurve::from_weighted_points), sampled back into a blueprint curve.",
      [
        inp("points_json", "String", sv("[[0,0,0],[2,0,3],[5,0,4],[8,0,0]]")),
        inp("weights_json", "String", sv("")),
        inp("degree", "Int", iv(3)),
        inp("closed", "Bool", bv(false)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.crv_2view", "NURBS Curve 2 View", "Curve", true,
      "Pure node combining a plan (XY) curve with an elevation curve into a single 3D curve (nurbs_crv_2view), sampled back into a blueprint curve.",
      [
        inp("plan_curve", "Curve", emptyCurvePin()),
        inp("elev_curve", "Curve", emptyCurvePin()),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.blend_curves", "NURBS Blend Curves", "Curve", true,
      "Pure node building a cubic (G1) or quintic (G2) blend from the end of c0 to the start of c1 (nurbs_blend_curves); bulge0/bulge1 scale the matched end tangents.",
      [
        inp("c0", "Curve", emptyCurvePin()),
        inp("c1", "Curve", emptyCurvePin()),
        inp("g2", "Bool", bv(false)),
        inp("bulge0", "Float", fv(1)),
        inp("bulge1", "Float", fv(1)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.rebuild_curve", "NURBS Rebuild Curve", "Curve", true,
      "Fit a native curve at the requested degree and control count using uniform arc-length resampling. Open inputs use the native endpoint-clamped Rebuild; closed inputs retain periodic fitting. Rebuild changes the curve shape in general; the Curve output retains the fitted NURBS.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("degree", "Int", iv(3)),
        inp("ctrl_count", "Int", iv(16)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "nurbs.perp_frames", "NURBS Perp Frames", "Curve", true,
      "Samples count equally spaced curve parameters, including both ends (not equal arc length), using rotation-minimizing frames. Origin points can drive Copy to Points; send unit tangent, normal and binormal lists to Vector Display.",
      [inp("curve", "Curve", emptyCurvePin()), inp("count", "Int", iv(16))],
      [
        outp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("tangents", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("normals", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("binormals", "Vec3List", { kind: "Vec3List", value: [] }),
      ],
    ),
    /* ---- Solid ---- */
    spec(
      "nurbs.sweep2", "NURBS Sweep2", "Solid", true,
      "Sweep a cross-section between two native rails. Zero thickness uses the open surface route; signed thickness closes a planar strip between native line or circular arc rails, preserving the curved boundaries and any variable width.",
      [
        inp("rail1", "Curve", emptyCurvePin()),
        inp("rail2", "Curve", emptyCurvePin()),
        inp("profiles", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(16)),
        inp("thickness", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.network_srf", "NURBS Network Surface", "Solid", true,
      "Pure node building a network surface through crossing u/v curve networks (NurbsSurface::network_srf), tessellated at u_samples x v_samples. thickness > 0 also builds an exact offset shell B-Rep.",
      [
        inp("u_curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("v_curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(16)),
        inp("thickness", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.blend_srf", "NURBS Blend Surface", "Solid", true,
      "Pure node blending two faces along matching edges (NurbsSurface::blend_srf): edges index 0=u_min, 1=u_max, 2=v_min, 3=v_max; g2 builds a quintic G2 ribbon. thickness > 0 also builds an exact offset shell B-Rep.",
      [
        inp("srf_a", "Geometry"),
        inp("srf_b", "Geometry"),
        inp("edge_a", "Int", iv(1)),
        inp("edge_b", "Int", iv(0)),
        inp("bulge", "Float", fv(1)),
        inp("g2", "Bool", bv(false)),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(16)),
        inp("thickness", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.planar_trimmed", "NURBS Planar Trimmed", "Solid", true,
      "Build an exact planar trimmed B-Rep from a native circle or closed planar line chain, with coplanar circular or polygonal holes. Zero thickness creates an open sheet; positive thickness extrudes opposite the boundary normal, negative along it; both create a closed solid.",
      [
        inp("outer_curve", "Curve", emptyCurvePin()),
        inp("holes", "CurveList", { kind: "CurveList", value: [] }),
        inp("thickness", "Float", fv(0)),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(24)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.trim_srf", "NURBS Trim Surface", "Solid", true,
      "Trim a native planar sheet by coplanar closed boundaries (retain existing holes), or trim a full native NURBS patch with explicit UV-space curves. With UV space enabled, x=u, y=v, z=0 in the native chart. Zero thickness retains an open sheet; signed nonzero thickness creates certified planar material only.",
      [
        inp("surface", "Brep"),
        inp("outer_curve", "Curve", emptyCurvePin()),
        inp("holes", "CurveList", { kind: "CurveList", value: [] }),
        inp("thickness", "Float", fv(0)),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(24)),
        inp("uv_space", "Bool", bv(false)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- Curve ---- */
    spec(
      "nurbs.project_curve", "NURBS Project Curve", "Curve", true,
      "Pure node pulling a curve onto a B-Rep face's surface (project_curve_to_surface_uv), emitting the on-surface NURBS curve and its sampled blueprint curve.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("surface", "Geometry"),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    /* ---- Wave Q-10: NURBS project / pull / extract iso curve ---- */
    spec(
      "curve.project_to_srf", "Project Curve to Surface", "Curve", true,
      "Pure node projecting a curve onto a surface along `direction` (default -Z): each resampled curve point is ray-cast onto the geometry mesh, falling back to the closest surface point when the ray misses (tomo_nurbs::nurbs_project_curve_to_surface).",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("direction", "Vec3", vecPin(0, 0, -1)),
        inp("samples", "Int", iv(32)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "curve.pull_to_srf", "Pull Curve to Surface", "Curve", true,
      "Pure node pulling a curve onto a surface: every resampled curve point is replaced by its closest point on the geometry mesh (tomo_nurbs::nurbs_pull_curve_to_surface).",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("samples", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.extract_isocurve", "Extract Iso Curve", "Curve", true,
      "Pure node extracting an isoparametric curve from a surface mesh: along u at fixed v when `is_u` is true, otherwise along v at fixed u, at normalized `param` (tomo_nurbs::nurbs_extract_isocurve).",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("is_u", "Bool", bv(true)),
        inp("param", "Float", fv(0.5)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    /* ---- Solid ---- */
    spec(
      "nurbs.offset_shell", "NURBS Offset Shell", "Solid", true,
      "Thicken a certified native planar sheet (including inner holes), a finite cylindrical or conical patch, or a complete hemispherical patch into a closed solid along its oriented normal. Connect a straight meridian Revolution for cylindrical and conical patches, or Extract Faces from a native sphere for a hemisphere. Positive thickness grows opposite the normal, negative along it; zero leaves the open sheet. Unsupported curved thickness is reported rather than replaced by a mesh.",
      [
        inp("brep", "Brep"),
        inp("thickness", "Float", fv(0.5)),
        inp("u_samples", "Int", iv(24)),
        inp("v_samples", "Int", iv(24)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "nurbs.split_surfaces", "Split Native Surfaces", "Solid", true,
      "Split a certified native NURBS patch and finite planar sheet in their common authored frame at the exact shared seam. Returns all four independent open sheets, lower and upper in each source chart; no caps are invented.",
      [inp("patch", "Geometry", emptyGeometryPin()), inp("plane", "Geometry", emptyGeometryPin())],
      [outp("patch_low", "Geometry", emptyGeometryPin()), outp("patch_high", "Geometry", emptyGeometryPin()),
       outp("plane_low", "Geometry", emptyGeometryPin()), outp("plane_high", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "panel.shell", "Panel Shell", "Solid", true,
      "Pure node lofting a curve list to a NURBS surface and building a thickened offset shell (tomo_nurbs::offset_surface_shell) of the given thickness; also emits the exact NURBS B-Rep of the shell.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("thickness", "Float", fv(0.6)),
        inp("u_divs", "Int", iv(32)),
        inp("v_divs", "Int", iv(24)),
        inp("degree_v", "Int", iv(3)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "panel.quad_grid", "Panel Quad Grid", "Solid", true,
      "Pure node panelizing a lofted NURBS surface into a quad mullion grid with optional inset glass (tomo_nurbs::panelize_quad_grid).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_divs", "Int", iv(12)),
        inp("v_divs", "Int", iv(8)),
        inp("frame_w", "Float", fv(0.18)),
        inp("frame_d", "Float", fv(0.25)),
        inp("inset_glass", "Bool", bv(true)),
      ],
      [
        outp("frames", "Geometry", emptyGeometryPin()),
        outp("glass", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "panel.diagrid", "Panel Diagrid", "Solid", true,
      "Pure node panelizing a lofted NURBS surface into a diamond diagrid with optional inset glass (tomo_nurbs::panelize_diagrid).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_divs", "Int", iv(14)),
        inp("v_divs", "Int", iv(10)),
        inp("strut_w", "Float", fv(0.22)),
        inp("strut_d", "Float", fv(0.32)),
        inp("inset_glass", "Bool", bv(true)),
      ],
      [
        outp("frames", "Geometry", emptyGeometryPin()),
        outp("glass", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "panel.diagrid_brep", "Panel Diagrid Brep", "Solid", true,
      "Native diagrid on bounded planar faces with polygonal or analytic circular/arc openings, or a full revolved surface. The planar grid clips complete glass panes and frame rails to the actual outer and inner trims in the face chart, preserving world placement. Circular rim rails are exact annular-sector solids, never chords. Nonzero inset supports polygon or full-circle rims. Separate closed frame and open glass outputs.",
      [
        inp("brep", "Geometry"),
        inp("u_divs", "Int", iv(10)),
        inp("v_divs", "Int", iv(10)),
        inp("strut_w", "Float", fv(0.12)),
        inp("strut_d", "Float", fv(0.18)),
        inp("inset_glass", "Float", fv(0.04)),
      ],
      [
        outp("frames", "Geometry", emptyGeometryPin()),
        outp("glass", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "panel.hex_grid", "Panel Hex Grid", "Solid", true,
      "Pure node panelizing a lofted NURBS surface into a hexagonal grid with optional inset glass (tomo_nurbs::panelize_hex_grid).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("u_divs", "Int", iv(12)),
        inp("v_divs", "Int", iv(8)),
        inp("frame_w", "Float", fv(0.2)),
        inp("frame_d", "Float", fv(0.28)),
        inp("inset_glass", "Bool", bv(true)),
      ],
      [
        outp("frames", "Geometry", emptyGeometryPin()),
        outp("glass", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "arch.curved_wall_opening", "Curved Wall Opening", "Solid", true,
      "Exact annular-sector wall with one radial through-opening. Angles are radians from +X; sill and head are heights above the wall base.",
      [
        inp("radius", "Float", fv(5)),
        inp("thickness", "Float", fv(1)),
        inp("height", "Float", fv(8)),
        inp("wall_angle_rad", "Float", fv(Math.PI / 2)),
        inp("opening_start_rad", "Float", fv(0.3)),
        inp("opening_end_rad", "Float", fv(0.8)),
        inp("sill", "Float", fv(2)),
        inp("head", "Float", fv(6)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.wall_openings", "Arch Wall Openings", "Solid", true,
      "Pure node creating a wall with rectangular door/window cutouts (tomo_geom::make_wall_with_openings). openings_csv is semicolon-separated x,z,w,h tuples; empty means a solid wall.",
      [
        inp("length", "Float", fv(10)),
        inp("thickness", "Float", fv(0.3)),
        inp("height", "Float", fv(3.2)),
        inp("openings_csv", "String", sv("1.5,0.9,2.0,1.5;5.5,0.0,1.2,2.2")),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.stair_flight", "Arch Stair Flight", "Solid", true,
      "Pure node creating a solid stepped stair flight rising along +Y and +Z (tomo_geom::make_stair_flight) from an origin.",
      [
        inp("width", "Float", fv(2.4)),
        inp("rise", "Float", fv(0.17)),
        inp("run", "Float", fv(0.3)),
        inp("steps", "Int", iv(16)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.extrude_profile", "Arch Extrude Profile", "Solid", true,
      "Pure node extruding a Vec3 list profile (projected to XY) along +Z (tomo_geom::make_extruded_profile).",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("height", "Float", fv(3)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "arch.level_stack", "Arch Level Stack", "Solid", true,
      "Pure node replicating a geometry translated by (0, 0, z) at each comma-separated elevation in levels_csv. Outputs the merged geometry (when merge is true) and the per-level geometry list.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("levels_csv", "String", sv("0,4.0,8.0,12.0")),
        inp("merge", "Bool", bv(true)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("list", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
    ),
    /* ---- SubD ---- */
    spec(
      "subd.box", "SubD Box", "SubD", true,
      "Pure node creating a Rhino-style SubD box centered at a point. smooth=true shows the Catmull-Clark subdivided limit surface at level; smooth=false shows the flat control cage.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("width", "Float", fv(2)),
        inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)),
        inp("level", "Int", iv(2)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.sphere", "SubD Sphere", "SubD", true,
      "Pure node creating a Rhino-style SubD sphere (quad-cube cage projected onto the sphere) at a center. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(1)),
        inp("level", "Int", iv(2)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.cylinder", "SubD Cylinder", "SubD", true,
      "Pure node creating a Rhino-style SubD cylinder rising from a base point. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
      [
        inp("base", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(1)),
        inp("height", "Float", fv(2)),
        inp("sides", "Int", iv(8)),
        inp("level", "Int", iv(2)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.torus", "SubD Torus", "SubD", true,
      "Pure node creating a Rhino-style SubD torus around the Z axis through a center. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("major_radius", "Float", fv(6)),
        inp("minor_radius", "Float", fv(1.8)),
        inp("u_segs", "Int", iv(8)),
        inp("v_segs", "Int", iv(6)),
        inp("level", "Int", iv(2)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.extrude_box", "SubD Extrude Box", "SubD", true,
      "Pure node extruding one face of a SubD box control cage along its normal by distance, shown as the smooth limit surface at level.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("width", "Float", fv(2)),
        inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)),
        inp("face_index", "Int", iv(0)),
        inp("distance", "Float", fv(1.5)),
        inp("level", "Int", iv(2)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.to_nurbs_box", "SubD To NURBS Box", "SubD", true,
      "Pure node converting a SubD box to NURBS: to_nurbs_patches() bicubic patches become NurbsSurfaces joined in a BrepSolid, tessellated at u_steps x v_steps per patch.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("width", "Float", fv(2)),
        inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)),
        inp("u_steps", "Int", iv(8)),
        inp("v_steps", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- Transform ---- */
    spec(
      "transform.color_pattern", "Color Pattern", "Transform", true,
      "Pure node cycling a semicolon-separated r,g,b palette over a geometry list: mesh idx gets palette[(idx / stride.max(1)) % palette.len()].",
      [
        inp("list", "GeometryList", { kind: "GeometryList", value: [] }),
        inp("palette_csv", "String", sv("204,62,52;226,182,52;46,98,168;58,138,88")),
        inp("stride", "Int", iv(1)),
      ],
      [outp("list", "GeometryList", { kind: "GeometryList", value: [] })],
    ),
    spec(
      "transform.orient", "Orient", "Transform", true,
      "Pure node orienting a geometry for a facade: rotate around X by tilt_deg, then around Z by facing_deg, then translate by origin.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("facing_deg", "Float", fv(0)),
        inp("tilt_deg", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- List ---- */
    spec(
      "list.domain_range", "Range from Domain", "List", true,
      "Divides an oriented domain into Steps equal segments, retaining both endpoints.",
      [inp("domain", "Interval", { kind: "Interval", value: { start: 0, end: 1 } }), inp("steps", "Int", iv(10))],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.range", "List Range", "List", true,
      "Pure node generating `count` evenly spaced floats from start to end, inclusive: values[i] = start + (end - start) * i / (count - 1). With count_is_steps, an integer number of steps adds one endpoint sample.",
      [
        inp("start", "Float", fv(0)),
        inp("end", "Float", fv(10)),
        inp("count", "Int", iv(5)),
        inp("count_is_steps", "Bool", bv(false)),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.series", "List Series", "List", true,
      "Pure node generating `count` floats by arithmetic progression: values[i] = start + step * i.",
      [
        inp("start", "Float", fv(0)),
        inp("step", "Float", fv(1)),
        inp("count", "Int", iv(5)),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.reverse_float", "Reverse Number List", "List", true,
      "Reverses an entire flat number list without slicing or inserting items.",
      [inp("values", "FloatList", { kind: "FloatList", value: [] })],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.length", "List Length", "List", true,
      "Pure node returning the number of elements in a float list.",
      [inp("values", "FloatList", { kind: "FloatList", value: [] })],
      [outp("count", "Int", iv(0))],
    ),
    spec(
      "list.get_float", "List Get Float", "List", true,
      "Pure node getting one float by index (negative indices count back from the end; out-of-range indices clamp to the nearest element).",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("index", "Int", iv(0)),
      ],
      [outp("value", "Float", fv(0))],
    ),
    spec(
      "list.remap", "List Remap", "List", true,
      "Pure node linearly remapping every element from [in_min, in_max] to [out_min, out_max].",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("in_min", "Float", fv(0)),
        inp("in_max", "Float", fv(1)),
        inp("out_min", "Float", fv(0)),
        inp("out_max", "Float", fv(1)),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.eval_expr", "List Eval Expr", "List", true,
      "Pure node evaluating a safe parametric expression per element. Variables: t/x (the element value), i (its index), n (list length), pi, e. Operators: + - * / % ^ (power, right-associative), parentheses, implicit multiplication (2t). Functions: sin cos tan asin acos atan atan2 abs sqrt exp ln log log10 floor ceil round sign pow min max clamp lerp. Unparseable expressions leave the list unchanged.",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("expr", "String", sv("t")),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "list.make_vec3", "List Make Vec3", "List", true,
      "Pure node zipping xs/ys/zs float lists into a Vec3 list. The result length is the longest input; a singleton broadcasts, a shorter non-empty list repeats its last element, and an empty list reads as zero.",
      [
        inp("xs", "FloatList", { kind: "FloatList", value: [] }),
        inp("ys", "FloatList", { kind: "FloatList", value: [] }),
        inp("zs", "FloatList", { kind: "FloatList", value: [] }),
      ],
      [outp("points", "Vec3List", { kind: "Vec3List", value: [] })],
    ),
    spec(
      "list.move_points", "Move Points", "List", true,
      "Translate points by vectors, matching flat lists by repeating the last shorter item.",
      [inp("points", "Vec3List", {kind:"Vec3List",value:[]}), inp("offset", "Vec3", vecPin(0,0,0))],
      [outp("points", "Vec3List", {kind:"Vec3List",value:[]})],
    ),
    spec(
      "list.cull_bool_points", "Cull Points by Pattern", "List", true,
      "Keep points in order using a repeating Boolean mask. Invert affects only this input.",
      [
        inp("points", "Vec3List", {kind:"Vec3List",value:[]}),
        inp("pattern", "BoolList", {kind:"BoolList",value:[]}),
        inp("invert", "Bool", bv(false)),
      ],
      [outp("points", "Vec3List", {kind:"Vec3List",value:[]})],
    ),
    spec(
      "list.curve_divide", "List Curve Divide", "List", true,
      "Divide a curve at equal arc lengths. Count is the number of points, or segments when selected; the TOMO point mode also returns normalized station fractions.",
      [inp("curve", "Curve", emptyCurvePin()), inp("count", "Int", iv(10)),
        inp("count_is_segments", "Bool", bv(false))],
      [
        outp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("params", "FloatList", { kind: "FloatList", value: [] }),
      ],
    ),
    spec(
      "list.beams_between", "List Beams Between", "List", true,
      "Build one rectangular beam per start and end point pair. The shorter list repeats its last point. Exact mode previews separate closed solids and bakes every member together.",
      [
        inp("starts", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("ends", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("width", "Float", fv(0.2)),
        inp("depth", "Float", fv(0.2)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "list.copy_to_points", "List Copy To Points", "List", true,
      "Copy every source member by each world-space displacement in Points. Exact mode preserves independent members; zero displacement keeps an original-position copy.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "list.loft_curve_list", "List Loft Curve List", "List", true,
      "Pure node lofting through every curve of a CurveList (e.g. the floor outlines of solid.loft_tower).",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("cap", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "list.polyline_from_points", "List Polyline From Points", "List", true,
      "Pure node building a polyline curve through a Vec3 list.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("closed", "Bool", bv(false)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "list.nurbs_from_points", "List Nurbs From Points", "List", true,
      "Pure node building a smooth cubic NURBS curve through a Vec3 list of control points.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("closed", "Bool", bv(false)),
        inp("samples", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "list.collect_curves", "List Collect Curves", "List", true,
      "Pure node concatenating list_a and list_b plus every wired non-empty curve in c0..c11, in order, into one CurveList. Ideal for feeding arbitrary cross-sections into nurbs.loft and panel.* nodes.",
      [
        inp("list_a", "CurveList", { kind: "CurveList", value: [] }),
        inp("list_b", "CurveList", { kind: "CurveList", value: [] }),
        inp("c0", "Curve", emptyCurvePin()),
        inp("c1", "Curve", emptyCurvePin()),
        inp("c2", "Curve", emptyCurvePin()),
        inp("c3", "Curve", emptyCurvePin()),
        inp("c4", "Curve", emptyCurvePin()),
        inp("c5", "Curve", emptyCurvePin()),
        inp("c6", "Curve", emptyCurvePin()),
        inp("c7", "Curve", emptyCurvePin()),
        inp("c8", "Curve", emptyCurvePin()),
        inp("c9", "Curve", emptyCurvePin()),
        inp("c10", "Curve", emptyCurvePin()),
        inp("c11", "Curve", emptyCurvePin()),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("count", "Int", iv(0)),
      ],
    ),
    spec(
      "list.collect_curves_dynamic", "List Collect Curves Dynamic", "List", true,
      "Pure node concatenating list_a and list_b plus every wired non-empty curve in c0..c7, in order, into one CurveList. A leaner list.collect_curves with eight extra single-curve pins for smaller panels.",
      [
        inp("list_a", "CurveList", { kind: "CurveList", value: [] }),
        inp("list_b", "CurveList", { kind: "CurveList", value: [] }),
        inp("c0", "Curve", emptyCurvePin()),
        inp("c1", "Curve", emptyCurvePin()),
        inp("c2", "Curve", emptyCurvePin()),
        inp("c3", "Curve", emptyCurvePin()),
        inp("c4", "Curve", emptyCurvePin()),
        inp("c5", "Curve", emptyCurvePin()),
        inp("c6", "Curve", emptyCurvePin()),
        inp("c7", "Curve", emptyCurvePin()),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    /* ================================================================= */
    /* Q-1B: 13 synced R6 Rust nodes (pins mirror                        */
    /* `crates/tomo-blueprint/src/catalog.rs`) + 32 new V9 nodes.    */
    /* Editing metadata is not a promise of exact preview support.     */
    /* ================================================================= */
    /* ---- R6 solid editing / primitives ---- */
    spec(
      "solid.fillet_edge", "Fillet Edge", "Solid", true,
      "Describes circular edge fillets of the specified radius. This saved node is not yet available for exact Blueprint preview.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("radius", "Float", fv(0.1)),
        inp("segments", "Int", iv(3)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.chamfer_edge", "Chamfer Edge", "Solid", true,
      "Describes chamfering sharp edges by the specified distance. This saved node is not yet available for exact Blueprint preview.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("distance", "Float", fv(0.1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.shell", "Shell", "Solid", true,
      "Pure node hollowing a supported solid inward at the given wall thickness in metres. Exact Rust mode uses a sealed native cavity without clamping thickness; legacy mesh evaluation remains a display approximation.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("thickness", "Float", fv(0.1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.boolean_split", "Boolean Split", "Solid", true,
      "Pure node splitting solid a by solid b into the part outside b and the part inside b. The two pieces partition a, and both keep a's color and PBR properties.",
      [
        inp("a", "Geometry", emptyGeometryPin()),
        inp("b", "Geometry", emptyGeometryPin()),
      ],
      [
        outp("outside", "Geometry", emptyGeometryPin()),
        outp("inside", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "solid.ellipsoid", "Ellipsoid", "Solid", true,
      "Create a closed rational NURBS ellipsoid at the center using three semi-axes.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("rx", "Float", fv(1)),
        inp("ry", "Float", fv(1)),
        inp("rz", "Float", fv(1)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(16)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.tcone", "Truncated Cone", "Solid", true,
      "Create a closed truncated cone along +Z; a zero top radius makes a cone.",
      [
        inp("base", "Vec3", vecPin(0, 0, 0)),
        inp("bottom_radius", "Float", fv(2)),
        inp("top_radius", "Float", fv(1)),
        inp("height", "Float", fv(4)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.pyramid", "Pyramid", "Solid", true,
      "Create a closed regular polygonal pyramid or frustum from a base center, side count, radii and height.",
      [
        inp("base", "Vec3", vecPin(0, 0, 0)),
        inp("sides", "Int", iv(4)),
        inp("radius", "Float", fv(2)),
        inp("height", "Float", fv(4)),
        inp("top_radius", "Float", fv(0)),
        inp("u_steps", "Int", iv(16)),
        inp("v_steps", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.tube", "Tube", "Solid", true,
      "Create a closed hollow cylinder along +Z from the base point. The inner radius must be smaller than the outer radius.",
      [
        inp("base", "Vec3", vecPin(0, 0, 0)),
        inp("outer_radius", "Float", fv(1)),
        inp("inner_radius", "Float", fv(0.5)),
        inp("height", "Float", fv(2)),
        inp("u_steps", "Int", iv(24)),
        inp("v_steps", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- R6 transforms ---- */
    spec(
      "transform.bend", "Bend", "Transform", true,
      "Pure node bending a geometry into a circular arc in the XY plane: the bend runs along +X from the bounding-box minimum, the neutral axis is the bounding-box centre line in Y, and angle_deg is spread over the X length.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("angle_deg", "Float", fv(90)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.taper", "Taper", "Transform", true,
      "Pure node tapering a geometry linearly along Z: the bounding-box bottom keeps its XY size while the top is scaled by top_scale about the vertical axis through the bounding-box centre.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("top_scale", "Float", fv(0.5)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.stretch", "Stretch", "Transform", true,
      "Pure node stretching a geometry along an axis by factor, anchored at origin: points on the plane through origin normal to axis stay fixed and points further along the axis move proportionally further.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("factor", "Float", fv(2)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("axis", "Vec3", vecPin(0, 0, 1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.shear", "Shear", "Transform", true,
      "Pure node shearing a geometry so X and Y offsets grow linearly with height above the bounding-box bottom: x' = x + shear_x*(z - z_min), y' = y + shear_y*(z - z_min); Z is unchanged.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("shear_x", "Float", fv(0.5)),
        inp("shear_y", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.cage_edit", "Cage Edit", "Transform", true,
      "Pure node deforming a geometry with a free-form (FFD) Bernstein lattice spanning origin to origin + size with per-axis degrees degree_x/y/z; displacements holds (dx+1)(dy+1)(dz+1) control offsets in X-major order. An empty displacement list is the identity; vertices outside the lattice are unchanged.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(-1, -1, -1)),
        inp("size", "Vec3", vecPin(2, 2, 2)),
        inp("degree_x", "Int", iv(1)),
        inp("degree_y", "Int", iv(1)),
        inp("degree_z", "Int", iv(1)),
        inp("displacements", "Vec3List", { kind: "Vec3List", value: [] }),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- V9 curves ---- */
    spec("curve.catenary", "Catenary", "Curve", true,
      "Native spline approximation with sampled 1 mm error target. Sag mode uses from/to/sag; length mode uses origin/end/arc length. Legacy Web sag preserves its historical vertical direction and 1 mm minimum. Not structural analysis.",
      [inp("mode", "String", {kind:"String",value:"sag"}), inp("from","Vec3",vecPin(-5,0,0)),inp("to","Vec3",vecPin(5,0,0)),inp("sag","Float",fv(2)),inp("samples","Int",iv(33)),inp("origin","Vec3",vecPin(0,0,0)),inp("end","Vec3",vecPin(10,0,0)),inp("length","Float",fv(12)),inp("count","Int",iv(32))],
      [outp("curve","Curve",emptyCurvePin())]),
    spec("curve.parabola", "Parabola", "Curve", true,
      "Exact quadratic parabola. Span mode: baseline center, axis, up, span and signed rise. Focus mode: vertex origin, focus center and half span length.",
      [inp("mode","String",{kind:"String",value:"span"}),inp("center","Vec3"),inp("axis","Vec3",vecPin(1,0,0)),inp("up","Vec3",vecPin(0,0,1)),inp("span","Float",fv(10)),inp("height","Float",fv(3)),inp("samples","Int",iv(33)),inp("origin","Vec3",vecPin(0,0,0)),inp("length","Float",fv(5)),inp("count","Int",iv(32))],
      [outp("curve","Curve",emptyCurvePin())]),
    spec("curve.hyperbola", "Hyperbola", "Curve", true,
      "Exact finite rational quadratic hyperbola branch. Axes mode: center, axis, up, semi-axes a/b, dimensionless extent. XY mode preserves Rust radius/height/length.",
      [inp("mode","String",{kind:"String",value:"axes"}),inp("center","Vec3",vecPin(0,0,0)),inp("axis","Vec3",vecPin(1,0,0)),inp("up","Vec3",vecPin(0,0,1)),inp("a","Float",fv(2)),inp("b","Float",fv(1.5)),inp("extent","Float",fv(1.6)),inp("samples","Int",iv(33)),inp("radius","Float",fv(3)),inp("height","Float",fv(2)),inp("length","Float",fv(1)),inp("count","Int",iv(32))],
      [outp("curve","Curve",emptyCurvePin())]),
    spec(
      "curve.elmo_rebuild", "ELMO Rebuild", "Curve", true,
      "Pure node rebuilding a curve at `ctrl_count` arc-length-spaced control points, fairing them (`degree` passes) and resampling `samples` points with Catmull-Rom interpolation.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("degree", "Int", iv(3)),
        inp("ctrl_count", "Int", iv(16)),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.inflate", "Inflate Curve", "Curve", true,
      "Pure node inflating a curve outward by `amount` along its planar left-hand normals (flipped inward for closed loops so the result always grows away from the centroid).",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("amount", "Float", fv(0.5)),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.stretch", "Stretch Curve", "Curve", true,
      "Pure node stretching a curve along `axis` by `factor`, anchored at `origin`: points on the plane through origin normal to axis stay fixed.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("factor", "Float", fv(1.5)),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("axis", "Vec3", vecPin(1, 0, 0)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.fillet_corners", "Fillet Curve Corners", "Curve", true,
      "Round an authored open or closed linear polyline at the requested radius, retaining true native rational circular arcs and straight spans. Overlapping fillets are rejected rather than reducing the radius. Samples is a legacy display compatibility input and does not control native geometry.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("radius", "Float", fv(0.5)),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.sub_curve", "Sub Curve", "Curve", true,
      "Restrict an authored curve to fractions t0 and t1 of its original parameter domain (0 to 1, not arc-length fractions). Native line and circle/arc trims remain analytic; spatial NURBS retain their exact restricted knot and control representation. Legacy samples affect display only.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("t0", "Float", fv(0)),
        inp("t1", "Float", fv(1)),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.offset_normal", "Offset Normal", "Curve", true,
      "Pure node offsetting a curve by `distance` along its 3D surface normal (binormal = tangent x normal hint, normal = binormal x tangent).",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("distance", "Float", fv(0.5)),
        inp("normal", "Vec3", vecPin(0, 0, 1)),
        inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.gcon", "GCon Fair Curve", "Curve", true,
      "Pure node fairing a curve toward G2 continuity (fairness 0..1 controls Laplacian passes, endpoints preserved for open curves) and reporting its polyline length.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("samples", "Int", iv(48)),
        inp("fairness", "Float", fv(0.5)),
      ],
      [
        outp("curve", "Curve", emptyCurvePin()),
        outp("length", "Float", fv(0)),
      ],
    ),
    /* ---- V9 solid / surface ---- */
    spec(
      "solid.dev_loft", "Developable Loft", "Solid", true,
      "Pure node lofting through a curve list (arc-length resampled to a common count) into a developable surface, with optional end caps for closed sections.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("cap", "Bool", bv(true)),
        inp("samples", "Int", iv(32)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.drape", "Drape", "Solid", true,
      "Pure node draping a geometry onto the sinusoidal ground surface z = plane_z + amplitude*sin(2*pi*x/wavelength)*cos(2*pi*y/wavelength).",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("plane_z", "Float", fv(0)),
        inp("amplitude", "Float", fv(1)),
        inp("wavelength", "Float", fv(6)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.paraboloid", "Paraboloid Solid", "Solid", true,
      "Create a closed paraboloid along +Z from the base point, radius and height.",
      [inp("origin", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(3)), inp("height", "Float", fv(4))],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.truncated_pyramid", "Truncated Pyramid", "Solid", true,
      "Create a closed regular truncated pyramid. Count is the side count; Distance is the top radius.",
      [
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(3)), inp("height", "Float", fv(4)),
        inp("count", "Int", iv(4)), inp("distance", "Float", fv(1.5)), inp("rotation_deg", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.ribbon", "Ribbon", "Solid", true,
      "Pure node sweeping a flat ribbon of the given `width` and `thickness` along a curve, oriented against the `up` hint.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("width", "Float", fv(1)),
        inp("thickness", "Float", fv(0.05)),
        inp("up", "Vec3", vecPin(0, 0, 1)),
        inp("samples", "Int", iv(32)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.tween_surfaces", "Tween Surfaces", "Solid", true,
      "Pure node tweening between two surfaces by t in [0,1]: per-vertex interpolation when both meshes share topology, otherwise rank-paired welded interpolation.",
      [
        inp("geometry_a", "Geometry", emptyGeometryPin()),
        inp("geometry_b", "Geometry", emptyGeometryPin()),
        inp("t", "Float", fv(0.5)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.variable_offset_srf", "Variable Offset Surface", "Solid", true,
      "Pure node offsetting a surface along its vertex normals by thickness*(1 + variation*sin(position/wavelength)) — a smoothly varying wall thickness.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("thickness", "Float", fv(0.5)),
        inp("variation", "Float", fv(0.5)),
        inp("wavelength", "Float", fv(4)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.extrude_srf", "Extrude Surface", "Solid", true,
      "Pure node extruding a curve surface-style along `direction` in `steps` bands (an open swept surface, not a capped solid).",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("direction", "Vec3", vecPin(0, 0, 4)),
        inp("steps", "Int", iv(8)),
        inp("samples", "Int", iv(32)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- V9 SubD ---- */
    spec(
      "subd.multipipe", "SubD MultiPipe", "SubD", true,
      "Pure node sweeping circular pipes of `radius` along every curve of a CurveList and stitching them into one SubD cage, shown subdivided at `level`.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("radius", "Float", fv(0.8)),
        inp("radial_segments", "Int", iv(8)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.loft", "SubD Loft", "SubD", true,
      "Pure node lofting a SubD cage through a list of section curves, shown subdivided at `level`.",
      [
        inp("curves", "CurveList", { kind: "CurveList", value: [] }),
        inp("closed", "Bool", bv(true)),
        inp("cap", "Bool", bv(true)),
        inp("segments", "Int", iv(8)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.sweep1", "SubD Sweep1", "SubD", true,
      "Pure node sweeping a profile curve along a rail curve into a SubD cage (a circular profile of `radius` is used when the profile is empty), shown subdivided at `level`.",
      [
        inp("rail", "Curve", emptyCurvePin()),
        inp("profile", "Curve", emptyCurvePin()),
        inp("radius", "Float", fv(1)),
        inp("cap", "Bool", bv(true)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.sweep2", "SubD Sweep2", "SubD", true,
      "Pure node sweeping a profile between two rails: at each station the profile is scaled to the rail separation and framed by the rail direction and path tangent.",
      [
        inp("rail1", "Curve", emptyCurvePin()),
        inp("rail2", "Curve", emptyCurvePin()),
        inp("profile", "Curve", emptyCurvePin()),
        inp("path_segments", "Int", iv(8)),
        inp("profile_segments", "Int", iv(8)),
        inp("cap", "Bool", bv(true)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.radiate", "SubD Radiate", "SubD", true,
      "Pure node creating a radiating SubD cage: `rings` concentric twisting rings rising `height_per_ring` each from `center` out to `radius`.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(5)),
        inp("rings", "Int", iv(4)),
        inp("sides", "Int", iv(8)),
        inp("height_per_ring", "Float", fv(1)),
        inp("twist_deg", "Float", fv(0)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "subd.quad_remesh", "SubD Quad Remesh", "SubD", true,
      "Pure node remeshing a triangle mesh into a quad SubD cage targeting `target_faces` faces (triangle pairing + quad subdivision), shown subdivided at `level`.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("target_faces", "Int", iv(200)),
        inp("level", "Int", iv(1)),
        inp("smooth", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    /* ---- V9 mesh / drafting / analysis ---- */
    spec(
      "solid.shrink_wrap", "Shrink Wrap", "Solid", true,
      "Pure node wrapping a tight watertight voxel surface around a geometry at `edge_length` resolution, grown/shrunk by `offset` (Rhino 8 ShrinkWrap).",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("edge_length", "Float", fv(0.5)),
        inp("offset", "Float", fv(0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "curve.make2d", "Make 2D", "Curve", true,
      "Pure node projecting a geometry plus its silhouette/section edges into 2D drawing curves for a named view (top/front/right/perspective/4view), optionally including hidden lines.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("view", "String", sv("top")),
        inp("include_hidden", "Bool", bv(false)),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("curve", "Curve", emptyCurvePin()),
        outp("visible_count", "Int", iv(0)),
        outp("hidden_count", "Int", iv(0)),
      ],
    ),
    spec(
      "curve.section", "Section Curves", "Curve", true,
      "Pure node intersecting a geometry with a plane (origin + normal) and chaining the cut segments into section curves.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("normal", "Vec3", vecPin(0, 0, 1)),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("curve", "Curve", emptyCurvePin()),
      ],
    ),
    spec(
      "curve.contour", "Contour Curves", "Curve", true,
      "Pure node slicing a geometry with parallel planes along `normal` every `spacing` and chaining each slice into contour curves.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("spacing", "Float", fv(0.5)),
        inp("normal", "Vec3", vecPin(0, 0, 1)),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("curve", "Curve", emptyCurvePin()),
      ],
    ),
    spec(
      "transform.maelstrom", "Maelstrom", "Transform", true,
      "Pure node swirling a geometry around the Z axis through `center`: rotation angle_deg*strength falls off exponentially with radius, with a slight lift toward the vortex core.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("angle_deg", "Float", fv(360)),
        inp("strength", "Float", fv(1)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.soft_move", "Soft Move", "Transform", true,
      "Pure node softly moving a geometry: vertices within `radius` of `center` are displaced by `offset` scaled by a cosine falloff raised to `falloff`.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("offset", "Vec3", vecPin(0, 0, 2)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(5)),
        inp("falloff", "Float", fv(1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "math.clash_detect", "Clash Detect", "Math", true,
      "Pure node detecting clashes between two geometries: triangle-triangle intersection count, bounding-box overlap volume and minimum vertex-to-surface distance.",
      [
        inp("a", "Geometry", emptyGeometryPin()),
        inp("b", "Geometry", emptyGeometryPin()),
      ],
      [
        outp("clash", "Bool", bv(false)),
        outp("intersections", "Int", iv(0)),
        outp("count", "Int", iv(0)),
        outp("min_distance", "Float", fv(0)),
        outp("distance", "Float", fv(0)),
        outp("overlap_volume", "Float", fv(0)),
        outp("volume", "Float", fv(0)),
      ],
    ),
    spec(
      "math.hydrostatics", "Hydrostatics", "Math", true,
      "Pure node computing hydrostatic properties of a (watertight) geometry at `waterline_z`: total and submerged volumes (triangles clipped below the waterplane plus a cap fan), displacement for the given density, draft, wetted/surface area and centre of buoyancy.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("waterline_z", "Float", fv(0)),
        inp("density", "Float", fv(1)),
      ],
      [
        outp("volume", "Float", fv(0)),
        outp("submerged_volume", "Float", fv(0)),
        outp("displacement", "Float", fv(0)),
        outp("buoyancy", "Float", fv(0)),
        outp("draft", "Float", fv(0)),
        outp("wetted_area", "Float", fv(0)),
        outp("surface_area", "Float", fv(0)),
        outp("center_of_buoyancy_z", "Float", fv(0)),
        outp("waterline_z", "Float", fv(0)),
      ],
    ),
    /* ---- Output ---- */
    spec(
      "output.nurbs_brep", "NURBS B-Rep Output", "Output", false,
      "Executes: sends exact B-Rep solids to the viewport (and the evaluation result), keeping them as true NURBS for STEP export rather than flattening to a mesh, with a name, layer, RGB color, opacity, roughness and metalness.",
      [
        inp("exec", "Exec"),
        inp("brep", "Geometry"),
        inp("name", "String", sv("")),
        inp("layer", "String", sv("")),
        inp("r", "Int", iv(0)),
        inp("g", "Int", iv(0)),
        inp("b", "Int", iv(0)),
        inp("opacity", "Float", fv(-1)),
        inp("roughness", "Float", fv(-1)),
        inp("metalness", "Float", fv(-1)),
      ],
      [outp("exec", "Exec")],
    ),
    /* ---- Q-13A (184 nodes): NURBS surface-surface intersect / unroll / contour ---- */
    spec(
      "curve.srf_srf_intersect", "Surface-Surface Intersect", "Curve", true,
      "Pure node computing the intersection curves between two surfaces (tomo_nurbs::nurbs_surface_surface_intersect): triangle-triangle intersection segments chained into curves lying on both surfaces, within `tolerance`.",
      [
        inp("geometry_a", "Geometry", emptyGeometryPin()),
        inp("geometry_b", "Geometry", emptyGeometryPin()),
        inp("tolerance", "Float", fv(0.01)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "solid.unroll_srf", "Unroll Surface", "Solid", true,
      "Pure node unrolling a developable surface onto the z = 0 plane (tomo_nurbs::nurbs_unroll_developable): isometric per-triangle unfolding preserving area, with a relative `distortion` measure. `samples_u`/`samples_v` accepted for parity with the exact-kernel node.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("samples_u", "Int", iv(16)),
        inp("samples_v", "Int", iv(8)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin()), outp("distortion", "Float", fv(0))],
    ),
    spec(
      "curve.nurbs_contour", "NURBS Contour", "Curve", true,
      "Pure node contouring a surface with parallel planes through `origin` along `normal` every `spacing` (tomo_nurbs::nurbs_contour_surface), producing curves lying on the surface.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("normal", "Vec3", vecPin(0, 0, 1)),
        inp("spacing", "Float", fv(1)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    /* ---- Q-14B (187 nodes): B-Rep mass props / plane split / surface curvature ---- */
    spec(
      "math.brep_mass_props", "BRep Mass Properties", "Math", true,
      "Read-only native B-Rep quantities: area (m²), volume (m³), world centroid (m) and mass (kg) using density (kg/m³). Scalar outputs require a supported numerical result. Certified intervals and unavailable quantities remain explicit; changing density changes only mass.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("density", "Float", fv(1)),
      ],
      [
        outp("volume", "Float"),
        outp("surface_area", "Float"),
        outp("area", "Float"),
        outp("centroid", "Vec3"),
        outp("center_of_mass", "Vec3"),
        outp("center", "Vec3"),
        outp("mass", "Float"),
      ],
    ),
    spec(
      "solid.brep_split_plane", "BRep Split by Plane", "Solid", true,
      "Split a supported native solid or open planar sheet at the authored plane through origin with the given normal. A sheet remains open and retains untouched holes and opens transverse circular hole cuts into true arc notches. Front is positive, back negative; closed-source halves are certified closed material when Cap is true. Local Frame interprets origin and normal directly in source body coordinates. An unsupported uncapped request does not substitute display geometry.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("normal", "Vec3", vecPin(0, 0, 1)),
        inp("cap", "Bool", bv(true)),
        inpNamed("local_frame", "Bool", "Local Frame", bv(false)),
      ],
      [
        outp("front", "Geometry", emptyGeometryPin()),
        outp("back", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.srf_curvature", "Surface Curvature", "Math", true,
      "Pure node sampling point, unit normal, Gaussian and mean curvature (plus principal curvatures k1/k2) of a surface geometry at normalized (u, v), estimated by a local quadratic fit to the nearest mesh vertices.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("u", "Float", fv(0.5)),
        inp("v", "Float", fv(0.5)),
      ],
      [
        outp("point", "Vec3", vecPin(0, 0, 0)),
        outp("normal", "Vec3", vecPin(0, 0, 1)),
        outp("gaussian", "Float", fv(0)),
        outp("mean", "Float", fv(0)),
        outp("gaussian_curvature", "Float", fv(0)),
        outp("mean_curvature", "Float", fv(0)),
        outp("k1", "Float", fv(0)),
        outp("k2", "Float", fv(0)),
      ],
    ),
    /* ---- Q-15B (200 nodes): parametric architecture (Spec Q-15A parity) ---- */
    spec(
      "curve.voronoi_2d", "Voronoi 2D", "Curve", true,
      "Pure node computing the 2D Voronoi diagram of `sites` clipped to the bounds rectangle (bounds_min/bounds_max, z taken from bounds_min.z): one closed polygon curve per site, by successive perpendicular-bisector half-plane clipping. Empty sites fall back to a deterministic 3x3 grid inside the bounds.",
      [
        inp("sites", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("bounds_min", "Vec3", vecPin(-10, -10, 0)),
        inp("bounds_max", "Vec3", vecPin(10, 10, 0)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "solid.delaunay_mesh", "Delaunay Mesh", "Solid", true,
      "Pure node triangulating `points` with a Bowyer-Watson Delaunay triangulation in XY (z preserved from the input points) into one mesh. Fewer than three points fall back to a default ring of points so the node is never empty.",
      [inp("points", "Vec3List", { kind: "Vec3List", value: [] })],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.convex_hull_3d", "Convex Hull 3D", "Solid", true,
      "Pure node building the 3D convex hull of `points`: every supporting plane of the point set is found, its on-plane points are sorted angularly and fan-triangulated into outward-oriented faces. Fewer than four points fall back to a default tetrahedron.",
      [inp("points", "Vec3List", { kind: "Vec3List", value: [] })],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.diagrid_frame", "Diagrid Frame", "Solid", true,
      "Pure node building a tapered cylindrical diagrid frame: diamond lattice nodes on rings from radius_bottom at z=0 to radius_top at z=height, connected by cylindrical struts of `member_radius` in both diagonal directions plus ring chords.",
      [
        inp("radius_bottom", "Float", fv(8)),
        inp("radius_top", "Float", fv(5)),
        inp("height", "Float", fv(30)),
        inp("u_divisions", "Int", iv(12)),
        inp("v_divisions", "Int", iv(6)),
        inp("member_radius", "Float", fv(0.25)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.waffle_ribs", "Waffle Ribs", "Solid", true,
      "Pure node building a waffle rib grid under a mesh surface: nx ribs follow x-gridlines and ny ribs follow y-gridlines across the mesh bounds, each rib wall hanging from the ray-cast top surface down to the bounding-box bottom with the given `thickness`.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("nx", "Int", iv(5)),
        inp("ny", "Int", iv(5)),
        inp("thickness", "Float", fv(0.15)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "math.attractor_field", "Attractor Field", "Math", true,
      "Pure node evaluating an attractor field: each point gets a weight from its nearest attractor, linearly falling off from max_val at distance 0 to min_val at `radius` (clamped beyond).",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("attractors", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("radius", "Float", fv(10)),
        inp("min_val", "Float", fv(0)),
        inp("max_val", "Float", fv(1)),
      ],
      [outp("values", "FloatList", { kind: "FloatList", value: [] })],
    ),
    spec(
      "solid.geodesic_dome", "Geodesic Dome", "Solid", true,
      "Pure node creating a geodesic dome: an icosahedron subdivided `frequency` times (1..5, vertex-projected onto the sphere) at a center with the given radius.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("radius", "Float", fv(6)),
        inp("frequency", "Int", iv(2)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "curve.hex_grid", "Hex Grid", "Curve", true,
      "Pure node creating a hexagonal tiling of closed hexagon curves: cols x rows pointy-top hexagons of the given `radius` (center-to-vertex) starting at `origin`, with alternating rows offset by half a cell.",
      [
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("cols", "Int", iv(4)),
        inp("rows", "Int", iv(3)),
        inp("radius", "Float", fv(1)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "solid.spiral_stair", "Spiral Stair", "Solid", true,
      "Pure node creating a spiral stair: `steps` annular tread wedges between inner_radius and outer_radius winding `turns` around `center` while rising `height`, each tread a capped sector prism.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("inner_radius", "Float", fv(1)),
        inp("outer_radius", "Float", fv(4)),
        inp("height", "Float", fv(6)),
        inp("turns", "Float", fv(1)),
        inp("steps", "Int", iv(18)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.voxel_massing", "Voxel Massing", "Solid", true,
      "Pure node voxel-remeshing a mesh into massing cubes of `voxel_size`: every bounding-box cell whose centre or corners lie inside the source solid (ray-parity point-in-mesh test) becomes one cube, merged into a single geometry.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("voxel_size", "Float", fv(1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "math.solar_incidence", "Solar Incidence", "Math", true,
      "Pure node analysing solar incidence per face: for each triangle, the cosine between its outward normal and `sun_dir` (direction toward the sun), clamped to [0, 1] along with the mean incidence over all faces.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("sun_dir", "Vec3", vecPin(0.5, -0.5, 1)),
      ],
      [
        outp("incidences", "FloatList", { kind: "FloatList", value: [] }),
        outp("values", "FloatList", { kind: "FloatList", value: [] }),
        outp("average", "Float", fv(0)),
      ],
    ),
    spec(
      "curve.mesh_short_path", "Mesh Shortest Path", "Curve", true,
      "Pure node finding the shortest path along welded mesh edges (Dijkstra over the face-edge graph, edge weight = 3D length) between welded vertices `start_vertex` and `end_vertex` (indices into the deduplicated vertex list in first-appearance order), emitted as a polyline curve.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("start_vertex", "Int", iv(0)),
        inp("end_vertex", "Int", iv(1)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.isolines_2d", "Isolines 2D", "Curve", true,
      "Pure node extracting marching-squares isolines at `level` from a row-major cols x rows field of `values` over the bounds rectangle (bounds_min/bounds_max), chaining the cell segments into curves.",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("cols", "Int", iv(5)),
        inp("rows", "Int", iv(5)),
        inp("bounds_min", "Vec3", vecPin(0, 0, 0)),
        inp("bounds_max", "Vec3", vecPin(10, 10, 0)),
        inp("level", "Float", fv(0.5)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    /* ---- Q-19B (205 nodes): 2D curve booleans / miter offset / section props / shadow / code stair ---- */
    spec(
      "curve.boolean_2d", "Curve Boolean 2D", "Curve", true,
      "Pure node computing a 2D polygon boolean (`union`, `intersection` or `difference`) of the XY projections of `curve_a` and `curve_b` (Greiner-Hormann over the closed rings), emitted as a CurveList.",
      [
        inp("curve_a", "Curve", emptyCurvePin()),
        inp("curve_b", "Curve", emptyCurvePin()),
        inp("operation", "String", sv("union")),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "curve.offset_2d_miter", "Offset 2D Miter", "Curve", true,
      "Pure node offsetting a planar curve by `distance` along its left-hand 2D normals, joining offset segments at each vertex with a miter point clamped by `miter_limit` (times |distance|); longer miters fall back to a bevel join.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("distance", "Float", fv(0.5)),
        inp("miter_limit", "Float", fv(4.0)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "math.section_props_2d", "2D Section Properties", "Math", true,
      "Pure node computing 2D section properties of the polygon enclosed by `curve` (XY): shoelace area and perimeter, polygon centroid, centroidal second moments ixx/iyy and section moduli about the X and Y centroidal axes.",
      [inp("curve", "Curve", emptyCurvePin())],
      [
        outp("area", "Float", fv(0)),
        outp("perimeter", "Float", fv(0)),
        outp("centroid", "Vec3", vecPin(0, 0, 0)),
        outp("ixx", "Float", fv(0)),
        outp("iyy", "Float", fv(0)),
        outp("section_modulus_x", "Float", fv(0)),
        outp("section_modulus_y", "Float", fv(0)),
      ],
    ),
    spec(
      "curve.shadow_footprint", "Shadow Footprint", "Curve", true,
      "Pure node projecting a `geometry` along `-sun_dir` onto the ground plane z = `ground_z`: emits the convex-hull footprint outline curve(s) on the ground and the footprint `area`.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("sun_dir", "Vec3", vecPin(0.5, -0.5, 1.0)),
        inp("ground_z", "Float", fv(0.0)),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("area", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.code_stair_run", "Code-Checked Stair Run", "Solid", true,
      "Pure node building a straight code-checked stair run: `steps` solid treads of `rise` each with `tread` going and a final `landing_depth` landing, `width` wide. Also outputs the Blondel value (2*rise + tread) and whether the run passes common residential code limits (rise, tread, Blondel, width).",
      [
        inp("width", "Float", fv(1.2)),
        inp("rise", "Float", fv(0.17)),
        inp("tread", "Float", fv(0.29)),
        inp("steps", "Int", iv(12)),
        inp("landing_depth", "Float", fv(1.5)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("blondel", "Float", fv(0)),
        outp("compliant", "Bool", bv(false)),
      ],
    ),
    /* ---- Q-20B (212 nodes): Grasshopper list operators + solar position ---- */
    spec(
      "list.cull_pattern", "Cull Pattern", "List", true,
      "Pure node keeping the points (and any parallel values at the same indices) whose repeating boolean `pattern` entry is true (`1,0` keeps indices 0, 2, 4, ...). Also outputs the kept `count`.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("pattern", "String", sv("1,0")),
      ],
      [
        outp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("values", "FloatList", { kind: "FloatList", value: [] }),
        outp("count", "Int", iv(0)),
      ],
    ),
    spec(
      "list.dispatch", "Dispatch List", "List", true,
      "Pure node splitting `points` into `list_a` (repeating boolean `pattern` entry true) and `list_b` (entry false), preserving order within each list.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("pattern", "String", sv("1,0")),
      ],
      [
        outp("list_a", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("list_b", "Vec3List", { kind: "Vec3List", value: [] }),
      ],
    ),
    spec(
      "list.shift", "Shift List", "List", true,
      "Pure node shifting `points` by `offset` positions (the window starts `offset` items along the list): positive offsets rotate left, negative offsets rotate right. With `wrap` the list rotates cyclically; without it the shifted-out items are dropped.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("offset", "Int", iv(1)),
        inp("wrap", "Bool", bv(true)),
      ],
      [outp("points", "Vec3List", { kind: "Vec3List", value: [] })],
    ),
    spec(
      "list.weave", "Weave Lists", "List", true,
      "Pure node weaving `list_a` and `list_b` following the repeating index `pattern` (`0` takes the next list_a item, any non-zero the next list_b item; an exhausted list's slots take the other list's next item, so every item appears once).",
      [
        inp("list_a", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("list_b", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("pattern", "String", sv("0,1")),
      ],
      [outp("points", "Vec3List", { kind: "Vec3List", value: [] })],
    ),
    spec(
      "list.jitter", "Jitter List", "List", true,
      "Pure node deterministically reordering `points` (and any parallel `values`) by the key i + strength * N * rand_i, with rand_i in [-0.5, 0.5) from a seeded xorshift64 stream: strength 0 keeps the order, larger strengths shuffle more. Same seed always reproduces the same order.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("strength", "Float", fv(0.5)),
        inp("seed", "Int", iv(42)),
      ],
      [
        outp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("values", "FloatList", { kind: "FloatList", value: [] }),
      ],
    ),
    spec(
      "list.sub_list", "SubList / Reverse", "List", true,
      "Pure node taking the half-open slice points[start..end] (indices clamped to the list) and reversing it when `reverse` is true. Also outputs the resulting `count`.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("start", "Int", iv(0)),
        inp("end", "Int", iv(4)),
        inp("reverse", "Bool", bv(false)),
      ],
      [
        outp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        outp("count", "Int", iv(0)),
      ],
    ),
    spec(
      "math.sun_position", "Solar Position", "Math", true,
      "Pure node computing the astronomical solar position (tomo_geom::compute_solar_position): declination 23.44*sin((360/365)*(dayOfYear-81)), altitude from sin(phi)sin(delta)+cos(phi)cos(delta)cos(H), azimuth clockwise from North. `sun_dir` points toward the sun (+Y=North, +X=East, +Z=Up) rotated by `north_angle`; `daylight_hours` comes from cos(H0) = -tan(phi)tan(delta).",
      [
        inp("latitude", "Float", fv(39.9)),
        inp("month", "Int", iv(6)),
        inp("day", "Int", iv(21)),
        inp("hour", "Float", fv(12.0)),
        inp("north_angle", "Float", fv(0.0)),
      ],
      [
        outp("sun_dir", "Vec3", vecPin(0, 0, 1)),
        outp("azimuth", "Float", fv(0)),
        outp("altitude", "Float", fv(0)),
        outp("daylight_hours", "Float", fv(0)),
      ],
    ),
    /* ---- Q-21B (220 nodes): form-finding & spatial analysis (Spec Q-21A parity) ---- */
    spec(
      "solid.minimal_surface", "TPMS Minimal Surface", "Solid", true,
      "Pure node creating a TPMS minimal-surface isosurface (gyroid / Schwarz-P / Schwarz-D, `kind`) inside a cube of `size` centred on the origin via marching tetrahedra over a `resolution` grid at `iso_level`. Unknown kinds fall back to gyroid.",
      [
        inp("kind", "String", sv("gyroid")),
        inp("size", "Float", fv(8.0)),
        inp("periods", "Float", fv(1.5)),
        inp("resolution", "Int", iv(10)),
        inp("iso_level", "Float", fv(0.0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.tensile_membrane", "Tensile Membrane", "Solid", true,
      "Legacy compatibility node retaining membrane parameters; no exact Blueprint preview. Use Grid Mesh Particles, Mesh Topology, native goals and Form-Finding Solver with Mesh Display for an editable particle-membrane workflow.",
      [
        inp("width", "Float", fv(12.0)),
        inp("depth", "Float", fv(10.0)),
        inp("nx", "Int", iv(12)),
        inp("ny", "Int", iv(10)),
        inp("high_z", "Float", fv(5.0)),
        inp("low_z", "Float", fv(1.0)),
        inp("load_z", "Float", fv(-0.08)),
        inp("iterations", "Int", iv(40)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.space_frame", "Space Frame Truss", "Solid", true,
      "Pure node creating a double-layer space-frame truss: `width` x `depth` top grid and offset bottom grid separated by `depth_z`, joined by pyramidal diagonal struts of `member_radius` over an nx x ny layout.",
      [
        inp("width", "Float", fv(16.0)),
        inp("depth", "Float", fv(12.0)),
        inp("depth_z", "Float", fv(1.8)),
        inp("nx", "Int", iv(6)),
        inp("ny", "Int", iv(4)),
        inp("member_radius", "Float", fv(0.1)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.louvre_facade", "Kinetic Louvre Facade", "Solid", true,
      "Pure node creating a `width` x `height` kinetic louver facade of `count` thin blades (`blade_depth` chord) whose tilt tracks `sun_dir` (direction toward the sun): horizontal blades stack in Z spanning X, vertical blades stack in X spanning Z.",
      [
        inp("width", "Float", fv(14.0)),
        inp("height", "Float", fv(6.0)),
        inp("count", "Int", iv(14)),
        inp("blade_depth", "Float", fv(0.45)),
        inp("sun_dir", "Vec3", vecPin(0.5, -0.5, 1.0)),
        inp("horizontal", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "curve.streamlines_2d", "2D Field Streamlines", "Curve", true,
      "Pure node integrating 2D streamlines by RK2 midpoint through a radial + vortex vector field around `attractors` from every seed in `seeds` (`step_size` per step, `steps` steps, vortex strength `vortex`). With no attractors the field is a pure vortex about the origin (uniform +X when vortex is 0).",
      [
        inp("attractors", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("seeds", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("step_size", "Float", fv(0.4)),
        inp("steps", "Int", iv(24)),
        inp("vortex", "Float", fv(0.5)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "curve.medial_axis_2d", "2D Medial Axis Spine", "Curve", true,
      "Pure node extracting the medial-axis spine of a closed 2D polygon `curve` (XY): distance-to-boundary ridge cells on a `resolution` grid inside the polygon, chained into spine curves. An empty/short curve yields no curves.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("resolution", "Int", iv(14)),
      ],
      [outp("curves", "CurveList", { kind: "CurveList", value: [] })],
    ),
    spec(
      "math.viewshed_isovist", "2D Viewshed Isovist", "Math", true,
      "Pure node casting `rays` radial rays 360 degrees around `observer` in XY against `obstacles` polylines up to `max_radius`: emits the closed visibility polygon plus its `area`, `perimeter` and `compactness` (4*pi*area/perimeter^2).",
      [
        inp("observer", "Vec3", vecPin(0, 0, 0)),
        inp("obstacles", "CurveList", { kind: "CurveList", value: [] }),
        inp("max_radius", "Float", fv(15.0)),
        inp("rays", "Int", iv(72)),
      ],
      [
        outp("curve", "Curve", emptyCurvePin()),
        outp("area", "Float", fv(0)),
        outp("perimeter", "Float", fv(0)),
        outp("compactness", "Float", fv(0)),
      ],
    ),
    spec(
      "math.daylight_factor", "Daylight Sky View Factor", "Math", true,
      "Pure node computing the sky view factor of each point in `points`: `sky_rays` Fibonacci upper-hemisphere rays are cast against `context` triangles and the unblocked fraction in [0,1] is returned per point, plus the `average`.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("context", "Geometry", emptyGeometryPin()),
        inp("sky_rays", "Int", iv(32)),
      ],
      [
        outp("values", "FloatList", { kind: "FloatList", value: [] }),
        outp("average", "Float", fv(0)),
      ],
    ),
    /* ---- Q-24B (230 nodes): MIT UNA & UCL Space Syntax official plugins ---- */
    spec(
      "math.una_reach_gravity", "UNA Reach & Gravity", "Math", true,
      "Pure node from the MIT UNA plug-in (Sevtsuk & Mekonnen 2012): Dijkstra reach (summed destination population within `radius`) and gravity (`sum attraction / max(d,1)^beta`) per node. Nodes come from `points` (k-nearest wired) or, when empty, an nx x ny street grid of `spacing`. Plugin: MIT Urban Network Analysis.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("radius", "Float", fv(600.0)),
        inp("beta", "Float", fv(2.0)),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("spacing", "Float", fv(30.0)),
      ],
      [
        outp("reach", "FloatList", { kind: "FloatList", value: [] }),
        outp("gravity", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_reach", "Float", fv(0)),
        outp("mean_gravity", "Float", fv(0)),
        outp("max_gravity", "Float", fv(0)),
        outp("max_gravity_index", "Int", iv(0)),
      ],
    ),
    spec(
      "math.una_betweenness", "UNA Betweenness", "Math", true,
      "Pure node from the MIT UNA plug-in: Brandes normalised shortest-path betweenness (0..1) on the pedestrian network built from `points` (k-nearest wired) or an nx x ny `spacing` grid; `radius` 0 means unlimited. Plugin: MIT Urban Network Analysis.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("radius", "Float", fv(0.0)),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("spacing", "Float", fv(30.0)),
      ],
      [
        outp("values", "FloatList", { kind: "FloatList", value: [] }),
        outp("max", "Float", fv(0)),
        outp("mean", "Float", fv(0)),
        outp("max_index", "Int", iv(0)),
      ],
    ),
    spec(
      "math.una_closeness_straightness", "UNA Closeness & Straightness", "Math", true,
      "Pure node from the MIT UNA plug-in: per-node closeness (reachable destinations divided by total network distance within `radius`) and straightness (mean euclidean/network ratio, 1 = perfectly straight). Plugin: MIT Urban Network Analysis.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("radius", "Float", fv(600.0)),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("spacing", "Float", fv(30.0)),
      ],
      [
        outp("closeness", "FloatList", { kind: "FloatList", value: [] }),
        outp("straightness", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_closeness", "Float", fv(0)),
        outp("mean_straightness", "Float", fv(0)),
      ],
    ),
    spec(
      "math.una_huff_patronage", "UNA Huff Patronage", "Math", true,
      "Pure node from the MIT UNA plug-in: Huff probabilistic retail patronage from `origin` to every facility node (`points`, or an nx x ny grid when empty; the origin node itself excluded) with power-law decay `beta`; expected visits scale probabilities by `origin_population`. Plugin: MIT Urban Network Analysis.",
      [
        inp("points", "Vec3List", { kind: "Vec3List", value: [] }),
        inp("origin", "Vec3", vecPin(0, 0, 0)),
        inp("beta", "Float", fv(2.0)),
        inp("origin_population", "Float", fv(1000.0)),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("spacing", "Float", fv(30.0)),
      ],
      [
        outp("probabilities", "FloatList", { kind: "FloatList", value: [] }),
        outp("expected_visits", "FloatList", { kind: "FloatList", value: [] }),
        outp("best_facility", "Int", iv(0)),
      ],
    ),
    spec(
      "solid.commercial_cluster", "UNA Commercial Cluster", "Solid", true,
      "Pure node from the MIT UNA plug-in: automatic commercial cluster 3D generator placing anchor hubs, public plazas and retail podiums on a `width` x `depth` street grid (nx x ny) by combined gravity+betweenness score, scaling whole floors so the achieved FAR matches `target_far` (`beta` gravity decay). Also emits the score `heatmap` mesh. Plugin: MIT Urban Network Analysis.",
      [
        inp("width", "Float", fv(240.0)),
        inp("depth", "Float", fv(200.0)),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("anchor_count", "Int", iv(4)),
        inp("target_far", "Float", fv(2.5)),
        inp("beta", "Float", fv(1.0)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("achieved_far", "Float", fv(0)),
        outp("anchor_count", "Int", iv(0)),
        outp("building_count", "Int", iv(0)),
        outp("total_floor_area", "Float", fv(0)),
      ],
    ),
    spec(
      "math.vga_analysis", "Space Syntax VGA", "Math", true,
      "Pure node from the UCL Space Syntax plug-in (Hillier & Hanson 1984; depthmapX): Visibility Graph Analysis on a cols x rows grid over a `width` x `depth` plan centred on `bounds_center`, sight lines blocked by `walls`. Emits mean connectivity/depth, Hillier-Hanson integration range and intelligibility R^2. Plugin: UCL Space Syntax.",
      [
        inp("width", "Float", fv(40.0)),
        inp("depth", "Float", fv(30.0)),
        inp("cols", "Int", iv(24)),
        inp("rows", "Int", iv(18)),
        inp("walls", "CurveList", { kind: "CurveList", value: [] }),
        inp("bounds_center", "Vec3", vecPin(0, 0, 0)),
      ],
      [
        outp("mean_connectivity", "Float", fv(0)),
        outp("mean_depth", "Float", fv(0)),
        outp("mean_integration", "Float", fv(0)),
        outp("min_integration", "Float", fv(0)),
        outp("max_integration", "Float", fv(0)),
        outp("intelligibility_r2", "Float", fv(0)),
        outp("free_cells", "Int", iv(0)),
        outp("integration", "FloatList", { kind: "FloatList", value: [] }),
      ],
    ),
    spec(
      "math.axial_analysis", "Space Syntax Axial Analysis", "Math", true,
      "Pure node from the UCL Space Syntax plug-in: axial analysis linking every `lines` curve that intersects another, reporting per-line connectivity/depth/integration plus the mean integration and connectivity-integration intelligibility R^2. Plugin: UCL Space Syntax.",
      [
        inp("lines", "CurveList", { kind: "CurveList", value: [] }),
      ],
      [
        outp("integration", "FloatList", { kind: "FloatList", value: [] }),
        outp("connectivity", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_depth", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_integration", "Float", fv(0)),
        outp("intelligibility_r2", "Float", fv(0)),
        outp("line_count", "Int", iv(0)),
      ],
    ),
    spec(
      "curve.syntax_agents", "Syntax Pedestrian Agents", "Curve", true,
      "Pure node from the UCL Space Syntax plug-in: `agent_count` vision-driven pedestrians (`steps` seeded steps, seed `seed`) walk the VGA visibility grid (`width` x `depth`, cols x rows, blocked by `walls`); agent paths are emitted as curves with per-cell visit counts. Plugin: UCL Space Syntax.",
      [
        inp("width", "Float", fv(40.0)),
        inp("depth", "Float", fv(30.0)),
        inp("cols", "Int", iv(24)),
        inp("rows", "Int", iv(18)),
        inp("walls", "CurveList", { kind: "CurveList", value: [] }),
        inp("agent_count", "Int", iv(24)),
        inp("steps", "Int", iv(40)),
        inp("seed", "Int", iv(42)),
      ],
      [
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("visits", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_integration", "Float", fv(0)),
        outp("agent_count", "Int", iv(0)),
      ],
    ),
    spec(
      "solid.commercial_floorplan", "Commercial Mall Floorplan", "Solid", true,
      "Pure node from the UCL Space Syntax plug-in: automatic commercial mall floorplan — `shop_count` perimeter shops (widened anchors first) around a central atrium (`atrium_ratio`) and corridor loop on a `width` x `depth` plate, certified with a VGA run over its own walls. Plugin: UCL Space Syntax.",
      [
        inp("width", "Float", fv(120.0)),
        inp("depth", "Float", fv(80.0)),
        inp("anchor_count", "Int", iv(4)),
        inp("atrium_ratio", "Float", fv(0.18)),
        inp("shop_count", "Int", iv(24)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("wall_curves", "CurveList", { kind: "CurveList", value: [] }),
        outp("vga_mean_integration", "Float", fv(0)),
        outp("intelligibility_r2", "Float", fv(0)),
        outp("shop_count", "Int", iv(0)),
        outp("atrium_ratio", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.heatmap_grid", "Analysis Heatmap Grid", "Solid", true,
      "Pure node shared by the MIT UNA and UCL Space Syntax plug-ins: raised grid surface (`width` x `depth`, nx x ny, `height` scale) from per-node `values` (zero-padded / truncated to nx*ny), e.g. gravity scores or VGA integration. Plugins: MIT UNA + UCL Space Syntax.",
      [
        inp("values", "FloatList", { kind: "FloatList", value: [] }),
        inp("nx", "Int", iv(9)),
        inp("ny", "Int", iv(8)),
        inp("width", "Float", fv(240.0)),
        inp("depth", "Float", fv(200.0)),
        inp("height", "Float", fv(6.0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "math.tregenza_sky_dome", "Tregenza Sky Dome", "Math", true,
      "Pure node computing the 145-patch Tregenza sky dome (tomo_geom::microclimate_v9::tregenza_sky_dome) at a latitude with ground albedo and cloud cover, emitting per-patch annual radiation plus total GHI and direct fraction. Plugin: Urban Microclimate & Solar.",
      [
        inp("latitude", "Float", fv(39.9)),
        inp("albedo", "Float", fv(0.2)),
        inp("cloud_cover", "Float", fv(0.25)),
      ],
      [
        outp("patch_radiation", "FloatList", { kind: "FloatList", value: [] }),
        outp("annual_ghi", "Float", fv(0)),
        outp("direct_fraction", "Float", fv(0)),
      ],
    ),
    spec(
      "math.solar_radiation_grid", "Annual Solar Radiation", "Math", true,
      "Pure node computing annual solar radiation (tomo_geom::microclimate_v9::compute_solar_radiation_grid) over a width x depth grid at cols x rows against obstacle meshes, emitting per-cell kWh/m2, mean/max values, shaded ratio and a Turbo heatmap mesh. Plugin: Urban Microclimate & Solar.",
      [
        inp("width", "Float", fv(80.0)),
        inp("depth", "Float", fv(60.0)),
        inp("cols", "Int", iv(12)),
        inp("rows", "Int", iv(10)),
        inp("latitude", "Float", fv(39.9)),
        inp("obstacles", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
      [
        outp("radiation_kwh", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_kwh", "Float", fv(0)),
        outp("max_kwh", "Float", fv(0)),
        outp("shaded_ratio", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.wind_canyon", "Urban Wind Canyon", "Math", true,
      "Samples pedestrian wind speeds against obstacle meshes. The grid-aligned exterior_mask is 1 for exterior samples and 0 for excluded footprint cells, whose displayed zero is not a wind sample. comfort_ratio is qualifying exterior cells (at or below 4 m/s) divided by eligible exterior cells. Only interpret mean_speed, venturi_peak and comfort_ratio when has_exterior is true; otherwise these legacy Float pins are zero placeholders. Plugin: Urban Microclimate & Solar.",
      [
        inp("width", "Float", fv(80.0)),
        inp("depth", "Float", fv(60.0)),
        inp("cols", "Int", iv(12)),
        inp("rows", "Int", iv(10)),
        inp("wind_speed", "Float", fv(4.5)),
        inp("wind_dir_deg", "Float", fv(315.0)),
        inp("obstacles", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
      [
        outp("wind_speeds", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_speed", "Float", fv(0)),
        outp("venturi_peak", "Float", fv(0)),
        outp("comfort_ratio", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("exterior_mask", "FloatList", { kind: "FloatList", value: [] }),
        outp("eligible_cells", "Int", iv(0)),
        outp("excluded_cells", "Int", iv(0)),
        outp("qualifying_cells", "Int", iv(0)),
        outp("has_exterior", "Bool", bv(false)),
      ],
    ),
    spec(
      "math.utci_comfort", "UTCI Thermal Comfort", "Math", true,
      "Pure node computing the UTCI thermal comfort index (tomo_geom::microclimate_v9::compute_utci_comfort) from air temperature, relative humidity, per-cell wind speeds and solar radiation, emitting UTCI values, mean UTCI and the comfortable (9..26 C) ratio. Plugin: Urban Microclimate & Solar.",
      [
        inp("air_temp_c", "Float", fv(28.0)),
        inp("rel_humidity", "Float", fv(55.0)),
        inp("wind_speeds", "FloatList", { kind: "FloatList", value: [] }),
        inp("radiation_kwh", "FloatList", { kind: "FloatList", value: [] }),
      ],
      [
        outp("utci_values", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_utci", "Float", fv(0)),
        outp("comfortable_ratio", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.solar_courtyard", "Solar-Optimized Courtyard Block", "Solid", true,
      "Pure node generating a solar-optimized courtyard block (tomo_geom::microclimate_v9::generate_solar_courtyard): a stepped 4-wing perimeter block with terraced setbacks and roof PV canopies targeting a floor-area ratio, emitting geometry, solar heatmap, achieved FAR, courtyard sun hours and PV yield. Plugin: Urban Microclimate & Solar.",
      [
        inp("site_w", "Float", fv(100.0)),
        inp("site_d", "Float", fv(80.0)),
        inp("target_far", "Float", fv(2.6)),
        inp("latitude", "Float", fv(39.9)),
        inp("south_step_ratio", "Float", fv(0.45)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("achieved_far", "Float", fv(0)),
        outp("courtyard_sun_hours", "Float", fv(0)),
        outp("pv_yield_mwh", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.wind_streamlines", "Urban Wind Streamline Ribbons", "Solid", true,
      "Pure node integrating potential-flow wind streamlines (tomo_geom::microclimate_v9::generate_wind_streamlines) across a width x depth domain around obstacle meshes, emitting colored ribbon geometry at pedestrian height and the streamline curves. Plugin: Urban Microclimate & Solar.",
      [
        inp("width", "Float", fv(80.0)),
        inp("depth", "Float", fv(60.0)),
        inp("wind_dir_deg", "Float", fv(315.0)),
        inp("wind_speed", "Float", fv(4.5)),
        inp("ribbon_count", "Int", iv(9)),
        inp("obstacles", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("curves", "CurveList", { kind: "CurveList", value: [] }),
      ],
    ),
    spec(
      "math.egress_dijkstra", "Fire Egress Travel Distance", "Math", true,
      "Pure node computing multi-source Dijkstra fire egress travel distances (tomo_geom::building_code_v9::compute_egress_dijkstra) over a width x depth walkable grid at cols x rows against obstacle meshes, emitting per-cell distances in metres, the maximum travel distance, IBC compliance (60 m sprinklered / 30 m unsprinklered) and a depthmapX heatmap mesh. Plugin: Building Core & Fire Egress Code.",
      [
        inp("width", "Float", fv(48.0)),
        inp("depth", "Float", fv(36.0)),
        inp("cols", "Int", iv(16)),
        inp("rows", "Int", iv(12)),
        inp("sprinklered", "Bool", bv(true)),
        inp("obstacles", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
      [
        outp("distances_m", "FloatList", { kind: "FloatList", value: [] }),
        outp("max_travel_m", "Float", fv(0)),
        outp("ibc_compliant", "Bool", bv(false)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.daylight_depth_check", "Perimeter Daylight Zone", "Math", true,
      "Pure node computing perimeter daylight depth (tomo_geom::building_code_v9::compute_daylight_depth) over a width x depth grid at cols x rows against obstacle meshes, emitting per-cell depths in metres, the mean depth, the daylit ratio within 2.5 x floor height of a glazed facade (EN 17037 / LEED v4.1) and a viridis heatmap mesh. Plugin: Building Core & Fire Egress Code.",
      [
        inp("width", "Float", fv(48.0)),
        inp("depth", "Float", fv(36.0)),
        inp("cols", "Int", iv(16)),
        inp("rows", "Int", iv(12)),
        inp("floor_height", "Float", fv(4.0)),
        inp("obstacles", "GeometryList", { kind: "GeometryList", value: [] }),
      ],
      [
        outp("depths_m", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_depth_m", "Float", fv(0)),
        outp("daylit_ratio", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "solid.core_floorplan", "High-Rise Core & Leasing Floorplan", "Solid", true,
      "Pure node generating a high-rise central-core leasing floorplan (tomo_geom::building_code_v9::generate_core_floorplan) for a width x depth plate over the given floors, with dual egress stairs, elevator bank, corridor loop, perimeter columns and modular tenant bays, certified by egress and daylight runs. Plugin: Building Core & Fire Egress Code.",
      [
        inp("width", "Float", fv(48.0)),
        inp("depth", "Float", fv(36.0)),
        inp("floors", "Int", iv(24)),
        inp("floor_height", "Float", fv(4.0)),
        inp("lease_bays", "Int", iv(8)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("corridors", "CurveList", { kind: "CurveList", value: [] }),
        outp("core_efficiency", "Float", fv(0)),
        outp("max_egress_m", "Float", fv(0)),
        outp("daylit_ratio", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.parking_layout", "Automated Underground Parking Layout", "Solid", true,
      "Pure node generating a double-loaded 90-degree underground parking layout (tomo_geom::building_code_v9::generate_parking_layout) for a width x depth plate with the given stall and aisle dimensions, including an 8.1 m column grid, tire stops, ADA bays and aisle centreline curves. Plugin: Building Core & Fire Egress Code.",
      [
        inp("width", "Float", fv(72.0)),
        inp("depth", "Float", fv(54.0)),
        inp("stall_w", "Float", fv(2.5)),
        inp("stall_d", "Float", fv(5.2)),
        inp("aisle_w", "Float", fv(6.0)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("aisles", "CurveList", { kind: "CurveList", value: [] }),
        outp("stall_count", "Int", iv(0)),
        outp("area_per_stall", "Float", fv(0)),
      ],
    ),
    spec(
      "math.truss_fea_3d", "3D Truss Linear FEA", "Math", true,
      "3D Truss Linear Finite Element Analysis using True 3D Direct Stiffness Method (conjugate gradient solver) on a triangulated Warren/Pratt space truss. Pinned at x=0, vertical/lateral roller at x=span.",
      [
        inp("span", "Float", fv(24)),
        inp("width", "Float", fv(4)),
        inp("depth", "Float", fv(2.4)),
        inp("bays", "Int", iv(8)),
        inp("load_kn", "Float", fv(120)),
        inp("material_code", "Int", iv(0)),
      ],
      [
        outp("member_forces_kn", "FloatList", { kind: "FloatList", value: [] }),
        outp("max_deflection_mm", "Float", fv(0)),
        outp("deflection_ratio", "Float", fv(0)),
        outp("max_utilization", "Float", fv(0)),
        outp("total_mass_kg", "Float", fv(0)),
        outp("embodied_carbon_kg", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.thrust_network_vault", "ETH Thrust Network Vault", "Math", true,
      "ETH BRG Force Density Method for funicular vault computation (C^T Q C z = p_z) with 4 pinned corners and stiff perimeter arch. Solved via Conjugate Gradient to < 1e-9 residual.",
      [
        inp("span_x", "Float", fv(24)),
        inp("span_y", "Float", fv(24)),
        inp("nx", "Int", iv(12)),
        inp("ny", "Int", iv(12)),
        inp("load_kn_m2", "Float", fv(6)),
        inp("force_density", "Float", fv(18)),
      ],
      [
        outp("heights_m", "FloatList", { kind: "FloatList", value: [] }),
        outp("crown_height_m", "Float", fv(0)),
        outp("horizontal_thrust_kn", "Float", fv(0)),
        outp("max_compression_mpa", "Float", fv(0)),
        outp("shell_volume_m3", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.embodied_carbon_lca", "Embodied Carbon LCA (A1-A3)", "Math", true,
      "Embodied Carbon LCA per RIBA 2030 Climate Challenge / EN 15978. Base factors × fSpan × fHeight where fSpan = 1 + 0.035 × max(0, spanM - 6), fHeight = 1 + 0.012 × max(0, floors - 4).",
      [
        inp("gfa_m2", "Float", fv(4800)),
        inp("floors", "Int", iv(6)),
        inp("span_m", "Float", fv(9)),
        inp("system_code", "Int", iv(0)),
      ],
      [
        outp("carbon_intensity_kg_m2", "Float", fv(0)),
        outp("total_co2e_tonnes", "Float", fv(0)),
        outp("timber_vs_rc_savings_pct", "Float", fv(0)),
        outp("riba_2030_compliant", "Float", fv(0)),
        outp("comparison_kg_m2", "FloatList", { kind: "FloatList", value: [] }),
      ],
    ),
    spec(
      "solid.funicular_vault_shell", "Funicular Compression Vault", "Solid", true,
      "Funicular vault shell using thrust network computation (calls computeThrustNetworkVault). Variable thickness 0.18..0.42m, central oculus when oculusRatio > 0.02, 4 corner thrust buttresses at z=0.",
      [
        inp("span_x", "Float", fv(28)),
        inp("span_y", "Float", fv(24)),
        inp("nx", "Int", iv(14)),
        inp("ny", "Int", iv(12)),
        inp("load_kn_m2", "Float", fv(6.5)),
        inp("force_density", "Float", fv(16)),
        inp("oculus_ratio", "Float", fv(0.18)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("ribs", "CurveList", { kind: "CurveList", value: [] }),
        outp("crown_height_m", "Float", fv(0)),
        outp("horizontal_thrust_kn", "Float", fv(0)),
        outp("embodied_carbon_kg", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.timber_gridshell", "Parametric Timber Gridshell", "Solid", true,
      "Parametric double-curved Glulam diagrid gridshell with corners at z=0, steel corner pedestals. Heatmap colored by Viridis utilization.",
      [
        inp("span_x", "Float", fv(32)),
        inp("span_y", "Float", fv(22)),
        inp("rise", "Float", fv(6.5)),
        inp("grid_u", "Int", iv(10)),
        inp("grid_v", "Int", iv(8)),
        inp("section_m", "Float", fv(0.24)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("lamellas", "CurveList", { kind: "CurveList", value: [] }),
        outp("max_deflection_mm", "Float", fv(0)),
        outp("timber_volume_m3", "Float", fv(0)),
        outp("embodied_carbon_kg", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.topo_opt_cantilever", "SIMP Topology Optimization", "Solid", true,
      "Iterative SIMP (p=3, density filter, OC bisection) 2D X-braced truss-lattice FEA on (nx+1)×(ny+1) nodes. Fixed left support, tip load. Keeps rho >= 0.35 elements extruded to 3D cells.",
      [
        inp("length", "Float", fv(18)),
        inp("height", "Float", fv(6)),
        inp("thickness", "Float", fv(1.2)),
        inp("nx", "Int", iv(18)),
        inp("ny", "Int", iv(6)),
        inp("volume_fraction", "Float", fv(0.45)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("compliance_ratio", "Float", fv(0)),
        outp("achieved_volume_fraction", "Float", fv(0)),
        outp("mass_reduction_pct", "Float", fv(0)),
      ],
    ),
    spec(
      "math.sabine_eyring_rt60", "Sabine & Eyring RT60", "Math", true,
      "Reverberation time from the Sabine and Eyring absorption models with octave-band decay, audience absorption, and ISO 3382 target-band compliance.",
      [
        inp("volume_m3", "Float", fv(15000)),
        inp("surface_area_m2", "Float", fv(4200)),
        inp("mean_absorption", "Float", fv(0.22)),
        inp("audience_count", "Int", iv(1200)),
        inp("hall_type_code", "Int", iv(0)),
      ],
      [
        outp("rt60_sabine_s", "Float", fv(0)),
        outp("rt60_eyring_s", "Float", fv(0)),
        outp("band_rt60_s", "FloatList", { kind: "FloatList", value: [] }),
        outp("optimal_deviation_s", "Float", fv(0)),
        outp("iso3382_compliant", "Float", fv(0)),
      ],
    ),
    spec(
      "math.auditorium_raytrace", "Auditorium Image-Source Raytrace", "Math", true,
      "Deterministic image-source raytrace over an auditorium seating grid: early/late energy split at 80 ms, C80 clarity per receiver, STI estimate, and a Viridis clarity heatmap with reflection ray curves.",
      [
        inp("length", "Float", fv(42)),
        inp("width", "Float", fv(26)),
        inp("height", "Float", fv(16)),
        inp("cols", "Int", iv(14)),
        inp("rows", "Int", iv(10)),
        inp("canopy_tilt_deg", "Float", fv(12)),
      ],
      [
        outp("clarity_c80_db", "FloatList", { kind: "FloatList", value: [] }),
        outp("mean_c80_db", "Float", fv(0)),
        outp("mean_sti", "Float", fv(0)),
        outp("early_energy_ratio", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("rays", "CurveList", { kind: "CurveList", value: [] }),
      ],
    ),
    spec(
      "solid.concert_hall_shell", "Parametric Concert Hall Shell", "Solid", true,
      "Raked audience tiers, diffuser ribs, rear balcony and suspended canopy reflectors merged into a timber concert-hall shell, with Sabine/Eyring RT60, C80/STI raytrace metrics, and seat count.",
      [
        inp("length", "Float", fv(44)),
        inp("width", "Float", fv(26)),
        inp("height", "Float", fv(16)),
        inp("rake_deg", "Float", fv(10)),
        inp("canopy_panels", "Int", iv(7)),
        inp("canopy_tilt_deg", "Float", fv(12)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("rays", "CurveList", { kind: "CurveList", value: [] }),
        outp("rt60_eyring_s", "Float", fv(0)),
        outp("mean_c80_db", "Float", fv(0)),
        outp("mean_sti", "Float", fv(0)),
        outp("seat_count", "Int", iv(0)),
      ],
    ),
    spec(
      "solid.acoustic_canopy_array", "Acoustic Reflector Canopy Array", "Solid", true,
      "Suspended reflector panel grid with hangers and alternating tilts, acoustic gain heatmap, coverage uniformity, and specular reflection ray curves.",
      [
        inp("span_x", "Float", fv(22)),
        inp("span_y", "Float", fv(18)),
        inp("mount_height", "Float", fv(11.5)),
        inp("panel_rows", "Int", iv(5)),
        inp("panel_cols", "Int", iv(4)),
        inp("target_focus_y", "Float", fv(26)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("rays", "CurveList", { kind: "CurveList", value: [] }),
        outp("coverage_uniformity", "Float", fv(0)),
        outp("mean_gain_db", "Float", fv(0)),
      ],
    ),
    spec(
      "math.isochrone_walkshed", "15-Min Walkshed Isochrone", "Math", true,
      "8-neighbour street-grid Dijkstra walk times to the nearest transit stops, with 5/10/15-minute coverage, a Viridis walkshed heatmap, and closed isochrone contours.",
      [
        inp("width", "Float", fv(600)),
        inp("depth", "Float", fv(480)),
        inp("cols", "Int", iv(16)),
        inp("rows", "Int", iv(12)),
        inp("walk_speed_mps", "Float", fv(1.35)),
        inp("transit_stops", "Int", iv(2)),
      ],
      [
        outp("walk_time_min", "FloatList", { kind: "FloatList", value: [] }),
        outp("pct_within_5min", "Float", fv(0)),
        outp("pct_within_10min", "Float", fv(0)),
        outp("pct_within_15min", "Float", fv(0)),
        outp("mean_walk_min", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("contours", "CurveList", { kind: "CurveList", value: [] }),
      ],
    ),
    spec(
      "math.land_use_entropy", "Shannon Land-Use Diversity & 15-Min Score", "Math", true,
      "Normalised Shannon entropy over residential/commercial/office/civic/park shares, jobs-housing ratio, net FAR, green space per capita, and a 0..100 city-15 score.",
      [
        inp("residential_gfa", "Float", fv(45000)),
        inp("commercial_gfa", "Float", fv(18000)),
        inp("office_gfa", "Float", fv(24000)),
        inp("civic_gfa", "Float", fv(9000)),
        inp("park_area_m2", "Float", fv(16000)),
        inp("site_area_m2", "Float", fv(120000)),
      ],
      [
        outp("shannon_entropy", "Float", fv(0)),
        outp("jobs_housing_ratio", "Float", fv(0)),
        outp("net_far", "Float", fv(0)),
        outp("green_per_capita_m2", "Float", fv(0)),
        outp("city15_score", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.tod_district_masterplan", "TOD 15-Minute District Masterplan", "Solid", true,
      "Concentric TOD density-graded mixed-use towers around a central transit canopy, pocket parks, a Viridis walk-time heatmap, and greenway curves.",
      [
        inp("site_w", "Float", fv(360)),
        inp("site_d", "Float", fv(280)),
        inp("target_far", "Float", fv(3.2)),
        inp("grid_cols", "Int", iv(6)),
        inp("grid_rows", "Int", iv(4)),
        inp("park_ratio", "Float", fv(0.22)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("greenways", "CurveList", { kind: "CurveList", value: [] }),
        outp("achieved_far", "Float", fv(0)),
        outp("city15_score", "Float", fv(0)),
        outp("pct_within_10min", "Float", fv(0)),
        outp("total_gfa_m2", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.transit_corridor_blocks", "Transit Corridor Urban Blocks", "Solid", true,
      "Linear transit boulevard with station canopies and stepped streetwall blocks, a Turbo station-catchment walk-time heatmap, and corridor axis curves.",
      [
        inp("corridor_length", "Float", fv(320)),
        inp("corridor_width", "Float", fv(140)),
        inp("station_spacing", "Float", fv(160)),
        inp("max_floors", "Int", iv(18)),
        inp("street_width", "Float", fv(24)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("corridor_axis", "CurveList", { kind: "CurveList", value: [] }),
        outp("mean_walk_min", "Float", fv(0)),
        outp("total_gfa_m2", "Float", fv(0)),
        outp("station_count", "Int", iv(0)),
      ],
    ),
    spec(
      "math.adaptive_shading_solar", "Adaptive Shading Solar Load", "Math", true,
      "Solar-driven adaptive louver angles per facade panel from sun altitude/azimuth, unshaded vs. shaded SHGC solar load, cooling savings, daylight autonomy, and a Turbo solar-load heatmap.",
      [
        inp("facade_w", "Float", fv(48)),
        inp("facade_h", "Float", fv(36)),
        inp("cols", "Int", iv(12)),
        inp("rows", "Int", iv(9)),
        inp("sun_alt_deg", "Float", fv(42)),
        inp("sun_az_deg", "Float", fv(150)),
        inp("target_lux", "Float", fv(500)),
      ],
      [
        outp("louver_angles_deg", "FloatList", { kind: "FloatList", value: [] }),
        outp("unshaded_shgc_kw", "Float", fv(0)),
        outp("shaded_shgc_kw", "Float", fv(0)),
        outp("cooling_savings_pct", "Float", fv(0)),
        outp("daylight_autonomy_pct", "Float", fv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
      ],
    ),
    spec(
      "math.robotic_timber_toolpath", "Robotic Timber CNC Toolpath", "Math", true,
      "Robotic CNC finger-joint and dovetail milling toolpaths for segmented timber beams, with joint count, total cut length, cycle time inverse to feed rate, and kerf-driven waste ratio.",
      [
        inp("span_m", "Float", fv(18)),
        inp("bay_count", "Int", iv(8)),
        inp("beam_depth", "Float", fv(0.32)),
        inp("kerf_mm", "Float", fv(4.5)),
        inp("feed_rate_mm_s", "Float", fv(65)),
      ],
      [
        outp("joint_count", "Int", iv(0)),
        outp("total_cut_length_m", "Float", fv(0)),
        outp("cycle_time_min", "Float", fv(0)),
        outp("waste_ratio_pct", "Float", fv(0)),
        outp("toolpaths", "CurveList", { kind: "CurveList", value: [] }),
      ],
    ),
    spec(
      "solid.kinetic_origami_facade", "Kinetic Origami Facade", "Solid", true,
      "Adaptive facade with structural mullions, a glazed backdrop, and solar-driven folding origami louvers, plus a Turbo solar-load heatmap and 3D sun rays.",
      [
        inp("facade_w", "Float", fv(42)),
        inp("facade_h", "Float", fv(28)),
        inp("cols", "Int", iv(10)),
        inp("rows", "Int", iv(7)),
        inp("sun_alt_deg", "Float", fv(38)),
        inp("sun_az_deg", "Float", fv(145)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("sun_rays", "CurveList", { kind: "CurveList", value: [] }),
        outp("cooling_savings_pct", "Float", fv(0)),
        outp("mean_aperture_ratio", "Float", fv(0)),
        outp("panel_count", "Int", iv(0)),
      ],
    ),
    spec(
      "solid.robotic_timber_pavilion", "Robotic Timber Pavilion", "Solid", true,
      "Segmented double-curved robotic timber pavilion of mitred cassettes on base pedestals, with a Viridis mitre-complexity heatmap and closed CNC toolpaths.",
      [
        inp("span_x", "Float", fv(22)),
        inp("span_y", "Float", fv(16)),
        inp("rise", "Float", fv(5.8)),
        inp("rings", "Int", iv(4)),
        inp("sectors", "Int", iv(12)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("toolpaths", "CurveList", { kind: "CurveList", value: [] }),
        outp("cassette_count", "Int", iv(0)),
        outp("total_cut_length_m", "Float", fv(0)),
        outp("timber_volume_m3", "Float", fv(0)),
      ],
    ),
    spec(
      "math.social_force_crowd", "Helbing Social Force Crowd", "Math", true,
      "Deterministic Helbing & Molnar 1995 social-force crowd simulation of pedestrians evacuating a hall through an exit, emitting peak density, mean speed, evacuation time, the Fruin LOS grade, a Turbo density heatmap and representative trajectories.",
      [
        inp("hall_w", "Float", fv(40)),
        inp("hall_d", "Float", fv(24)),
        inp("agent_count", "Int", iv(60)),
        inp("exit_width", "Float", fv(4)),
        inp("steps", "Int", iv(50)),
      ],
      [
        outp("peak_density_p_m2", "Float", fv(0)),
        outp("mean_speed_mps", "Float", fv(0)),
        outp("evacuation_time_s", "Float", fv(0)),
        outp("fruin_los_grade", "Int", iv(0)),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("trajectories", "CurveList", { kind: "CurveList", value: [] }),
      ],
    ),
    spec(
      "math.fruin_los_audit", "Fruin LOS & NFPA 130 Audit", "Math", true,
      "Fruin 1971 pedestrian LOS and NFPA 130 egress audit for occupants in a concourse served by exits along a corridor, emitting density, specific flow, clearance time, the Fruin LOS code and NFPA 130 compliance (1 = compliant within 4 min).",
      [
        inp("occupants", "Int", iv(1800)),
        inp("corridor_width_m", "Float", fv(6)),
        inp("exit_count", "Int", iv(4)),
        inp("exit_width_m", "Float", fv(2.2)),
        inp("concourse_area_m2", "Float", fv(2400)),
      ],
      [
        outp("density_p_m2", "Float", fv(0)),
        outp("specific_flow_p_m_min", "Float", fv(0)),
        outp("clearance_time_min", "Float", fv(0)),
        outp("fruin_los_code", "Int", iv(0)),
        outp("nfpa130_compliant", "Float", fv(0)),
      ],
    ),
    spec(
      "solid.transit_concourse_hub", "Transit Concourse Crowd Hub", "Solid", true,
      "Vaulted transit concourse hall with kiosks, escalator piers and gate portals dressed with the Helbing social-force crowd simulation, emitting geometry, a Turbo density heatmap, trajectories, peak density, evacuation time and the Fruin LOS grade.",
      [
        inp("length", "Float", fv(64)),
        inp("width", "Float", fv(32)),
        inp("height", "Float", fv(12)),
        inp("gate_count", "Int", iv(6)),
        inp("agent_count", "Int", iv(72)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("trajectories", "CurveList", { kind: "CurveList", value: [] }),
        outp("peak_density_p_m2", "Float", fv(0)),
        outp("evacuation_time_s", "Float", fv(0)),
        outp("fruin_los_grade", "Int", iv(0)),
      ],
    ),
    spec(
      "solid.stadium_vomitory_bowl", "Stadium Vomitory Egress Bowl", "Solid", true,
      "Tiered radial stadium seating bowl with vomitory portals, driven by the Fruin/NFPA audit for occupants, emitting geometry, a Viridis clearance heatmap, radial flow paths, clearance time, peak density and seat count.",
      [
        inp("outer_radius", "Float", fv(48)),
        inp("inner_radius", "Float", fv(24)),
        inp("tiers", "Int", iv(10)),
        inp("vomitories", "Int", iv(8)),
        inp("occupants", "Int", iv(6000)),
      ],
      [
        outp("geometry", "Geometry", emptyGeometryPin()),
        outp("heatmap", "Geometry", emptyGeometryPin()),
        outp("flow_paths", "CurveList", { kind: "CurveList", value: [] }),
        outp("clearance_time_min", "Float", fv(0)),
        outp("peak_density_p_m2", "Float", fv(0)),
        outp("seat_count", "Int", iv(0)),
      ],
    ),
  ]);
}

/* ===================================================================== */
/* Browser presets — mirror `tomo-blueprint::preset_blueprints()`   */
/* ===================================================================== */

function presetNode(
  id: string,
  kind: string,
  position: [number, number],
  label: string | null,
  params: Record<string, PinValue>,
): NodeInstance {
  return { id, kind, position, params, label };
}

function presetWire(id: string, fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  return { id, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}

function presetGraph(
  name: string,
  description: string,
  nodes: NodeInstance[],
  wires: Wire[],
): BlueprintGraph {
  return { version: "1.0", name, description, nodes, wires };
}

export function buildPresets(): BlueprintGraph[] {
  const tower = presetGraph(
    "Twisted Parametric Tower",
    "Parametric twisted loft tower with a structural core and plinth.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("tower_height", "input.float_slider", [260, 320], "TowerHeight", {
        value: fv(48), min: fv(5), max: fv(80),
      }),
      presetNode("twist_deg", "input.float_slider", [260, 460], "TwistDeg", {
        value: fv(115), min: fv(0), max: fv(270),
      }),
      presetNode("floors", "input.int_slider", [260, 600], "Floors", {
        value: iv(16), min: iv(2), max: iv(40),
      }),
      presetNode("sides", "input.int_slider", [260, 740], "Sides", {
        value: iv(6), min: iv(3), max: iv(16),
      }),
      presetNode("base_radius", "input.float_slider", [260, 880], "BaseRadius", {
        value: fv(10), min: fv(2), max: fv(25),
      }),
      presetNode("taper", "input.float_slider", [260, 1020], "Taper", {
        value: fv(0.65), min: fv(0.1), max: fv(1),
      }),
      presetNode("tower", "solid.loft_tower", [560, 300], null, {}),
      presetNode("vp_tower", "output.viewport", [860, 220], "TowerFacade", {
        name: sv("TowerFacade"), layer: sv("Architecture"), r: iv(140), g: iv(165), b: iv(195),
      }),
      presetNode("core", "solid.cylinder", [560, 560], null, {
        radius: fv(4.5), segments: iv(24), base: vecPin(0, 0, 0),
      }),
      presetNode("vp_core", "output.viewport", [860, 520], "StructuralCore", {
        name: sv("StructuralCore"), layer: sv("Structure"), r: iv(70), g: iv(75), b: iv(85),
      }),
      presetNode("plinth", "solid.box", [560, 780], null, {
        width: fv(26), depth: fv(26), height: fv(2), center: vecPin(0, 0, 1),
      }),
      presetNode("vp_plinth", "output.viewport", [860, 760], "Plinth", {
        name: sv("Plinth"), layer: sv("Architecture"), r: iv(160), g: iv(160), b: iv(155),
      }),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_tower", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_core", "exec"),
      presetWire("w4", "sequence", "then_2", "vp_plinth", "exec"),
      presetWire("w6", "tower_height", "value", "tower", "height"),
      presetWire("w7", "twist_deg", "value", "tower", "twist_deg"),
      presetWire("w8", "floors", "value", "tower", "floors"),
      presetWire("w9", "sides", "value", "tower", "sides"),
      presetWire("w10", "base_radius", "value", "tower", "radius"),
      presetWire("w11", "taper", "value", "tower", "taper"),
      presetWire("w12", "tower_height", "value", "core", "height"),
      presetWire("w13", "tower", "geometry", "vp_tower", "geometry"),
      presetWire("w14", "core", "geometry", "vp_core", "geometry"),
      presetWire("w15", "plinth", "geometry", "vp_plinth", "geometry"),
    ],
  );

  const pavilion = presetGraph(
    "Ribbed Parametric Pavilion",
    "Wavy NURBS ribs arrayed over a stone deck, with a curve preview.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("rib_curve", "curve.nurbs_wave", [560, 240], null, {
        span: fv(18), height: fv(6), amplitude: fv(0.6), samples: iv(64),
      }),
      presetNode("rib_pipe", "solid.pipe", [840, 240], null, {
        radius: fv(0.18), segments: iv(12),
      }),
      presetNode("rib_array", "transform.linear_array", [1120, 240], null, {
        count: iv(9), step: vecPin(0, 1.8, 0),
      }),
      presetNode("vp_ribs", "output.viewport", [1400, 240], "TimberRibs", {
        name: sv("TimberRibs"), layer: sv("Architecture"), r: iv(176), g: iv(110), b: iv(66),
      }),
      presetNode("deck", "solid.box", [560, 520], null, {
        width: fv(20), depth: fv(16), height: fv(0.5), center: vecPin(0, 7.2, -0.25),
      }),
      presetNode("vp_deck", "output.viewport", [860, 520], "Deck", {
        name: sv("Deck"), layer: sv("Architecture"), r: iv(140), g: iv(135), b: iv(125),
      }),
      presetNode("vp_preview", "output.curve_preview", [560, 760], null, {}),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_ribs", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_deck", "exec"),
      presetWire("w4", "sequence", "then_2", "vp_preview", "exec"),
      presetWire("w5", "rib_curve", "curve", "rib_pipe", "curve"),
      presetWire("w6", "rib_pipe", "geometry", "rib_array", "geometry"),
      presetWire("w7", "rib_array", "geometry", "vp_ribs", "geometry"),
      presetWire("w8", "deck", "geometry", "vp_deck", "geometry"),
      presetWire("w9", "rib_curve", "curve", "vp_preview", "curve"),
    ],
  );

  const flange = presetGraph(
    "Mechanical Flange",
    "Flange body with a polar bolt pattern.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("flange", "solid.cylinder", [560, 220], null, {
        radius: fv(5), height: fv(1.2), segments: iv(48), base: vecPin(0, 0, 0),
      }),
      presetNode("hub", "solid.cylinder", [560, 420], null, {
        radius: fv(2), height: fv(1.8), segments: iv(32), base: vecPin(0, 0, 1.2),
      }),
      presetNode("merge_body", "transform.merge", [840, 300], null, {}),
      presetNode("vp_body", "output.viewport", [1120, 300], "FlangeBody", {
        name: sv("FlangeBody"), layer: sv("Mechanical"), r: iv(170), g: iv(175), b: iv(180),
      }),
      presetNode("bolt", "solid.cylinder", [560, 640], null, {
        radius: fv(0.35), height: fv(0.9), segments: iv(16), base: vecPin(0, 0, 0),
      }),
      presetNode("bolt_move", "transform.move", [840, 640], null, {
        offset: vecPin(3.8, 0, 1.2),
      }),
      presetNode("bolt_array", "transform.polar_array", [1120, 640], null, {
        count: iv(8), center: vecPin(0, 0, 0), total_angle_deg: fv(360),
      }),
      presetNode("vp_bolts", "output.viewport", [1400, 640], "BoltPattern", {
        name: sv("BoltPattern"), layer: sv("Mechanical"), r: iv(185), g: iv(150), b: iv(70),
      }),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_body", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_bolts", "exec"),
      presetWire("w5", "flange", "geometry", "merge_body", "a"),
      presetWire("w6", "hub", "geometry", "merge_body", "b"),
      presetWire("w7", "merge_body", "geometry", "vp_body", "geometry"),
      presetWire("w8", "bolt", "geometry", "bolt_move", "geometry"),
      presetWire("w9", "bolt_move", "geometry", "bolt_array", "geometry"),
      presetWire("w10", "bolt_array", "geometry", "vp_bolts", "geometry"),
    ],
  );
  return [tower, pavilion, flange];
}
