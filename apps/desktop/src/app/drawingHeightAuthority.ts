/** Geometry-fit tests validate an extrusion, not the component it represents.
 * Until the section reader can bind both component ends to the selected
 * profiles, no source below authorizes a construction-height edit. */
export type DrawingHeightIntent = "component-model" | "reference";
type Clue =
  | Readonly<{kind:"manual";text:string}>
  | Readonly<{kind:"object-nominal";metres:number}>
  | Readonly<{kind:"sheet-storey";baseMetres:number;topMetres:number}>;

export type DrawingHeightAuthority =
  | Readonly<{kind:"needs-component-bounds"}>
  | Readonly<{kind:"needs-manual-height"}>
  | Readonly<{kind:"reference-only";text:string;metres:number}>;

export const CAD_REFERENCE_EXTRUSION = "CAD reference extrusion - unverified height";

export function drawingHeightAuthority(intent:DrawingHeightIntent,clue:Clue):DrawingHeightAuthority {
  if(intent==="component-model") return {kind:"needs-component-bounds"};
  // Numbers without an explicit manual source never prefill the prototype.
  if(clue.kind!=="manual") return {kind:"needs-manual-height"};
  const text=clue.text.trim();
  const match=/^(\d+(?:\.\d+)?|\.\d+)\s*(mm|cm|m|毫米|厘米|米)$/i.exec(text);
  if(!match) return {kind:"needs-manual-height"};
  const unit=match[2]!.toLowerCase();
  const metres=Number(match[1])/(unit==="mm"||unit==="毫米"?1000:unit==="cm"||unit==="厘米"?100:1);
  return Number.isFinite(metres) && metres>0 ? {kind:"reference-only",text,metres} : {kind:"needs-manual-height"};
}
