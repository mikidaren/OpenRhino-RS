import { calibrateCadByKnownLength } from "./calibrateCadByKnownLength";
import { buildMixedCadContourEvidence } from "./mixedCadContourEvidence";
import type { PreviewCalibrationRequest, RawCadCalibrationEndpoint, SourceTag } from "./calibrationRawPreview";
import { decodeDxfImport } from "./decodeDxfImport";
import { cadDocumentToScene, parseDxfText, type CadEntity, type CadSceneImportResult } from "./tomoCad";
import type { Vec3 } from "../types/blueprint";

type Point = readonly [number,number,number];
type Identity = Readonly<{ ordinal:number; layer:string; handle?:string }>;
type RawLine = Identity & Readonly<{ kind:"LINE"; start:Point; end:Point }>;
type RawArc = Identity & Readonly<{ kind:"ARC"; center:Point; radius:number; startDegrees:number; endDegrees:number }>;
type RawText = Identity & Readonly<{ kind:"TEXT"; insertion:Point; value:string; height:number; rotation:number }>;
export type MixedCadRecord = RawLine | RawArc | RawText;

type Field = { code:number; raw:string };
const MAX_BYTES = 4*1024*1024, MAX_RECORDS = 12_000, ARC_SEGMENTS = 32;
const DEG = Math.PI/180, TAU = 2*Math.PI;
const common = new Set([5,6,8,39,48,60,62,67,100,210,220,230,330,370,410]);
const geometry = {
  LINE:new Set([10,20,30,11,21,31]),
  ARC:new Set([10,20,30,40,50,51]),
  TEXT:new Set([1,7,10,20,30,40,41,50,51,71,72,73]),
};
const subclasses = {
  LINE:new Set(["AcDbEntity","AcDbLine"]),
  ARC:new Set(["AcDbEntity","AcDbCircle","AcDbArc"]),
  TEXT:new Set(["AcDbEntity","AcDbText"]),
};
const sections = new Set(["HEADER","TABLES","CLASSES","BLOCKS","ENTITIES","OBJECTS","THUMBNAILIMAGE"]);
const error = (reason:string, ordinal?:number): never => {
  throw new Error("CAD_MIXED_" + reason + (ordinal === undefined ? "" : " record " + ordinal));
};
const same = (p:readonly number[] | undefined,q:Point) => p?.length === 3 && q.every((n,i)=>n===p[i]);
const tuple = (p:Vec3): Point => [p.x,p.y,p.z];
const distinct = (p:Point,q:Point) => p.some((n,i)=>n!==q[i]);
const translateByScale = (p:Point,k:number): Point => [p[0]*k,p[1]*k,p[2]*k];
const distance = (p:Point,q:Point) => Math.hypot(p[0]-q[0],p[1]-q[1],p[2]-q[2]);

