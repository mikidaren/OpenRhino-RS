import { cadDocumentToScene, type CadImportOptions, type CadSceneImportResult } from "./tomoCad";
import { measureRetainedDxfLinePreview } from "./retainedDxfLineLayout";
import { pruneRetainedDxfReference } from "./retainedDxfPrune";
import { planRetainedDxfLines, retainedReferenceBounds, type DxfLineReference } from "./retainedDxfLines";

type StagedReference =
  | {kind:"ready"; reference:DxfLineReference; editable:CadSceneImportResult;
      bounds:NonNullable<ReturnType<typeof retainedReferenceBounds>>;
      report:{retainedPlacements:number;paperRecords:number}}
  | {kind:"unsupported"; reason:"mixed-model"|"units-unconfirmed"|"no-visible-blocks"|"coordinates"|"limit"|"invalid-source"; detail?:string};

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
        remainder.entities.some(e=>e.kind!=="LINE" && e.kind!=="LWPOLYLINE"))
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
    const expected=remainder.entities.filter(e=>selected.has(e.layer)).length;
    const editable=cadDocumentToScene(remainder,{...options,includeLayers,centerToOrigin:false});
    if (editable.stats.curves!==expected || editable.meshes.length || editable.annotations.length)
      return {kind:"unsupported",reason:"mixed-model",detail:"line conversion count mismatch"};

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
