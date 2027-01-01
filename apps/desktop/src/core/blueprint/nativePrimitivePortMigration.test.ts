import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { buildCatalog, fv, iv, vecPin } from "./catalog";
import { migrateNativePrimitivePorts } from "./nativePrimitivePortMigration";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import { projectBlueprintClusters, resolveBlueprintClusterPort } from "./blueprintClusters";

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

  it("cold opens and migrates a cluster's archived crossing and disconnected input aliases together", () => {
    const old = graph([node("v", "input.vec3"), node("shape", "solid.truncated_pyramid")],
      [{id:"cross",from_node:"v",from_pin:"value",to_node:"shape",to_pin:"base"}]);
    old.clusters = [{id:"cluster",name:"Reusable shape",position:[0,0],nodeIds:["shape"],ports:[
      {id:"base-id",name:"Custom base",direction:"Input",pinType:"Vec3",nodeId:"shape",pinId:"base"},
      {id:"radius-id",name:"Custom radius",direction:"Input",pinType:"Float",nodeId:"shape",pinId:"bottom_radius"},
    ]}];
    const opened = deserializeTomo3DProject(serializeTomo3DProjectStrict({blueprint:old}));
    if (!opened.ok) throw Error(opened.error);
    const migrated = migrateNativePrimitivePorts(opened.project.blueprint);
    expect(projectBlueprintClusters(migrated,null).wires).toEqual([{...old.wires[0],to_node:"cluster",to_pin:"base-id"}]);
    expect(projectBlueprintClusters(migrated,"cluster").wires[0].to_pin).toBe("origin");
    expect(migrated.clusters![0].ports).toEqual([
      {...old.clusters[0].ports[0],pinId:"origin"}, {...old.clusters[0].ports[1],pinId:"radius"},
    ]);
    expect(resolveBlueprintClusterPort(migrated,"cluster","radius-id","Input")).toEqual({nodeId:"shape",pinId:"radius"});
    expect(migrateNativePrimitivePorts(migrated)).toBe(migrated);
    expect(old.clusters[0].ports[0].pinId).toBe("base");
    const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict({blueprint:migrated}));
    if (!reopened.ok) throw Error(reopened.error);
    expect(reopened.project.blueprint.clusters).toEqual(migrated.clusters);
    expect(reopened.project.blueprint.wires).toEqual(migrated.wires);
  });
  it("normalizes disconnected paraboloid inputs without changing the published port identity", () => {
    const g = graph([node("p", "solid.paraboloid")]);
    g.clusters = [{id:"c",name:"Module",position:[0,0],nodeIds:["p"],ports:[
      {id:"retained",name:"Center",direction:"Input",pinType:"Vec3",nodeId:"p",pinId:"center"},
    ]}];
    const updated = migrateNativePrimitivePorts(g);
    expect(updated.clusters![0].ports[0]).toEqual({...g.clusters[0].ports[0],pinId:"origin"});
    expect(updated.nodes[0].params).toEqual({radius:fv(5),height:fv(3)});
    expect(updated.wires).toBe(g.wires);
    expect(migrateNativePrimitivePorts(updated)).toBe(updated);
    const duplicate = {...g,clusters:[{...g.clusters[0],ports:[...g.clusters[0].ports,
      {...g.clusters[0].ports[0],id:"duplicate",pinId:"origin"}]}]};
    expect(()=>migrateNativePrimitivePorts(duplicate)).toThrow("duplicate native ports");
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