function readRecord(kind:string, fields:readonly Field[], ordinal:number): MixedCadRecord {
  if (kind !== "LINE" && kind !== "ARC" && kind !== "TEXT")
    return error("UNSUPPORTED_ENTITY_" + (/^[A-Z0-9_]{1,32}$/.test(kind) ? kind : "UNKNOWN"),ordinal);
  const byCode = new Map<number,string>();
  for (const {code,raw} of fields) {
    if (code===999) continue;
    if (code===100) {
      if (!subclasses[kind].has(raw.trim())) return error("UNSUPPORTED_SUBCLASS",ordinal);
      continue; // TEXT is permitted to repeat AcDbText.
    }
    if (!common.has(code) && !geometry[kind].has(code)) return error("UNSUPPORTED_FIELD_" + code,ordinal);
    if (byCode.has(code)) return error("DUPLICATE_FIELD_" + code,ordinal);
    byCode.set(code,raw);
  }
  const str = (code:number) => byCode.get(code)?.trim();
  const n = (code:number, fallback?:number):number => {
    const text = str(code);
    if (text===undefined && fallback!==undefined) return fallback;
    if (!text || !/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(text))
      return error("INVALID_NUMBER_" + code,ordinal);
    const value = Number(text);
    if (!Number.isFinite(value)) return error("INVALID_NUMBER_" + code,ordinal);
    return value;
  };
  if (n(67,0)!==0 || (byCode.has(410) && str(410)?.toUpperCase()!=="MODEL"))
    return error("PAPER_SPACE",ordinal);
  if (n(60,0)!==0 || n(39,0)!==0 || n(210,0)!==0 || n(220,0)!==0 || n(230,1)!==1)
    return error("UNSUPPORTED_GEOMETRY",ordinal);
  if (!/^(BYLAYER|CONTINUOUS)$/i.test(str(6)??"BYLAYER") || ![7,256].includes(n(62,256)) ||
      n(370,-1)!==-1 || n(48,1)!==1) return error("UNSUPPORTED_STYLE",ordinal);
  const layer = str(8);
  if (!layer || layer.length>100 || /[\x00-\x1f\x7f]/.test(layer)) return error("LAYER",ordinal);
  const handle = str(5)?.toUpperCase();
  if (handle!==undefined && !/^[1-9A-F][0-9A-F]{0,15}$/.test(handle)) return error("HANDLE",ordinal);
  const base = {ordinal,layer,...(handle ? {handle} : {})};
  const point = (code:number, zOptional=false):Point =>
    Object.freeze([n(code),n(code+10),n(code+20,zOptional ? 0 : undefined)] as const);
  if (kind==="LINE") {
    const start=point(10), end=point(11);
    if (start[2]!==end[2] || !distinct(start,end) || !Number.isFinite(distance(start,end))) return error("LINE",ordinal);
    return Object.freeze({...base,kind,start,end});
  }
  if (kind==="ARC") {
    const center=point(10,true), radius=n(40), startDegrees=n(50), endDegrees=n(51);
    const signed=endDegrees-startDegrees, sweep=(signed>0 ? signed : signed+360)*DEG;
    if (!(radius>0) || startDegrees<0 || startDegrees>360 || endDegrees<0 || endDegrees>360 ||
        !(sweep>0 && sweep<TAU-1e-6) || center.some(c=>!Number.isFinite(c+radius) || !Number.isFinite(c-radius)))
      return error("ARC",ordinal);
    return Object.freeze({...base,kind,center,radius,startDegrees,endDegrees});
  }
  const value=byCode.get(1), height=n(40), rotation=n(50,0);
  // Restrict to plain, left-baseline text. Do not equate imported plain
  // content with DXF font/width/alignment/inline-formatting fidelity.
  if (!value || value!==value.trim() || value.length>2048 || /[\x00-\x1f\x7f\\{}]|%%/.test(value) ||
      !(height>0) || n(41,1)!==1 || n(51,0)!==0 || n(71,0)!==0 || n(72,0)!==0 || n(73,0)!==0 ||
      !/^STANDARD$/i.test(str(7)??"STANDARD")) return error("TEXT",ordinal);
  return Object.freeze({...base,kind,insertion:point(10,true),value,height,rotation});
}

/** Inventory independent of the lossy general-purpose CAD parser. All raw
 * records are examined, even those the operator later excludes by layer. */
function readInventory(text:string): readonly MixedCadRecord[] {
  const lines = text.split(/\r\n|\n|\r/);
  while (lines.length && !lines[lines.length-1].trim()) lines.pop();
  const seen=new Set<string>(), handles=new Set<string>();
  const records:MixedCadRecord[]=[];
  let section="", kind="", eof=false, fields:Field[]=[];
  function finish(){
    if (!kind) return;
    if (records.length>=MAX_RECORDS) error("SIZE");
    const record=readRecord(kind,fields,records.length+1);
    if (record.handle && handles.has(record.handle)) error("DUPLICATE_HANDLE",record.ordinal);
    if (record.handle) handles.add(record.handle);
    records.push(record);
    kind=""; fields=[];
  }
  for(let i=0;i<lines.length;i+=2){
    const code=lines[i].trim(), raw=lines[i+1];
    if (raw===undefined || !/^\d{1,4}$/.test(code) || eof) return error("STRUCTURE");
    const c=Number(code), tag=raw.trim().toUpperCase();
    if (c===0 && tag==="SECTION"){
      if (section || lines[i+2]?.trim()!=="2") return error("STRUCTURE");
      section=lines[i+3]?.trim().toUpperCase()??"";
      if (!sections.has(section) || seen.has(section)) return error("STRUCTURE");
      seen.add(section); i+=2;
    } else if (c===0 && tag==="ENDSEC"){
      if (!section) return error("STRUCTURE");
      finish(); section="";
    } else if (c===0 && tag==="EOF"){
      if (section) return error("STRUCTURE");
      eof=true;
    } else if (!section) {
      if (c!==999) return error("STRUCTURE");
    } else if (section==="BLOCKS"){
      if (c!==999) return error("UNSUPPORTED_BLOCK_DEFINITION");
    } else if (section==="ENTITIES"){
      if (c===0) {
        finish();
        if (!tag) return error("STRUCTURE");
        kind=tag;
      } else if(c!==999){
        if (!kind || fields.length>=128) return error("STRUCTURE");
        fields.push({code:c,raw});
      }
    }
  }
  if (!eof || section || !records.some(r=>r.kind==="LINE")) return error("STRUCTURE");
  return Object.freeze(records);
}

