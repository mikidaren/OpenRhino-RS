import type { IfcAssignment } from "../app/kernelDocumentGraphV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { Semantic, Item } from "./index";

import { guidOf } from "./mapped";
export const types = {
  beam: "BEAM JOIST HOLLOWCORE LINTEL SPANDREL T_BEAM",
  slab: "FLOOR ROOF LANDING BASESLAB",
  column: "COLUMN PILASTER",
  wall: "MOVABLE PARAPET PARTITIONING PLUMBINGWALL SHEAR SOLIDWALL STANDARD POLYGONAL ELEMENTEDWALL",
  door: "DOOR GATE TRAPDOOR",
  window: "WINDOW SKYLIGHT LIGHTDOME",
  curtain_wall: "",
  stair:
    "STRAIGHT_RUN_STAIR TWO_STRAIGHT_RUN_STAIR QUARTER_TURN_STAIR HALF_TURN_STAIR SPIRAL_STAIR",
  stair_flight: "STRAIGHT WINDER SPIRAL CURVED FREEFORM",
  railing: "HANDRAIL GUARDRAIL BALUSTRADE",
  footing: "CAISSON_FOUNDATION FOOTING_BEAM PAD_FOOTING PILE_CAP STRIP_FOOTING",
  roof: "FLAT_ROOF SHED_ROOF GABLE_ROOF HIP_ROOF FREEFORM",
};
export const ifcName = (key: string) =>
  "Ifc" +
  key
    .split("_")
    .map((x) => x[0].toUpperCase() + x.slice(1))
    .join("");
export function storeys(labels?: Map<string, Semantic>) {
  const floors = new Map<string, NonNullable<Semantic["floor"]>>();
  if (labels instanceof Map) {
    labels.forEach(({ floor }) => {
      if (floor?.key) floors.set(floor.key, floor);
    });
  }
  return floors;
}
export function applyAssignments(
  graph: KernelReadProjectionV2["documentGraph"],
  labels?: Map<string, Semantic>,
) {
  if (graph?.status !== "ready" || !Array.isArray(graph.ifc) || !graph.ifc.length)
    return labels;
  const result = new Map(labels),
    floors = storeys(labels);
  const byId = new Map<string, string>();
  for (const o of graph.objects ?? [])
    if (o?.id != null) byId.set(String(o.id), String(o.entityId ?? ""));
  for (const i of graph.instances ?? [])
    if (i?.owner?.kind === "model") {
      const guid = guidOf(String(i.id ?? ""));
      if (guid) byId.set(String(i.id), "ifc4:" + guid);
    }
  for (const row of graph.ifc) {
    if (!row?.id) continue;
    const id = byId.get(String(row.id));
    if (!id) continue;
    const guid = id.replace(/^ifc(?:4|2x3):/i, "");
    const original = labels instanceof Map ? labels.get(guid) : undefined;
    result.set(guid, {
      ...original,
      guid,
      tag: original?.tag ?? "",
      floor: row.storey ? floors.get(row.storey) : original?.floor,
      type: row.class
        ? ifcName(row.class).toUpperCase()
        : (original?.type ?? ""),
      subtype: row.class ? (row.predefined ?? "") : (original?.subtype ?? ""),
    });
  }
  return result;
}
export function assignments(
  items: Item[],
  prior: readonly IfcAssignment[] | undefined,
  cls: string,
  subtype: string,
  storey: string,
) {
  const safeItems = Array.isArray(items) ? items : [];
  const existing = new Map(
    Array.isArray(prior) ? prior.map((r) => [r.id, r]) : [],
  );
  return safeItems.map((item) => {
    const id = item?.objectId;
    const old = existing.get(id);
    return {
      id,
      class: cls || old?.class || null,
      predefined: cls ? subtype || null : (old?.predefined ?? null),
      storey: storey || old?.storey || null,
    };
  });
}
