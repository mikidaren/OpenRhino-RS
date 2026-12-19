import { isCertifiedRetainedDxf, sealRetainedDxf } from "./retainedDxfSeal";
import type { DxfLineReference } from "./retainedDxfLineGraph";
import { measureRetainedDxfLinePreview } from "./retainedDxfLineLayout";

export interface RetainedDxfAsset {
  readonly id:string;
  readonly name:string;
  readonly reference:DxfLineReference;
}
declare const checkedAssets: unique symbol;
export type RetainedDxfAssets = readonly RetainedDxfAsset[] & {readonly [checkedAssets]:true};

const MAX_ASSETS=8, MAX_RECORDS=200_000, MAX_BYTES=32*1024*1024, MAX_DEPTH=12;
function track(value:unknown):void {
  if (value && typeof value==="object") {
    for (const v of Object.values(value)) track(v);
    if (!Object.isFrozen(value)) Object.freeze(value);
  }
}
function object(value:unknown,keys:string[]) {
  if (!value || typeof value!=="object" || Array.isArray(value) ||
      Object.keys(value).length!==keys.length || keys.some(k=>!Object.prototype.hasOwnProperty.call(value,k)))
    throw Error("Invalid retained CAD record");
  return value as Record<string,unknown>;
}
function array(value:unknown):unknown[] {
  if (!Array.isArray(value) || value.length>MAX_RECORDS) throw Error("Invalid retained CAD records");
  return value;
}
function number(value:unknown):number {
  if (typeof value!=="number" || !Number.isFinite(value)) throw Error("Invalid retained CAD coordinate");
  return value;
}
function index(value:unknown, upper=Number.MAX_SAFE_INTEGER) {
  const n=number(value);
  if (!Number.isSafeInteger(n) || n<0 || n>=upper) throw Error("Invalid retained CAD index");
  return n;
}
function label(value:unknown) {
  if (typeof value!=="string" || !value.trim() || value.length>255 || /[\u0000-\u001f]/.test(value))
    throw Error("Invalid retained CAD label");
  return value;
}

