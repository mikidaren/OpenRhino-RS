import type { BlueprintGraph, NodeInstance, PinValue } from "../../types/blueprint";

const oldPorts: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  "solid.paraboloid": { center: "origin" },
  "solid.truncated_pyramid": { base: "origin", sides: "count", bottom_radius: "radius", top_radius: "distance" },
};

function migrateParams(node: NodeInstance, aliases: Readonly<Record<string, string>>): Record<string, PinValue> {
  const params = { ...node.params };
  for (const [oldId, currentId] of Object.entries(aliases)) {
    if (params[currentId] === undefined && params[oldId] !== undefined) params[currentId] = params[oldId];
    delete params[oldId];
  }
  // Old Web presets advertised 5 m radius and 3 m height. Materialize
  // those defaults only for old Web pin identities, not native graphs.
  if (node.kind === "solid.paraboloid") {
    params.radius ??= { kind: "Float", value: 5 };
    params.height ??= { kind: "Float", value: 3 };
  }
  return params;
}

/** The archived Web editor used alternate names for these two native nodes.
 * Normalize known aliases on read/edit, before preview or Bake. Imported
 * custom labels, sampling metadata, IDs, order and unrelated nodes stay put.
 * If two wires address a native input the native ambiguity check still owns it. */
export function migrateNativePrimitivePorts(graph: BlueprintGraph): BlueprintGraph {
  const candidates = new Map<string, Readonly<Record<string, string>>>();
  const changedNodes = new Set<string>();
  for (const node of graph.nodes) {
    const aliases = Object.prototype.hasOwnProperty.call(oldPorts, node.kind) ? oldPorts[node.kind] : undefined;
    if (!aliases) continue;
    candidates.set(node.id, aliases);
    const sampledParaboloid = node.kind === "solid.paraboloid" &&
      (node.params.u_steps !== undefined || node.params.v_steps !== undefined) &&
      (node.params.radius === undefined || node.params.height === undefined);
    if (sampledParaboloid || Object.keys(aliases).some(key => Object.prototype.hasOwnProperty.call(node.params, key))) {
      changedNodes.add(node.id);
    }
  }
  if (!candidates.size) return graph;
  function canonicalInput(nodeId: string, pinId: string): string | undefined {
    const aliases = candidates.get(nodeId);
    return aliases && Object.prototype.hasOwnProperty.call(aliases, pinId) ? aliases[pinId] : undefined;
  }
  let wires = graph.wires;
  for (const [index, wire] of graph.wires.entries()) {
    const target = canonicalInput(wire.to_node, wire.to_pin);
    if (!target) continue;
    changedNodes.add(wire.to_node);
    if (wires === graph.wires) wires = graph.wires.slice();
    wires[index] = { ...wire, to_pin: target };
  }
  // A retained cluster interface is another reference to the same native
  // input, even when currently disconnected. Keep its public identity and
  // authored name; only the underlying endpoint follows the wire migration.
  let clusters = graph.clusters;
  for (const [index, cluster] of (graph.clusters ?? []).entries()) {
    let ports = cluster.ports;
    for (const [portIndex, port] of cluster.ports.entries()) {
      const target = port.direction === "Input" ? canonicalInput(port.nodeId, port.pinId) : undefined;
      if (!target) continue;
      changedNodes.add(port.nodeId);
      if (ports === cluster.ports) ports = cluster.ports.slice();
      ports[portIndex] = { ...port, pinId: target };
    }
    if (ports === cluster.ports) continue;
    const keys = new Set<string>();
    for (const port of ports) {
      const key = JSON.stringify([port.direction, port.nodeId, port.pinId]);
      if (keys.has(key)) throw Error("Blueprint cluster has duplicate native ports after alias migration.");
      keys.add(key);
    }
    if (clusters === graph.clusters) clusters = graph.clusters!.slice();
    clusters![index] = { ...cluster, ports };
  }
  if (!changedNodes.size) return graph;
  return { ...graph, wires, ...(clusters===graph.clusters?{}:{clusters}), nodes: graph.nodes.map(node => changedNodes.has(node.id)
    ? { ...node, params: migrateParams(node, candidates.get(node.id)!) } : node) };
}
