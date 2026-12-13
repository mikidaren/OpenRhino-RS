import type { CurveData, EvaluationResult, TriMeshData } from "../../types/blueprint";

interface Port { nodeId: string; portId: string }
export interface PreviewSource extends Port {
  /** Live evaluator styling only. Not copied into baked provenance. */
  automaticCoral?: true;
  /** Original index within this pin, before skipping empty list entries. */
  itemIndex: number;
  /** Actual receiving input for an explicit output node, not an arbitrary ancestor. */
  via?: Port;
}

export function withPreviewSource<T extends TriMeshData | CurveData>(geometry:T, previewSource:PreviewSource) {
  return {...geometry, previewSource};
}

/** Only the evaluation publisher may supply this. While stale, pending,
 * failed or replaced, pass null even if the last preview is still visible. */
export interface CurrentEvaluation { result: EvaluationResult; revision: number }
export type BakeRequest =
  | { kind:"all"; revision:number }
  | { kind:"node"; revision:number; nodeId:string; portId?:string; itemIndex?:number };

export type BakeSource = PreviewSource & { revision:number };
type Baked<T> = T & { bakeSource: BakeSource };

/** Historical annotation only; imported metadata never grants preview ownership. */
export function readBakeSource(value:unknown): BakeSource | undefined {
  if (!value || typeof value !== "object") return;
  const source = value as BakeSource;
  if (!validPort(source) || !validIndex(source.itemIndex) || !validIndex(source.revision) ||
      (source.via !== undefined && (!source.via || !validPort(source.via)))) return;
  const {nodeId,portId,itemIndex,revision,via} = source;
  return {nodeId,portId,itemIndex,revision,...(via ? {via:{nodeId:via.nodeId,portId:via.portId}} : {})};
}
type Resolution = { ok:true; meshes:Baked<TriMeshData>[]; curves:Baked<CurveData>[] }
  | { ok:false; reason:"stale"|"selection"|"unresolved"|"empty"|"failed" };

function validId(value:unknown): value is string {
  return typeof value === "string" && !!value.trim() && !value.includes("\0");
}
function validPort(port:Port) { return validId(port.nodeId) && validId(port.portId); }
function validIndex(n:number) { return Number.isSafeInteger(n) && n >= 0; }

export function resolveBlueprintBake(
  current: CurrentEvaluation | null,
  displayed: EvaluationResult | null,
  request: BakeRequest | null,
): Resolution {
  if (!request || (request.kind !== "node" && request.kind !== "all")) return {ok:false,reason:"selection"};
  if (!current || !displayed || current.result !== displayed || !validIndex(current.revision) ||
      current.revision !== request.revision) return {ok:false,reason:"stale"};
  if (request.kind === "node" && (!validId(request.nodeId) ||
      (request.portId !== undefined && !validId(request.portId)) ||
      (request.itemIndex !== undefined && (!request.portId || !validIndex(request.itemIndex))))) {
    return {ok:false,reason:"selection"};
  }
  if (displayed.diagnostics.some(d => /error/i.test(d.severity))) return {ok:false,reason:"failed"};

  // A missing owner can conceal a second item of the selected output.
  // Never infer one from mesh names, preview prefixes, or array order.
  const seen = new Set<string>();
  const meshes:Baked<TriMeshData>[] = [];
  const curves:Baked<CurveData>[] = [];
  for (const geometry of [...displayed.meshes,...displayed.curves]) {
    const source = (geometry as {previewSource?:PreviewSource}).previewSource;
    if (!source || !validPort(source) || !validIndex(source.itemIndex) ||
        (source.via !== undefined && (!source.via || !validPort(source.via)))) {
      return {ok:false,reason:"unresolved"};
    }
    const direct = request.kind === "node" && source.nodeId === request.nodeId;
    const port = direct || !source.via ? source : source.via;
    if (request.kind === "node" && (port.nodeId !== request.nodeId ||
        (request.portId !== undefined && request.portId !== port.portId) ||
        (request.itemIndex !== undefined && request.itemIndex !== source.itemIndex))) continue;
    const key = JSON.stringify([port.nodeId,port.portId,source.itemIndex]);
    if (seen.has(key)) return {ok:false,reason:"unresolved"};
    seen.add(key);
    const bakeSource = readBakeSource({...source,revision:current.revision})!;
    if ("positions" in geometry) {
      if (!geometry.positions.length) return {ok:false,reason:"empty"};
      const {previewSource:_, ...mesh} = geometry as TriMeshData & {previewSource:PreviewSource};
      meshes.push({...mesh,bakeSource});
    } else {
      if (geometry.points.length < 2) return {ok:false,reason:"empty"};
      const {previewSource:_, ...curve} = geometry as CurveData & {previewSource:PreviewSource};
      curves.push({...curve,bakeSource});
    }
  }
  return meshes.length || curves.length ? {ok:true,meshes,curves} : {ok:false,reason:"empty"};
}
