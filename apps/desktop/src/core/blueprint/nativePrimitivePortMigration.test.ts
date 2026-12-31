import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { buildCatalog, fv, iv, vecPin } from "./catalog";
import { migrateNativePrimitivePorts } from "./nativePrimitivePortMigration";

const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, position: [0, 0], params, label: "用户标签" });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1.0", name: "Old Web draft", description: "", nodes, wires });

describe("legacy Web ports for native primitives", () => {
  it("renames the archived paraboloid center and keeps dimensions and saved display sampling", () => {
    const sample = graph([node("p", "solid.paraboloid", {center: vecPin(4, 2, 3), radius: fv(7), u_steps: iv(30)})]);
    const migrated = migrateNativePrimitivePorts(sample);
    expect(migrated.nodes[0]).toMatchObject({ id:"p", label:"用户标签", params: {
      origin: vecPin(4, 2, 3), radius: fv(7), height: fv(3), u_steps: iv(30),
    } });
    expect(sample.nodes[0].params.center).toEqual(vecPin(4, 2, 3));
    expect(migrated.nodes[0].params.center).toBeUndefined();
    expect(migrateNativePrimitivePorts(migrated)).toBe(migrated);
  });

  it("preserves legacy default dimensions when only old sampling settings were saved", () => {
    const sparse = graph([node("p", "solid.paraboloid", { v_steps: iv(12) })]);
    const migrated = migrateNativePrimitivePorts(sparse);
    expect(migrated.nodes[0].params).toEqual({ v_steps: iv(12), radius: fv(5), height: fv(3) });
    expect(migrateNativePrimitivePorts(migrated)).toBe(migrated);
  });

  it("migrates archived frustum parameters and actual wire endpoints without losing 30-degree rotation", () => {
    const number = node("n", "input.float_literal", { value: fv(0.75) });
    const old = node("shape", "solid.truncated_pyramid", {
      base: vecPin(1, 2, 3), sides: iv(6), bottom_radius: fv(5), top_radius: fv(1.5),
      height: fv(4), rotation_deg: fv(30), v_steps: iv(4),
    });
    const connection = { id: "w0", from_node: "n", from_pin: "value", to_node: "shape", to_pin: "top_radius" };
    const migrated = migrateNativePrimitivePorts(graph([number, old], [connection]));
    expect(migrated.nodes[0]).toBe(number);
    expect(migrated.nodes[1].params).toEqual({
      origin: vecPin(1, 2, 3), count: iv(6), radius: fv(5), distance: fv(1.5),
      height: fv(4), rotation_deg: fv(30), v_steps: iv(4),
    });
    expect(migrated.wires).toEqual([{ ...connection, to_pin: "distance" }]);
    expect(connection.to_pin).toBe("top_radius");
  });

  it("leaves fresh canonical graphs unchanged and offers the exact native editable parameters", () => {
    const spec = buildCatalog();
    expect(spec.find(n => n.kind === "solid.paraboloid")?.inputs.map(p => p.id)).toEqual(["origin", "radius", "height"]);
    expect(spec.find(n => n.kind === "solid.truncated_pyramid")?.inputs.map(p => p.id))
      .toEqual(["origin", "radius", "height", "count", "distance", "rotation_deg"]);
    const fresh = graph([node("new", "solid.paraboloid", { origin: vecPin(0, 0, 0) })]);
    expect(migrateNativePrimitivePorts(fresh)).toBe(fresh);
  });
});
