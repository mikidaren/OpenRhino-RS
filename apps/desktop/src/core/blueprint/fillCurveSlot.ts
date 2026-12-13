import type { BlueprintGraph, CurveData, NodeInstance } from "../../types/blueprint";

export function isEmptyCurveSlot(node: NodeInstance | undefined): node is NodeInstance {
  const points = node?.params.points_json;
  return node?.kind === "curve.polyline" && points?.kind === "String" && points.value.trim() === "[]";
}

/** A one-time copy of scene coordinates, never a link to a Rhino ID or a filename. */
export function fillCurveSlot(
  graph: BlueprintGraph, slot: NodeInstance, selection: readonly CurveData[],
): BlueprintGraph | null {
  if (selection.length !== 1 || !isEmptyCurveSlot(slot) ||
      !graph.nodes.includes(slot) || graph.nodes.filter(n => n.id === slot.id).length !== 1 ||
      graph.wires.some(w => w.to_node === slot.id)) return null;

  const curve = selection[0];
  if (!curve.id?.trim() || typeof curve.closed !== "boolean" ||
      !["LINE", "LWPOLYLINE", "POLYLINE", "RECTANGLE", "POLYGON"].includes(curve.kind?.toUpperCase()) ||
      !Array.isArray(curve.points)) return null;
  const points: number[][] = [];
  for (const p of curve.points) {
    // Early CAD imports stored coordinate triples; never infer missing Z.
    const xyz = Array.isArray(p) ? p : [p?.x, p?.y, p?.z];
    if (xyz.length !== 3 || !Number.isFinite(xyz[0]) || !Number.isFinite(xyz[1]) || !Number.isFinite(xyz[2])) return null;
    points.push(xyz);
  }
  if (new Set(points.map(p => p.join(","))).size < (curve.closed ? 3 : 2)) return null;
  const params: NodeInstance["params"] = {
    ...slot.params,
    points_json: {kind:"String", value:JSON.stringify(points)},
    closed: {kind:"Bool", value:curve.closed},
  };
  return {...graph, nodes:graph.nodes.map(n => n === slot ? {...n, params} : n)};
}
