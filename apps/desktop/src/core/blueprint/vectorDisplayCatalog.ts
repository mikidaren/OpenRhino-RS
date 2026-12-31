import type { NodeSpec, Vec3 } from "../../types/blueprint";

export function buildVectorDisplayCatalog(): NodeSpec[] {
  const input = (id: "base" | "vector", value: Vec3): NodeSpec["inputs"][number] => ({
    id, name: id === "base" ? "Base" : "Vector", pin_type: "Vec3List", direction: "Input",
    default_value: { kind: "Vec3List", value: [value] },
  });
  return [{
    kind: "vector.display", title: "Vector Display", category: "Math", is_pure: true,
    description: "Read-only world-space vectors at base points; matches lists by repeating the shorter last item. No geometry or data output.",
    inputs: [input("base", { x: 0, y: 0, z: 0 }), input("vector", { x: 1, y: 0, z: 0 })],
    outputs: [],
  }];
}
