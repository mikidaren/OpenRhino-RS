export type DrawingUnits = "mm"|"cm"|"m"|"in"|"ft";
export const DRAWING_UNITS:readonly DrawingUnits[]=["mm","cm","m","in","ft"];
export interface AgentAttachment {
  id:string;name:string;kind:string;
  state?:"local"|"needs_local_recognition"|"recognized";
  bytes?:number;sha256?:string;message?:string;
  pageCount?:number|null;sourceUnits?:string|null;
  recognizedRows?:number|null;unsupportedRows?:number|null;
  sourceInsunits?:number;omittedSourceRecords?:number;omittedSessionSegments?:number;excludedBlockRecords?:number;
  page?:number;scale?:number;units?:DrawingUnits;
}
export type AttachmentOptions=Pick<AgentAttachment,"page"|"scale"|"units">;
export type DrawingProblem="singleDrawingOnly"|"recognitionPending"|"pageRequired"|"unitsRequired"|"scaleInvalid"|"derivedGrantRequired"|"localOnly"|"quickOnly"|"dwgArchitectureUnavailable";
export function isCadDrawing(a:AgentAttachment){return a.kind==="dwg"||a.kind==="dxf";}
export function isDrawing(a:AgentAttachment){return a.kind==="pdf"||isCadDrawing(a);}
const integer=(x:unknown):x is number=>typeof x==="number"&&Number.isSafeInteger(x)&&x>0;
export function validPdfPage(a:AgentAttachment):boolean{
  return integer(a.pageCount)&&integer(a.page)&&a.page<=a.pageCount;
}
export function validPdfScale(scale:number|undefined):boolean{
  return scale===undefined||(integer(scale)&&scale<=100000);
}
/** No guessed page count or declared units. Only a single native-confirmed page
 * is selected by default; a scale remains an explicit nominal assumption. */
export function initializeAttachment(a:AgentAttachment):AgentAttachment{
  const {page:_page,scale:_scale,units:_units,...descriptor}=a;
  return {...descriptor,...(a.kind==="pdf"&&a.state==="recognized"&&a.pageCount===1?{page:1}:{})};
}
export function attachmentReference(a:AgentAttachment){
  const {id,name,kind}=a;
  return {id,name,kind,
    ...(kind==="pdf"&&validPdfPage(a)?{page:a.page}:{}),
    ...(kind==="pdf"&&a.scale!==undefined&&validPdfScale(a.scale)?{scale:a.scale}:{}),
    ...(isCadDrawing(a)&&a.sourceUnits==="Unitless"&&a.units&&DRAWING_UNITS.includes(a.units)?{units:a.units}:{})};
}
export function drawingProblem(attachments:readonly AgentAttachment[],grants:{derivedText:boolean;publicResearch:boolean;images?:boolean},mode:"quick"|"professional",dwgArchitectureAvailable=false,dwgProfessionalAvailable=false):DrawingProblem|undefined{
  const drawings=attachments.filter(isDrawing);
  if(!drawings.length)return;
  if(drawings.length!==1||attachments.length!==1)return "singleDrawingOnly";
  const a=drawings[0];
  if(a.state!=="recognized")return "recognitionPending";
  if(a.kind==="pdf"&&!validPdfPage(a))return "pageRequired";
  if(a.kind==="pdf"&&!validPdfScale(a.scale))return "scaleInvalid";
  if(isCadDrawing(a)&&!a.sourceUnits)return "recognitionPending";
  if(a.kind==="dwg"&&grants.images&&!dwgArchitectureAvailable)return "dwgArchitectureUnavailable";
  const visualConcept=a.kind==="dwg"&&grants.images&&dwgArchitectureAvailable;
  if(isCadDrawing(a)&&a.sourceUnits==="Unitless"&&(!a.units||!DRAWING_UNITS.includes(a.units))&&!visualConcept)return "unitsRequired";
  if(mode!=="quick"&&!(visualConcept&&dwgProfessionalAvailable))return "quickOnly";
  if(grants.publicResearch)return "localOnly";
  if(!grants.derivedText)return "derivedGrantRequired";
}
