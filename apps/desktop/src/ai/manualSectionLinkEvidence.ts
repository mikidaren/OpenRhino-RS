import {selectedCertificate} from "../app/selectedCadProfileCertificate";
import type {DrawingScope} from "../app/aiDrawingEvidence";
import {firstSheetQuestion,type DrawingSheetReadout,type SheetSourceWitness} from "./drawingSheetReadout";
import type {ExtrudeSelection} from "./selectedExactExtrudeIntent";

/** Issued by the trusted local import host when both readers adopt the
 * same immutable file. Never inferred by joining names, ordinals or geometry. */
export type LiveSectionEvidence=Readonly<{
  cadSourceScope:object|null;
  sheetSourceScope:object|null;
  sessionMarker:number;
  drawing:DrawingScope|null;
  selection:ExtrudeSelection;
  readout:DrawingSheetReadout|null;
}>;
/** This DTO belongs to a completed user gesture on the shown review. */
export type ManualSectionChoice=Readonly<{
  reviewedScope:object;
  profileId:string;
  sectionId:string;
  lowerDatumId:string;
  upperDatumId:string;
}>;
type Failure=Readonly<{kind:"blocked";reason:"explicit-choice"|"different-source"|"units"|"profile"|"section"}>;
type ManualLink=Readonly<{
  kind:"read-only";
  relation:"user-selected-not-inferred";
  profileId:string;sectionId:string;lowerDatumId:string;upperDatumId:string;
  /** Observed relative distance, not a world placement or a write request. */
  sectionSpanMetres:number;
  witnesses:readonly SheetSourceWitness[];
  isCurrent(live:LiveSectionEvidence):boolean;
}>;

function verify(live:LiveSectionEvidence,choice:ManualSectionChoice):Failure|Readonly<{
  kind:"verified";sectionSpanMetres:number;witnesses:readonly SheetSourceWitness[];
  certificate:Extract<ReturnType<typeof selectedCertificate>,{kind:"certified"}>;
}>{
  if(!live.cadSourceScope || live.cadSourceScope!==live.sheetSourceScope || live.cadSourceScope!==choice.reviewedScope)
    return {kind:"blocked",reason:"different-source"};
  const result=selectedCertificate(live.drawing,live.selection), contour=live.selection.contour;
  if(result.kind==="blocked") return {kind:"blocked",reason:result.reason==="units"?"units":"profile"};
  if(!contour?.standalone || !contour.writable || result.cert.evidence.entityId!==choice.profileId)
    return {kind:"blocked",reason:"profile"};
  const projected=live.readout;
  if(!projected) return {kind:"blocked",reason:"section"};
  const question=firstSheetQuestion(projected);
  if(projected.units.kind!=="supported" || question==="units" || question==="unit-conflict" ||
    projected.units.value.metresPerSourceUnit!==result.cert.evidence.metreScale)
    return {kind:"blocked",reason:"units"};
  if(question!==null || projected.height.kind!=="supported" ||
      projected.height.value.verticalId!==choice.sectionId ||
      choice.lowerDatumId===choice.upperDatumId ||
      projected.height.value.datumIds?.[0]!==choice.lowerDatumId ||
      projected.height.value.datumIds?.[1]!==choice.upperDatumId)
    return {kind:"blocked",reason:"section"};
  const {baseMetres,topMetres}=projected.height.value;
  return {kind:"verified",sectionSpanMetres:topMetres-baseMetres,witnesses:projected.height.witnesses,certificate:result};
}

/** No mutation, provider, receipt, world Z, command or write capability.
 * A future editor may display the evidence; it may not infer a model action. */
export function bindManualSectionEvidence(live:LiveSectionEvidence,selection?:ManualSectionChoice):ManualLink|Failure{
  if(!selection) return {kind:"blocked",reason:"explicit-choice"};
  const choice=Object.freeze({...selection}), initial=verify(live,choice);
  if(initial.kind==="blocked") return initial;
  const witnesses=Object.freeze(initial.witnesses.map(w=>Object.freeze({...w})));
  const report=live.readout, doc=live.selection.session,revision=live.selection.revision,marker=live.sessionMarker;
  return Object.freeze({kind:"read-only",relation:"user-selected-not-inferred",
    profileId:choice.profileId,sectionId:choice.sectionId,lowerDatumId:choice.lowerDatumId,upperDatumId:choice.upperDatumId,
    sectionSpanMetres:initial.sectionSpanMetres,witnesses,
    isCurrent(next:LiveSectionEvidence){
      if(next.readout!==report || next.selection.session!==doc || next.selection.revision!==revision || next.sessionMarker!==marker)
        return false;
      const now=verify(next,choice);
      return now.kind==="verified" && now.certificate.batch===initial.certificate.batch &&
        now.certificate.cert===initial.certificate.cert && now.certificate.curveIds===initial.certificate.curveIds &&
        now.sectionSpanMetres===initial.sectionSpanMetres && JSON.stringify(now.witnesses)===JSON.stringify(witnesses);
    },
  });
}
