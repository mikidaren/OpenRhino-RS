import {selectedCertificate} from "../app/selectedCadProfileCertificate";
import type {CadDrawingBatch} from "../app/aiDrawingEvidence";
import type {DrawingSheetReader,DrawingSheetReadout} from "./drawingSheetReadout";
import {bindManualSectionEvidence,type LiveSectionEvidence,type ManualSectionChoice} from "./manualSectionLinkEvidence";

type Live=Pick<LiveSectionEvidence,"drawing"|"selection"|"sessionMarker">;
type Source=Readonly<{reader:DrawingSheetReader;scopeForCadBatch(batch:CadDrawingBatch|null):object|null}>;
type Picked=Omit<ManualSectionChoice,"reviewedScope">;
type SectionOption=Omit<Picked,"profileId">;
type Linked=Omit<Extract<ReturnType<typeof bindManualSectionEvidence>,{kind:"read-only"}>,"isCurrent"|"kind">;
type View=
  | Readonly<{kind:"unavailable"|"expired";message:string}>
  | Readonly<{kind:"requires-selection";message:string;profileId:string;options:readonly SectionOption[]}>
  | Readonly<Linked&{kind:"linked-read-only";message:string}>;
type ViewModel=Readonly<{view():View;choose(choice:Picked):boolean}>;
const muted:Record<"unavailable"|"expired",string>={
  unavailable:"请选中一条可编辑的原图闭合轮廓，并核对同次导入的剖面和单位。",
  expired:"图纸、工程或选择已变化，旧关联作废。请重新核对。",
};
const terminal=(kind:"unavailable"|"expired"):ViewModel=>({
  view:()=>({kind,message:muted[kind]}),choose:()=>false,
});

/** Feed the same safe local readout the TOMO panel consumes. No file bytes,
 * raw report, scope, accepted model parameters or execution surface leave this view-model. */
export async function loadManualSectionLinkView(source:Source,readLive:()=>Live):Promise<ViewModel>{
  const before=readLive();
  const picked=selectedCertificate(before.drawing,before.selection);
  if(picked.kind!=="certified" || !before.selection.contour?.standalone || !before.selection.contour.writable)
    return terminal("unavailable");
  const scope=source.scopeForCadBatch(picked.batch);
  if(!scope || scope!==source.reader.currentScope()) return terminal("unavailable");

  let expired=false;
  const live=()=>{
    const now=readLive(),selection=now.selection;
    const cert=selectedCertificate(now.drawing,selection);
    if(expired || now.sessionMarker!==before.sessionMarker ||
      selection.session!==before.selection.session || selection.revision!==before.selection.revision ||
      selection.ownerIds!==before.selection.ownerIds || !selection.contour?.standalone || !selection.contour.writable ||
      cert.kind!=="certified" || cert.batch!==picked.batch || cert.cert!==picked.cert || cert.curveIds!==picked.curveIds ||
      source.scopeForCadBatch(cert.batch)!==scope || source.reader.currentScope()!==scope){
      expired=true;
      return null;
    }
    return now;
  };
  let readout:DrawingSheetReadout|null;
  try { readout=structuredClone(await source.reader.read(scope)); }
  catch { return terminal(live()?"unavailable":"expired"); }
  const now=live();
  if(!now) return terminal("expired");
  if(!readout || readout.height.kind!=="supported" || !readout.height.value.datumIds)
    return terminal("unavailable");
  const profileId=picked.cert.evidence.entityId;
  const {verticalId:sectionId,datumIds:[lowerDatumId,upperDatumId]}=readout.height.value;
  const option=Object.freeze({sectionId,lowerDatumId,upperDatumId});
  const evidence=(current:Live):LiveSectionEvidence=>({...current,cadSourceScope:scope,sheetSourceScope:scope,readout});
  // Validate the shown option using the same evidence rules, without creating a user association.
  if(bindManualSectionEvidence(evidence(now),{...option,profileId,reviewedScope:scope}).kind!=="read-only")
    return terminal("unavailable");
  let link:Extract<ReturnType<typeof bindManualSectionEvidence>,{kind:"read-only"}>|null=null;
  return {
    view(){
      const current=live();
      if(!current || (link && !link.isCurrent(evidence(current)))) return terminal("expired").view();
      if(!link) return {kind:"requires-selection",profileId,options:[option],
        message:"未自动推断这条轮廓对应哪一段剖面。请明确选择剖面编号和上下标高；只关联图纸依据，不建模。"};
      const {isCurrent:_check,kind:_kind,...fields}=link;
      return {...fields,kind:"linked-read-only",
        message:"剖面与轮廓的关系由你选择。此高度是原图的相对标高差，不是模型基准，不会创建或修改模型。"};
    },
    choose(choice){
      const current=live();
      if(!current) return false;
      const result=bindManualSectionEvidence(evidence(current),{...choice,reviewedScope:scope});
      if(result.kind!=="read-only") return false;
      link=result;
      return true;
    },
  };
}