function matchesParsed(r:MixedCadRecord,e:CadEntity) {
  if (e.kind!==r.kind || e.layer!==r.layer) return false;
  if (r.kind==="LINE") return same(e.start,r.start) && same(e.end,r.end);
  if (r.kind==="ARC") return same(e.center,r.center) && e.radius===r.radius && !e.arcAxes &&
    e.startAngle===r.startDegrees*DEG && e.endAngle===r.endDegrees*DEG;
  return same(e.position,r.insertion) && e.text===r.value && e.height===r.height && e.rotation===r.rotation && !e.nonWorldXY;
}

function matchesResult(records:readonly MixedCadRecord[], selected:Set<string>, k:number, result:CadSceneImportResult) {
  if (result.warnings.length || result.meshes.length || result.stats.meshes || result.skippedMInsert ||
      result.stats.scaleApplied!==k || !same(result.originOffset,[0,0,0])) return false;
  const resultLayers=new Set(result.layers.map(l=>l.name));
  if (result.layers.length!==selected.size || resultLayers.size!==selected.size || result.stats.layers!==selected.size ||
      [...selected].some(l=>!resultLayers.has(l))) return false;
  let curves=0, annotations=0;
  const ids=new Set<string>();
  for (const r of records) {
    if (!selected.has(r.layer)) continue;
    if (r.kind==="TEXT") {
      const a=result.annotations[annotations++];
      // CAD adds these fields structurally; generic DraftingAnnotation
      // does not promise them. Missing metadata is not evidence of a match.
      if (a?.kind!=="text" || !("layer" in a) || a.layer!==r.layer || a.value!==r.value ||
          !("rotation" in a) || a.rotation!==r.rotation || !("visible" in a) || a.visible!==true ||
          !a.id || ids.has(a.id) || !same(tuple(a.insertion),translateByScale(r.insertion,k)) ||
          !tuple(a.insertion).every(Number.isFinite) || a.height!==r.height*k || !Number.isFinite(a.height) || !(a.height>0))
        return false;
      ids.add(a.id); continue;
    }
    const curve=result.curves[curves++];
    if (!curve?.id || ids.has(curve.id) || curve.layer!==r.layer || curve.closed ||
        curve.kind!==(r.kind==="LINE" ? "Line" : "Arc")) return false;
    ids.add(curve.id);
    if (r.kind==="LINE") {
      if (curve.points.length!==2) return false;
      const [a,b]=curve.points.map(tuple);
      if (![...a,...b].every(Number.isFinite) || !same(a,translateByScale(r.start,k)) || !same(b,translateByScale(r.end,k)) ||
          !(Math.abs(distance(a,b)/(distance(r.start,r.end)*k)-1)<=1e-6)) return false;
      continue;
    }
    if (curve.points.length!==ARC_SEGMENTS+1) return false;
    const center=translateByScale(r.center,k), radius=r.radius*k;
    const start=r.startDegrees*DEG, end=r.endDegrees*DEG;
    const sweep=end>start ? end-start : end-start+TAU;
    let prior:Point|undefined;
    for (const [i,p] of curve.points.entries()) {
      const point=tuple(p);
      const angle=start+sweep*i/ARC_SEGMENTS;
      const expected=translateByScale([r.center[0]+r.radius*Math.cos(angle),r.center[1]+r.radius*Math.sin(angle),r.center[2]],k);
      if (!point.every(Number.isFinite) || !same(point,expected) || (prior && !distinct(prior,point)) ||
          !Number.isFinite(radius) || !(Math.abs(distance(point,center)/radius-1)<=1e-6)) return false;
      prior=point;
    }
  }
  return curves===result.curves.length && curves===result.stats.curves &&
    annotations===result.annotations.length && annotations===result.stats.annotations;
}

/** The byte owner supplies both parser inputs; this verifier is not a
 * public API for comparing independently obtained files or parse results. */
