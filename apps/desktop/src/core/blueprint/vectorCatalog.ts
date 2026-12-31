import type { NodeCategory, NodeSpec, PinDef, PinType, PinValue } from "../../types/blueprint";

const f = (value: number): PinValue => ({ kind: "Float", value });
const v = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const zero = v(0, 0, 0), x = v(1, 0, 0), y = v(0, 1, 0), z = v(0, 0, 1);
const vecList: PinValue = { kind: "Vec3List", value: [] };
const vecTree: PinValue = { kind: "Vec3Tree", value: [] };
const pin = (id: string, pin_type: PinType, direction: PinDef["direction"], default_value: PinValue | null): PinDef => ({
  id,
  name: id.split("_").map(word => word.charAt(0).toUpperCase() + word.slice(1)).join(" "),
  pin_type,
  direction,
  default_value,
});
const input = (id: string, type: PinType, value: PinValue | null = null): PinDef => pin(id, type, "Input", value);
const output = (id: string, type: PinType, value: PinValue | null = null): PinDef => pin(id, type, "Output", value);

function spec(kind: string, title: string, description: string, inputs: PinDef[], outputs: PinDef[], category: NodeCategory = "Math"): NodeSpec {
  return {kind, title, description, category, inputs, outputs, is_pure: true};
}

// Editor metadata only. Native and WebAssembly evaluate the same Rust components.
export function buildVectorCatalog(): NodeSpec[] {
  const binary = () => [input("a", "Vec3", x), input("b", "Vec3", y)];
  const vec = () => output("vec", "Vec3");
  return [
    ...["X", "Y", "Z"].map(axis => spec(
      "vector.unit_" + axis.toLowerCase(), "Unit " + axis,
      "Scales the world " + axis + " direction by a signed factor.",
      [input("factor", "Float", f(1))], [vec()],
    )),
    spec("vector.between_points", "Vector 2Pt", "Forms end minus start, optionally unitized; length remains the point distance.",
      [input("start", "Vec3", zero), input("end", "Vec3", x), input("unitize", "Bool", {kind: "Bool", value: false})], [vec(), output("length", "Float")]),
    spec("vector.add", "Vector Addition", "Adds two vectors component by component.", binary(), [vec()]),
    spec("vector.subtract", "Vector Subtraction", "Subtracts B from A.", binary(), [vec()]),
    spec("vector.dot", "Dot Product", "Returns A dot B without normalizing either vector.", binary(), [output("dot", "Float")]),
    spec("vector.cross", "Cross Product", "Returns the right-handed A cross B without normalizing.", binary(), [vec()]),
    spec("vector.length", "Vector Length", "Measures the Euclidean length of a vector.", [input("vec", "Vec3", x)], [output("length", "Float")]),
    spec("vector.unitize", "Unitize Vector", "Keeps the vector direction and sets its length to one.", [input("vec", "Vec3", x)], [vec()]),
    spec("vector.amplitude", "Amplitude", "Sets a vector's length; a negative value reverses direction.", [input("vec", "Vec3", x), input("length", "Float", f(1))], [vec()]),
    spec("vector.angle", "Vector Angle", "Measures the smaller angle between two vectors in radians and degrees.", binary(), [output("angle_rad", "Float"), output("angle_deg", "Float")]),
    spec("vector.rotate", "Rotate Vector", "Turns a vector about a nonzero axis using a right-handed angle in degrees.",
      [input("vec", "Vec3", x), input("axis", "Vec3", z), input("angle_deg", "Float", f(90))], [vec()]),
    spec("plane.construct", "Construct Plane", "Builds an orthonormal frame from an origin and two nonparallel directions.",
      [input("origin", "Vec3", zero), input("x_axis", "Vec3", x), input("y_axis", "Vec3", y)], [output("plane", "Plane")]),
    spec("plane.deconstruct", "Deconstruct Plane", "Gets the origin and right-handed axes of a plane.",
      [input("plane", "Plane")], ["origin", "x_axis", "y_axis", "normal"].map(id => output(id, "Vec3"))),
    spec("plane.closest_point", "Plane Closest Point", "Projects a point onto the plane and returns UV coordinates and signed normal distance.",
      [input("point", "Vec3", zero), input("plane", "Plane")],
      [output("point", "Vec3"), output("u", "Float"), output("v", "Float"), output("signed_distance", "Float")]),
    spec("list.vectors_between_points", "Vector 2Pt List", "Pairs start and end points by index, repeating the last item of the shorter nonempty list.",
      [input("starts", "Vec3List", vecList), input("ends", "Vec3List", vecList)], [output("vectors", "Vec3List", vecList)], "List"),
    spec("list.vector_lengths", "Vector Length List", "Measures each vector in order.",
      [input("vectors", "Vec3List", vecList)], [output("lengths", "FloatList", {kind: "FloatList", value: []})], "List"),
    spec("tree.vector_lengths", "Vector Length Tree", "Measures every vector without losing branch paths or empty branches.",
      [input("vectors", "Vec3Tree", vecTree)], [output("lengths", "FloatTree", {kind: "FloatTree", value: []})], "List"),
  ];
}