/** Validate authority before Open/Save. Never normalize lossy or partial data. */
export function readRetainedDxfAssets(value:unknown):RetainedDxfAssets {
  if (value && typeof value==="object" && isCertifiedRetainedDxf(value)) return value as RetainedDxfAssets;
  const assets=array(value), ids=new Set<string>();
  if (assets.length>MAX_ASSETS) throw Error("Retained CAD asset limit");
  let records=0,bytes=0,displayBytes=0,draws=0;
  const count=(n:number,b:number)=>{
    records+=n; bytes+=b;
    if (records>MAX_RECORDS || bytes>MAX_BYTES) throw Error("Retained CAD document storage limit");
  };
  for (const candidate of assets) {
    const item=object(candidate,["id","name","reference"]);
    const id=label(item.id), name=label(item.name);
    if (!/^dxfref-[a-zA-Z0-9-]+$/.test(id) || id.length>80 || ids.has(id)) throw Error("Invalid/duplicate retained CAD asset ID");
    ids.add(id); count(1,64+2*(id.length+name.length));
    const ref=object(item.reference,["schema","unit","layers","definitions","placements","includeLayers"]);
    if (ref.schema!=="tomo.dxf-line-reference/1" || ref.unit!=="m") throw Error("Unknown retained CAD reference version");
    const layers=array(ref.layers), definitions=array(ref.definitions), placements=array(ref.placements);
    if (!layers.length || !definitions.length || !placements.length) throw Error("Empty retained CAD graph");

    const layerNames=new Set<string>(), usedLayers=new Set<number>();
    for (const layer of layers) {
      const l=object(layer,["name","color","hidden","frozen","locked"]), name=label(l.name);
      if (layerNames.has(name) || l.hidden!==false || l.frozen!==false || typeof l.locked!=="boolean")
        throw Error("Invalid retained CAD layer: project authority must be pruned.");
      layerNames.add(name);
      const color=array(l.color);
      if (color.length!==3) throw Error("Invalid retained CAD layer RGB");
      color.forEach(c=>index(c,256));
      count(1,48+name.length*2);
    }
    if (!layerNames.has("0")) throw Error("Missing CAD Layer 0");
    if (ref.includeLayers!==null) throw Error("Retained CAD project authority must be pruned, not display-filtered.");

    const depth:number[]=[], touched=new Uint8Array(definitions.length), definitionNames=new Set<string>();
    const childrenByDef:number[][]=[];
    function inferPlacement(value:unknown, defs:number) {
      const p=object(value,["sourceOrdinal","definition","layer","affine"]);
      const ordinal=index(p.sourceOrdinal);
      const definition=index(p.definition,defs);
      index(p.layer,layers.length);
      const affine=array(p.affine);
      if (affine.length!==8) throw Error("Invalid retained CAD instance transform");
      const [a,b,c,d,,,s]=affine.map(number);
      const determinant=a*d-b*c;
      if (!Number.isFinite(determinant) || !determinant || s===0) throw Error("Singular retained CAD instance transform");
      count(1,80);
      return {ordinal,definition};
    }

    for (const [i,entry] of definitions.entries()) {
      const def=object(entry,["name","strokes","children"]), name=label(def.name).toUpperCase();
      if (definitionNames.has(name)) throw Error("Duplicate retained CAD definition");
      definitionNames.add(name);
      const seen=new Set<number>(), strokes=array(def.strokes), children=array(def.children);
      if (!strokes.length && !children.length) throw Error("Empty retained CAD definition");
      count(1,64+name.length*2);
      for (const entry of strokes) {
        const stroke=object(entry,["sourceOrdinal","layer","xy","closed"]), ordinal=index(stroke.sourceOrdinal);
        if (seen.has(ordinal) || typeof stroke.closed!=="boolean") throw Error("Invalid retained CAD stroke");
        seen.add(ordinal); usedLayers.add(index(stroke.layer,layers.length));
        const xy=array(stroke.xy);
        if (xy.length%2 || xy.length<(stroke.closed ? 6 : 4)) throw Error("Invalid retained CAD stroke vertices");
        count(1,24+xy.length*8);
        xy.forEach(number);
      }
      let height=0;
      const childIds=[];
      for (const p of children) {
        const {ordinal,definition}=inferPlacement(p,i); // children precede parents, so cycles cannot load
        if (seen.has(ordinal)) throw Error("Duplicate retained CAD member ordinal");
        seen.add(ordinal); childIds.push(definition);
        height=Math.max(height,depth[definition]+1);
      }
      if (height>MAX_DEPTH) throw Error("Retained CAD depth limit");
      depth.push(height); childrenByDef.push(childIds);
    }
    const zero=layers.findIndex(l=>(l as {name:string}).name==="0");
    usedLayers.add(zero);
    if (usedLayers.size!==layers.length) throw Error("Unreferenced layer in retained CAD project.");
    let prior=-1;
    for (const p of placements) {
      const {ordinal,definition}=inferPlacement(p,definitions.length);
      if (ordinal<=prior) throw Error("Unsorted or duplicate retained CAD occurrence ordinal");
      prior=ordinal; touched[definition]=1;
    }
    for (let i=touched.length-1;i>=0;i--) {
      if (!touched[i]) throw Error("Unreachable retained CAD definition");
      for (const child of childrenByDef[i]) touched[child]=1;
    }

    // Same bounds, visibility and precision policy as the real line view.
    // Run before document state is replaced, not as a late render exception.
    const metrics=measureRetainedDxfLinePreview(item.reference as DxfLineReference);
    if (!metrics.drawBatches) throw Error("No visible retained CAD linework");
    draws+=metrics.drawBatches;
    displayBytes+=metrics.positionBytes+metrics.instanceBytes;
    if (displayBytes>MAX_BYTES || draws>4096) throw Error("Retained CAD document display limit");
  }
  track(assets);
  sealRetainedDxf(assets);
  return assets as unknown as RetainedDxfAssets;
}