async function verifySnapshot(buffer:ArrayBuffer,text:string,parsed:ReturnType<typeof parseDxfText>) {
  if (!buffer.byteLength || buffer.byteLength>MAX_BYTES || !globalThis.crypto?.subtle ||
      typeof crypto.randomUUID!=="function") return error("SIZE_OR_CRYPTO");
  const records=readInventory(text);
  const layers=new Set(parsed.layers.filter(l=>l.visible && !l.frozen && !l.locked).map(l=>l.name));
  if (parsed.insunits!==0 || parsed.unitLabel!=="Unitless" || parsed.invalidUnitDeclaration || parsed.skippedPaperSpace ||
      parsed.blocksCount || parsed.warnings.length || parsed.entityCount!==records.length || parsed.entities.length!==records.length ||
      records.some((r,i)=>!layers.has(r.layer) || !matchesParsed(r,parsed.entities[i]))) return error("PARSED_MISMATCH");
  const digest=new Uint8Array(await crypto.subtle.digest("SHA-256",buffer));
  const sha256=Array.from(digest,b=>b.toString(16).padStart(2,"0")).join("");
  const source:SourceTag=Object.freeze({id:"mixed-"+crypto.randomUUID(),sha256});

  function lineEndpoint(ordinal:number, endpoint:0|1): RawCadCalibrationEndpoint|null {
    if (!Number.isSafeInteger(ordinal)) return null;
    const line=records[ordinal-1];
    if (line?.kind!=="LINE" || (endpoint!==0 && endpoint!==1)) return null;
    return Object.freeze({space:"dxf-model-wcs-raw",source,entityPath:Object.freeze([ordinal]),endpoint,
      position:endpoint===0 ? line.start : line.end});
  }
  function stage(draft:PreviewCalibrationRequest, includeLayers:readonly string[]) {
    const selected=new Set(includeLayers);
    if (source!==draft?.source || draft.mode?.kind!=="preserve-source-origin" || !selected.size ||
        [...selected].some(l=>!layers.has(l))) return error("SCOPE");
    if (!Array.isArray(draft.endpoints) || draft.endpoints.length!==2) return error("WITNESS");
    for (const e of draft.endpoints) {
      if (!e || !Array.isArray(e.entityPath)) return error("WITNESS");
      const record=records[e.entityPath[0]-1];
      const issued=e.entityPath.length===1 && e.source===source && lineEndpoint(e.entityPath[0],e.endpoint);
      if (!issued || !selected.has(record.layer) || !same(e.position,issued.position)) return error("WITNESS");
    }
    if (draft.endpoints[0].position[2]!==draft.endpoints[1].position[2]) return error("WITNESS_ELEVATION");
    const measurement=calibrateCadByKnownLength(draft);
    if (!measurement.ok) return error("LENGTH");
    const k=measurement.metresPerRawUnit;
    const result=cadDocumentToScene(parsed,{includeLayers:[...selected],unitScaleOverride:k,centerToOrigin:false,curveSegments:ARC_SEGMENTS});
    const verify=(candidate:CadSceneImportResult)=>matchesResult(records,selected,k,candidate);
    if (!verify(result)) return error("CONVERSION_MISMATCH");
    const contourCalibration=Object.freeze({rawLength:measurement.evidence.rawLength,
      knownMetres:measurement.evidence.knownMetres,metresPerRawUnit:k});
    // Unwired read-only seam: a future preview uses this *live* strict stage,
    // not saved curves, Worker tessellation, TEXT, or a scale from the caller.
    const previewContours=()=>verify(result)
      ? buildMixedCadContourEvidence(records.filter(record=>selected.has(record.layer)),contourCalibration)
      : null;
    return {measurement,result,verify,previewContours};
  }
  return Object.freeze({source,records,lineEndpoint,stage});
}

/** Defensive copy for the pure, independently callable verifier. */
export async function prepareMixedCadCalibrationSource(input:Uint8Array) {
  if (!input.length || input.length>MAX_BYTES) return error("SIZE_OR_CRYPTO");
  const bytes=Uint8Array.from(input);
  const text=decodeDxfImport(bytes);
  return verifySnapshot(bytes.buffer,text,parseDxfText(text));
}

/** Worker-only intake: the transferred buffer has one owner. Decode and run
 * the ordinary parser once; a strict refusal does not discard its ordinary
 * parse or make the caller re-read the file. */
export async function readOwnedMixedCadDxf(buffer:ArrayBuffer) {
  const bytes=new Uint8Array(buffer);
  const text=decodeDxfImport(bytes);
  const doc=parseDxfText(text);
  try {
    return {doc,proof:await verifySnapshot(buffer,text,doc)} as const;
  } catch (e) {
    const message=e instanceof Error ? e.message : "";
    const reason=/^CAD_MIXED_[A-Z0-9_]+(?: record \d+)?$/.test(message) ? message : "CAD_MIXED_REFUSED";
    return {doc,reason} as const;
  }
}
