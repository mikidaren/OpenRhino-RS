import {readRetainedDxfAssets, type RetainedDxfAsset, type RetainedDxfAssets} from "./retainedDxfArchive";
import { cadDocumentToScene, type CadEntity, type CadImportOptions, type CadSceneImportResult } from "./tomoCad";
import type { CurveData } from "../types/blueprint";
import { circularSamples } from "./dxfCircularSamples";
import { measureRetainedDxfLinePreview } from "./retainedDxfLineLayout";
import { pruneRetainedDxfReference } from "./retainedDxfPrune";
import { planRetainedDxfLines } from "./retainedDxfLines";
import { retainedReferenceBounds, type DxfLineReference } from "./retainedDxfLineGraph";

type StagedReference =
  | {kind:"ready"; reference:DxfLineReference; editable:CadSceneImportResult;
      bounds:NonNullable<ReturnType<typeof retainedReferenceBounds>>;
      report:{retainedPlacements:number;paperRecords:number}}
  | {kind:"unsupported"; reason:"mixed-model"|"units-unconfirmed"|"no-visible-blocks"|"coordinates"|"limit"|"invalid-source"; detail?:string};

const circular=(e:CadEntity)=>e.kind==="ARC" || e.kind==="CIRCLE";
const MAX_CIRCULAR_POINTS=300_000;

function circularBoundary(e:CadEntity,c:CurveData, scale:number):boolean {
  const closed=e.kind==="CIRCLE";
  if (!e.center || e.arcAxes || !e.radius || c.closed!==closed || c.layer!==e.layer ||
      c.kind!==(closed ? "Circle" : "Arc")) return false;
  const sourceRadius=e.radius*scale, tolerance=Math.min(1e-7,sourceRadius*1e-7);
  if (!Number.isFinite(sourceRadius) || !(tolerance>0)) return false;
  const boundary=circularSamples(c.points.map(p=>[p.x,p.y,p.z]),closed,p=>p);
  if (!boundary || !(boundary.normal[2]>1-1e-12) ||
      !(Math.abs(boundary.radius-sourceRadius)<=tolerance) ||
      boundary.origin.some((v,i)=>!(Math.abs(v-e.center![i]*scale)<=tolerance))) return false;
  const nearAngle=(a:number,b:number|undefined)=>b!==undefined &&
    Math.abs(Math.atan2(Math.sin(a-b),Math.cos(a-b)))<=1e-7;
  return closed || (nearAngle(boundary.start,e.startAngle) && nearAngle(boundary.end,e.endAngle));
}

/** Detached opt-in candidate. Decline if any model-space source row imports
 * only partially, even when it is currently hidden or unchecked. Ordinary
 * regular import remains the separate, explicitly chosen action. */
export function stageRetainedDxfImport(source:string, options:CadImportOptions={}):StagedReference {
  try {
    const {reference:candidate,remainder,report}=planRetainedDxfLines(source,{...options,centerToOrigin:false});
    if (report.unhandled==="units-unconfirmed") return {kind:"unsupported",reason:"units-unconfirmed"};
    const unsupported=Object.keys(report.uncertifiedRootKinds);
    if (report.legacyInsertRecords && !unsupported.includes("INSERT")) unsupported.push("INSERT");
    if (unsupported.length || report.modelRecords!==report.retainedPlacements+report.legacyRootRecords ||
        remainder.entities.some(e=>e.kind!=="LINE" && e.kind!=="LWPOLYLINE" && !circular(e)))
      return {kind:"unsupported",reason:"mixed-model",detail:unsupported.join(", ")};
    if (!candidate) return {kind:"unsupported",reason:"no-visible-blocks"};

    // A shared style policy deliberately excludes noncontinuous source
    // layers used by a placement or stroke, not merely unused definitions.
    const used=new Set(remainder.entities.map(e=>e.layer));
    for (const p of candidate.placements) used.add(candidate.layers[p.layer].name);
    for (const def of candidate.definitions) {
      for (const s of def.strokes) used.add(candidate.layers[s.layer].name);
      for (const p of def.children) used.add(candidate.layers[p.layer].name);
    }
    if (remainder.layers.some(l=>used.has(l.name) && !/^CONTINUOUS$/i.test(l.linetype)))
      return {kind:"unsupported",reason:"mixed-model",detail:"noncontinuous CAD layer"};

    const reference=pruneRetainedDxfReference(candidate);
    const bounds=reference && retainedReferenceBounds(reference);
    if (!reference || !bounds) return {kind:"unsupported",reason:"no-visible-blocks"};
    measureRetainedDxfLinePreview(reference);
    const requested=options.includeLayers ? new Set(options.includeLayers) : null;
    const visible=remainder.layers.filter(l=>l.visible!==false && !l.frozen && (!requested || requested.has(l.name)));
    const includeLayers=visible.map(l=>l.name);
    const selected=new Set(includeLayers);
    const expected=remainder.entities.filter(e=>selected.has(e.layer));
    const circularRows=expected.filter(circular);
    if (circularRows.length) {
      const segments=Math.round(options.curveSegments ?? 32);
      const points=circularRows.reduce((n,e)=>n+1+segments*(e.kind==="CIRCLE"?2:1),0);
      if (!Number.isSafeInteger(segments) || segments<4 || segments>256 || points>MAX_CIRCULAR_POINTS)
        return {kind:"unsupported",reason:"limit",detail:"editable circular sample limit"};
    }
    const editable=cadDocumentToScene(remainder,{...options,includeLayers,centerToOrigin:false});
    if (editable.curves.length!==expected.length || editable.meshes.length || editable.annotations.length)
      return {kind:"unsupported",reason:"mixed-model",detail:"editable conversion count mismatch"};
    for (const [i,e] of expected.entries()) if (circular(e) && !circularBoundary(e,editable.curves[i],editable.stats.scaleApplied))
      return {kind:"unsupported",reason:"coordinates",detail:"editable circular boundary could not be preserved"};

    const editableNames=new Set(editable.curves.map(c=>c.layer));
    const layers=editable.layers.filter(l=>editableNames.has(l.name));
    return {kind:"ready",reference,bounds,editable:{...editable,layers,stats:{...editable.stats,layers:layers.length}},
      report:{retainedPlacements:reference.placements.length,paperRecords:report.paperRecords}};
  } catch (e) {
    const detail=e instanceof Error ? e.message : "";
    return {kind:"unsupported",
      reason:/rebas|overflow/i.test(detail)?"coordinates":/limit|budget/i.test(detail)?"limit":"invalid-source",detail};
  }
}

/** Validate the complete proposed reference list before the host commits it. */
export function appendRetainedDxfAsset(current: RetainedDxfAssets, added: RetainedDxfAsset) {
  return readRetainedDxfAssets([...current, added]);
}
