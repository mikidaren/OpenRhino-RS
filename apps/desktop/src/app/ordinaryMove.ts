import { readBakeSource } from "../core/blueprint/bakeOwnership";
import { translateCurve } from "../rhino/translateCurves";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { DocSnapshot, Pt } from "./types";

type MoveObject = CurveData | TriMeshData;

function plainFields(value: unknown, keys: readonly string[]) {
  if (!value || typeof value !== "object" ||
      ![Object.prototype, null].includes(Object.getPrototypeOf(value))) return null;
  const fields = Object.getOwnPropertyDescriptors(value);
  if (Reflect.ownKeys(value).some(key => typeof key !== "string" || !keys.includes(key))) return null;
  if (Object.values(fields).some(field => !("value" in field) || !field.enumerable)) return null;
  return Object.fromEntries(Object.entries(fields).map(([key, field]) => [key, field.value]));
}

function historicalSource(object: MoveObject) {
  const field = Object.getOwnPropertyDescriptor(object, "bakeSource");
  if (!field || ("value" in field && field.value === undefined)) return undefined;
  if (!("value" in field)) return null;
  const value = plainFields(field.value, ["nodeId","portId","itemIndex","revision","via"]);
  if (!value) return null;
  if (value.via !== undefined) {
    const via = plainFields(value.via, ["nodeId","portId"]);
    if (!via) return null;
    value.via = via;
  }
  return readBakeSource(value) ?? null;
}

// No placement ownership or history mutations here. Only same-ID translation
// of formal ordinary objects already authorized by the App.
export function stageOrdinaryMove(meshes: TriMeshData[], curves: CurveData[], ids: readonly string[], delta: Pt):
  Required<Pick<DocSnapshot,"sceneMeshes"|"sceneCurves"|"selectedMeshIds"|"selectedCurveIds">> | null {
  if (!delta.every(Number.isFinite) || delta.every(n => n === 0)) return null;
  const targets = new Set(ids);
  if (!targets.size || targets.size !== ids.length) return null;
  const moved = new Set<string>(), selectedMeshIds: string[] = [], selectedCurveIds: string[] = [];
  const [x,y,z] = delta;
  const point = ([a,b,c]: Pt): Pt => [a+x,b+y,c+z];
  try {
    const sceneMeshes = meshes.map(mesh => {
      if (!targets.has(mesh.id)) return mesh;
      if (moved.has(mesh.id)) throw Error("Duplicate Move ID.");
      moved.add(mesh.id);
      const bakeSource = historicalSource(mesh);
      if (bakeSource === null) throw Error("Invalid historical Bake source.");
      const positions = mesh.positions.map(point), edges = mesh.edges.map(point);
      if (!positions.length || ![positions, edges, mesh.normals].every(points =>
        points.every(p => p.every(Number.isFinite)))) throw Error("Invalid mesh translation.");
      selectedMeshIds.push(mesh.id);
      // A pure translation leaves normals, topology and appearance untouched.
      return {...mesh, positions, edges, ...(bakeSource ? {bakeSource} : {})};
    });
    const sceneCurves = curves.map(curve => {
      if (!curve.id || !targets.has(curve.id)) return curve;
      if (moved.has(curve.id) || (curve.kind !== "Line" && curve.kind !== "Polyline"))
        throw Error("Invalid ordinary curve.");
      moved.add(curve.id);
      const bakeSource = historicalSource(curve);
      if (bakeSource === null) throw Error("Invalid historical Bake source.");
      const translated = translateCurve(curve, delta);
      if (translated.points.length < 2 || !translated.points.every(p =>
        [p.x,p.y,p.z].every(Number.isFinite))) throw Error("Invalid curve translation.");
      selectedCurveIds.push(curve.id);
      return bakeSource ? {...translated, bakeSource} : translated;
    });
    return moved.size === targets.size ? {sceneMeshes, sceneCurves, selectedMeshIds, selectedCurveIds} : null;
  } catch {
    return null;
  }
}
