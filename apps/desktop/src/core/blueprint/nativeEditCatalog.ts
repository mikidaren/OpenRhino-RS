import type { NodeSpec, PinDef, PinValue } from "../../types/blueprint";
import { emptyMeshData } from "../geometry/math";

// Browser controls mirror the exact Rust command adapters without adding
// another implementation. The graph still runs through the Rust host.
export function buildNativeEditCatalog(): NodeSpec[] {
  const geometry = (): PinValue => ({ kind: "Geometry", value: emptyMeshData("") });
  const vec = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
  const count = (value: number): PinValue => ({ kind: "Int", value });
  const pin = (id: string, name: string, value: PinValue, direction: PinDef["direction"] = "Input"): PinDef => ({
    id, name, pin_type: value.kind, direction, default_value: value,
  });
  return [
    {
      kind: "solid.offset", title: "Offset Solid", category: "Solid", is_pure: true,
      description: "Offset a supported closed native solid by a signed model distance; positive grows, negative shrinks.",
      inputs: [pin("geometry", "Geometry", geometry()), pin("signed_distance", "Signed Distance", { kind: "Float", value: 0.1 })],
      outputs: [pin("geometry", "Geometry", geometry(), "Output")],
    },
    {
      kind: "transform.rectangular_array", title: "Rectangular Array", category: "Transform", is_pure: true,
      description: "Native three-dimensional array along three orthogonal world steps. Axis counts include the original station; X varies fastest.",
      inputs: [
        pin("geometry", "Geometry", geometry()), pin("count_x", "Count X", count(2)), pin("count_y", "Count Y", count(2)),
        pin("count_z", "Count Z", count(1)), pin("step_x", "Step X", vec(3, 0, 0)), pin("step_y", "Step Y", vec(0, 3, 0)),
        pin("step_z", "Step Z", vec(0, 0, 3)),
      ],
      outputs: [pin("geometry", "Geometry", geometry(), "Output")],
    },
  ];
}
