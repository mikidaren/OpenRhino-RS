/** UI projection only: not a parser DTO, command plan, durable document data or write receipt.
 * An eventual source adapter must map independently verified DXF evidence into this projection.
 * Each projection and witness address belongs to one opaque, never-reused live source scope. */
export type SheetSourceWitness = Readonly<{label:string; ref:string}>;
export type SheetRegionReadout = Readonly<{
  id:string;
  kind:"plan"|"elevation"|"section";
  confidence:"supported"|"candidate"|"conflict";
  /** Human-readable drawing-space address, not a world-placement coordinate. */
  region:string;
  witnesses:readonly SheetSourceWitness[];
}>;
type Observation<T> =
  | Readonly<{kind:"supported"; value:T; witnesses:readonly SheetSourceWitness[]}>
  | Readonly<{kind:"missing"|"conflict"; reason?:"section-title"; witnesses?:readonly SheetSourceWitness[]}>;
export type DrawingSheetReadout = Readonly<{
  regions:readonly SheetRegionReadout[];
  units:Observation<{name:string; metresPerSourceUnit:number}>;
  pairing:Observation<{planIds:readonly string[]; verticalId:string}>;
  height:Observation<{verticalId:string; baseMetres:number; topMetres:number; datumIds?:readonly [lower:string,upper:string]}> |
    Readonly<{kind:"missing";reason:"missingDatum";datumId:string|null;witnesses:readonly SheetSourceWitness[]}>;
}>;
export interface DrawingSheetReader {
  /** A revision identity keyed to active document, live source and local evidence.
   * Becoming unavailable, undo/clear, or reopening identical bytes must not resurrect an old identity. */
  currentScope():object|null;
  read(scope:object):Promise<DrawingSheetReadout|null>;
}
export type SheetQuestion = "regions"|"pairing"|"section-title-conflict"|"unit-conflict"|"units"|"height-conflict"|"height";
export type SheetPreviewView =
  | Readonly<{kind:"unavailable"|"expired"}>
  | Readonly<{kind:"review"; readout:DrawingSheetReadout; question:SheetQuestion|null; acknowledged:boolean}>;
export interface SheetPreviewLease {
  view():SheetPreviewView;
  /** Acknowledges this displayed preview in memory only; not confirmation to model. */
  acknowledge():boolean;
}

export function isAutomaticSheetWish(prompt:string):boolean {
  const text=prompt.trim().toLowerCase().replace(/[。！？.!?]+$/u,"").trim();
  return /^(?:请)?(?:给我)?(?:按照|根据|按)(?:当前)?图纸(?:进行)?建模$/u.test(text.replace(/\s/g,"")) ||
    /^(?:please )?(?:model|build) (?:from|using) (?:the )?(?:current )?drawing$/.test(text);
}

export function hasSheetSupport<T>(item:Extract<Observation<T>,{kind:"supported"}> |
    Readonly<{kind:"missing"|"conflict"}>): item is Extract<Observation<T>,{kind:"supported"}> {
  return item.kind==="supported" && hasWitness(item.witnesses);
}
export function hasWitness(items:readonly SheetSourceWitness[]):boolean {
  return items.length>0 && items.every(item=>!!item.label.trim() && !!item.ref.trim());
}
export function finiteHeight(base:number,top:number):boolean {
  return Number.isFinite(base) && Number.isFinite(top) && Number.isFinite(top-base) && top>base;
}

/** Present ambiguity with a single highest-priority question; details are evidence, not extra asks. */
export function firstSheetQuestion(readout:DrawingSheetReadout):SheetQuestion|null {
  const {regions,units,pairing,height}=readout;
  if (pairing.kind==="conflict" && pairing.reason==="section-title") return "section-title-conflict";
  const eligible=regions.filter(region=>region.confidence==="supported" &&
    !!region.id.trim() && !!region.region.trim() && hasWitness(region.witnesses));
  if (!eligible.some(region=>region.kind==="plan") || !eligible.some(region=>region.kind!=="plan")) return "regions";
  if (units.kind==="conflict") return "unit-conflict";
  if (!hasSheetSupport(units) || !units.value.name.trim() ||
    !Number.isFinite(units.value.metresPerSourceUnit) || units.value.metresPerSourceUnit<=0) return "units";
  const unique=regions.length===new Set(regions.map(region=>region.id)).size;
  if (!unique || !hasSheetSupport(pairing) || !pairing.value.planIds.length ||
    pairing.value.planIds.length!==new Set(pairing.value.planIds).size ||
    !pairing.value.planIds.every(id=>id!==pairing.value.verticalId &&
      eligible.some(region=>region.id===id && region.kind==="plan")) ||
    !eligible.some(region=>region.id===pairing.value.verticalId && region.kind!=="plan")) return "pairing";
  if (height.kind==="conflict") return "height-conflict";
  if (!hasSheetSupport(height) || height.value.verticalId!==pairing.value.verticalId ||
    !finiteHeight(height.value.baseMetres,height.value.topMetres)) return "height";
  return null;
}

function inert(kind:"unavailable"|"expired"):SheetPreviewLease {
  return {view:()=>({kind}), acknowledge:()=>false};
}

export async function loadSheetPreview(reader?:DrawingSheetReader):Promise<SheetPreviewLease> {
  if (!reader) return inert("unavailable");
  const getScope=()=>{
    try { return reader.currentScope(); }
    catch { return null; }
  };
  const scope=getScope();
  if (!scope) return inert("unavailable");
  const current=()=>getScope()===scope;
  let readout:DrawingSheetReadout|null;
  try { readout=await reader.read(scope); }
  catch { return inert(current() ? "unavailable" : "expired"); }
  if (!current()) return inert("expired");
  if (!readout) return inert("unavailable");
  // Runtime copy keeps a worker/host reuse from mutating evidence already reviewed.
  let frozen:DrawingSheetReadout;
  let question:SheetQuestion|null;
  try {
    frozen=structuredClone(readout);
    question=firstSheetQuestion(frozen);
  } catch {
    return inert("unavailable");
  }
  let acknowledged=false;
  return {
    view:()=> {
      if (!current()) return {kind:"expired"};
      return {kind:"review",readout:structuredClone(frozen),question,acknowledged};
    },
    acknowledge:()=> {
      if (!current() || question!==null || acknowledged) return false;
      acknowledged=true;
      return true;
    },
  };
}
