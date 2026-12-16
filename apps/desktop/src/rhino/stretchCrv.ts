import type { LayerState, Pt } from "../app/types";
import type { CurveData, Vec3 } from "../types/blueprint";

export interface StretchCurveScope {
  curves: readonly CurveData[];
  selectedMeshes: readonly string[];
  selectedCurves: readonly string[];
  hiddenCurves: readonly string[];
  lockedCurves: readonly string[];
  layers: readonly LayerState[];
  groups: readonly { ids: readonly string[] }[];
  blockMembers: ReadonlyMap<string, string>;
  historyLinks: ReadonlyMap<string, string>;
  previewCurves: readonly CurveData[];
  unsupportedMode: boolean;
}

type Args = { factor: number; axis: Pt; center: Pt };
type Refusal = "mode" | "selection" | "ownership" | "shape" | "arguments" | "geometry";
type Plan =
  | { ok: false; reason: Refusal }
  | { ok: true; changed: CurveData; sceneCurves: CurveData[]; args: Args };

const DECIMAL = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
const ALIASES = new Map<string, "factor" | "axis" | "center">([
  ["factor","factor"], ["scale","factor"],
  ["axis","axis"], ["direction","axis"],
  ["center","center"], ["centre","center"], ["origin","center"], ["point","center"],
]);

function point(raw: string): Pt | undefined {
  const pieces = raw.replace(/^\((.*)\)$/,"$1").split(",");
  if (pieces.length !== 3 || !pieces.every(p => DECIMAL.test(p))) return undefined;
  const values = pieces.map(Number);
  return values.every(Number.isFinite) ? values as Pt : undefined;
}

/** Read only user-supplied values; catalog and malformed fallback values have no write authority. */
function explicitArgs(raw: string): Args | null {
  let factor: number | undefined, axis: Pt | undefined, center: Pt | undefined;
  for (const token of raw.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/)) {
    const [first, named, extra] = token.split("=");
    if (!first || extra !== undefined) return null;
    const value = named ?? first;
    const key = named === undefined
      ? value.includes(",") ? !axis ? "axis" : "center" : "factor"
      : ALIASES.get(first.toLowerCase());
    if (key === "factor" && factor === undefined && DECIMAL.test(value)) factor = Number(value);
    else if (key === "axis" && !axis) { axis = point(value); if (!axis) return null; }
    else if (key === "center" && !center) { center = point(value); if (!center) return null; }
    else return null;
  }
  if (factor === undefined || !Number.isFinite(factor) || factor <= 0 || factor === 1 || !axis || !center) return null;
  const largest = Math.max(Math.abs(axis[0]),Math.abs(axis[1]),Math.abs(axis[2]));
  if (largest === 0) return null;
  const scaled: Pt = [axis[0]/largest,axis[1]/largest,axis[2]/largest];
  const n = Math.hypot(...scaled);
  return {factor,axis:[scaled[0]/n,scaled[1]/n,scaled[2]/n],center};
}

const finite = (p: Vec3) => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z);
const distinct = (a: Vec3,b: Vec3) => a.x !== b.x || a.y !== b.y || a.z !== b.z;

/** Proposes one immutable replacement of the selected formal curve. No shared clone/affine route. */
export function stageStretchCrv(scope: StretchCurveScope, raw: string): Plan {
  if (scope.unsupportedMode) return {ok:false,reason:"mode"};
  if (scope.selectedMeshes.length || scope.selectedCurves.length !== 1 || !scope.selectedCurves[0])
    return {ok:false,reason:"selection"};
  const id = scope.selectedCurves[0];
  const eligible = scope.curves.filter(c => c.id === id);
  if (eligible.length !== 1) return {ok:false,reason:"ownership"};
  const source = eligible[0]!;
  const matchingLayers = scope.layers.filter(layer => layer.name === (source.layer ?? "Default"));
  const layer = matchingLayers[0];
  if (!layer || matchingLayers.length !== 1 || layer.layerHidden?.curveIds.includes(id) || layer.layerLocked?.curveIds.includes(id) ||
      scope.hiddenCurves.includes(id) || scope.lockedCurves.includes(id) ||
      scope.groups.some(group => group.ids.includes(id)) || scope.blockMembers.has(id) ||
      scope.historyLinks.has(id) || [...scope.historyLinks.values()].includes(id) || scope.previewCurves.some(curve => curve.id === id))
    return {ok:false,reason:"ownership"};
  if (source.closed || (source.kind !== "Line" && source.kind !== "Polyline") || source.points.length < 2 ||
      (source.kind === "Line" && source.points.length !== 2) || !source.points.every(finite) ||
      source.points.some((p,i) => i > 0 && !distinct(p,source.points[i-1]!)))
    return {ok:false,reason:"shape"};
  const args = explicitArgs(raw);
  if (!args) return {ok:false,reason:"arguments"};
  const {factor, axis:[x,y,z], center:[cx,cy,cz]} = args;
  const points = source.points.map(p => {
    const offset = ((p.x-cx)*x+(p.y-cy)*y+(p.z-cz)*z)*(factor-1);
    return {x:p.x+x*offset,y:p.y+y*offset,z:p.z+z*offset};
  });
  if (!points.every(finite) || points.some((p,i) => i > 0 && !distinct(p,points[i-1]!)) ||
      !points.some((p,i) => distinct(p,source.points[i]!))) return {ok:false,reason:"geometry"};
  const changed = {...source,points};
  return {ok:true,changed,sceneCurves:scope.curves.map(curve => curve === source ? changed : curve),args};
}
