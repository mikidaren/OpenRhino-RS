import { parseDxfText, type CadEntity, type CadImportOptions, type CadParsedDocument } from "./tomoCad";
import { insunitsToMeters } from "./cadUnits";
import { inspectDxfLineEvidence, insertEvidenceKey } from "./dxfLineEvidence";
import { MAX_RETAINED_DXF_RECORDS as MAX_RECORDS, retainedReferenceBounds, type Affine, type Definition, type DxfLineReference, type Layer, type Placement, type Point, type Stroke } from "./retainedDxfLineGraph";

const MAX_DEPTH=12, MAX_PACKED=32*1024*1024, MAX_SOURCE_CHARS=32*1024*1024;
const zero:Point=[0,0,0], unit:Point=[1,1,1];

function affine(e:CadEntity, base:Point, metre:number):Affine {
  const at=e.insertion ?? zero, s=e.scale ?? unit, angle=(e.insertRotation ?? 0)*Math.PI/180;
  if (e.nonWorldXY || !at.every(Number.isFinite) || !Number.isFinite(angle) ||
    !s.every(n=>Number.isFinite(n) && Math.abs(n)>=1e-6 && Math.abs(n)<=1e6)) throw Error("Unsupported block frame");
  const c=Math.cos(angle),sin=Math.sin(angle);
  const result:Affine=[c*s[0],sin*s[0],-sin*s[1],c*s[1],(at[0]-base[0])*metre,
    (at[1]-base[1])*metre,s[2],(at[2]-base[2])*metre];
  if (!result.every(Number.isFinite)) throw Error("Non-finite block frame");
  return result;
}

function stroke(e:CadEntity, base:Point, metre:number) {
  const pts=e.kind==="LINE" && e.start && e.end ? [e.start,e.end] :
    e.kind==="LWPOLYLINE" && !e.lwPlane && e.vertices?.every(v=>v.bulge===0) ? e.vertices?.map(v=>v.p) : undefined;
  if (!pts || pts.length<(e.closed?3:2) || pts.some(p=>!p.every(Number.isFinite) || p[2]!==base[2])) return;
  for (let i=1;i<pts.length;i++) if (pts[i][0]===pts[i-1][0] && pts[i][1]===pts[i-1][1]) return;
  const xy=pts.flatMap(p=>[(p[0]-base[0])*metre,(p[1]-base[1])*metre]);
  return xy.every(Number.isFinite) ? xy : undefined;
}

/** Detached read-only companion: unretained roots remain whole in the legacy candidate. */
export function planRetainedDxfLines(source:string, options:CadImportOptions={}) {
  if (typeof source !== "string" || source.length>MAX_SOURCE_CHARS) throw Error("Retained DXF proof source limit");
  const raw=inspectDxfLineEvidence(source), doc=parseDxfText(source);
  const metre=options.unitScaleOverride ?? insunitsToMeters(doc.insunits);
  const layers:Layer[]=[], byLayer=new Map<string,number>();
  const sourceLayers=new Map(doc.layers.map(l=>[l.name,l]));
  let work=0, packed=0;
  function charge(n:number, bytes:number) {
    work+=n; packed+=bytes;
    if (work>MAX_RECORDS || packed>MAX_PACKED) throw Error("Retained DXF graph storage limit");
  }
  function layer(name:string) {
    const prior=byLayer.get(name);
    if (prior!==undefined) return prior;
    const current=sourceLayers.get(name);
    charge(1,48+name.length*2);
    byLayer.set(name,layers.length);
    return layers.push({name,color:current ? [...current.rgb] as Point : [255,255,255],
      hidden:current?.visible===false,frozen:!!current?.frozen,locked:!!current?.locked})-1;
  }
  for (const l of doc.layers) layer(l.name);
  const layer0=layer("0");
  const definitions:Definition[]=[], depths:number[]=[], visiting=new Set<string>();
  const compiled=new Map<string,number|undefined>();
  const placements:Placement[]=[], remaining:CadEntity[]=[];
  function definition(name:string, depth:number):number|undefined {
    if (depth>MAX_DEPTH || visiting.has(name)) return;
    if (compiled.has(name)) return compiled.get(name);
    const block=Object.prototype.hasOwnProperty.call(doc.blocks,name)?doc.blocks[name]:undefined, evidence=raw.definitions.get(name.toUpperCase());
    if (!block || !evidence?.ok || !block.entities.length || evidence.members!==block.entities.length ||
        !block.basePoint.every((n,i)=>n===evidence.base[i])) return;
    visiting.add(name);
    try {
      const strokes:Stroke[]=[], children:Placement[]=[];
      let height=0;
      for (const [sourceOrdinal,e] of block.entities.entries()) {
        if (e.kind==="INSERT") {
          const child=e.blockName ? definition(e.blockName,depth+1) : undefined;
          if (child===undefined) return;
          height=Math.max(height,depths[child]+1);
          if (height>MAX_DEPTH) return;
          charge(1,80);
          children.push({sourceOrdinal,definition:child,layer:layer(e.layer),affine:affine(e,block.basePoint,metre)});
        } else {
          const xy=stroke(e,block.basePoint,metre);
          if (!xy) return;
          charge(1,24+xy.length*8);
          strokes.push({sourceOrdinal,layer:layer(e.layer),xy,closed:!!e.closed});
        }
      }
      charge(1,64+name.length*2);
      const id=definitions.length;
      definitions.push({name,strokes,children}); depths.push(height); compiled.set(name,id);
      return id;
    } finally {
      visiting.delete(name);
      if (!compiled.has(name)) compiled.set(name,undefined);
    }
  }
  const haveUnits=Number.isFinite(metre) && metre>0 &&
    (options.unitScaleOverride!==undefined || (!!doc.insunits && !doc.invalidUnitDeclaration));
  const unhandled=options.centerToOrigin ? "shared-origin-required" : !haveUnits ? "units-unconfirmed" : null;
  const count=doc.entities.filter(e=>e.kind==="INSERT").length;
  let cursor=0;
  for (const [sourceOrdinal,e] of doc.entities.entries()) {
    if (e.kind!=="INSERT") { remaining.push(e); continue; }
    const sourceRow=raw.roots[cursor++];
    const name=e.blockName ?? "";
    const matches=count===raw.roots.length && sourceRow?.ok &&
      sourceRow.placement===insertEvidenceKey(name,e.layer,e.insertion??zero,e.scale??unit,e.insertRotation??0);
    if (unhandled || !matches) { remaining.push(e); continue; }
    const id=definition(name,0);
    if (id===undefined) { remaining.push(e); continue; }
    charge(1,80);
    placements.push({sourceOrdinal,definition:id,layer:layer(e.layer),affine:affine(e,zero,metre)});
  }

  const live=new Set<number>();
  function mark(id:number) {
    if (live.has(id)) return;
    live.add(id);
    for (const child of definitions[id].children) mark(child.definition);
  }
  placements.forEach(p=>mark(p.definition));
  const remap=new Map<number,number>(), retained:Definition[]=[];
  const remapPlacement=(p:Placement):Placement=>({...p,definition:remap.get(p.definition)!});
  for (const [id,def] of definitions.entries()) if (live.has(id)) {
    remap.set(id,retained.length);
    retained.push({...def,children:def.children.map(remapPlacement)});
  }

  const include=options.includeLayers?.flatMap(name=>byLayer.has(name)?[byLayer.get(name)!]:[]);
  const reference:DxfLineReference={schema:"tomo.dxf-line-reference/1",unit:"m",layers,
    definitions:retained,placements:placements.map(remapPlacement),includeLayers:include ?? null};
  const entityBreakdown:CadParsedDocument["entityBreakdown"]=Object.create(null);
  for (const entity of remaining) entityBreakdown[entity.kind]=(entityBreakdown[entity.kind]??0)+1;
  const remainder={...doc,entities:remaining,entityCount:remaining.length,entityBreakdown};
  if (placements.length) retainedReferenceBounds(reference);
  return {reference:placements.length ? freeze(reference) : null, remainder,
    report:{modelSpaceOnly:true as const,readOnly:true as const,unhandled,
      retainedPlacements:placements.length, retainedDefinitions:retained.length,
      legacyRootRecords:remaining.length, legacyInsertRecords:entityBreakdown.INSERT??0,
      rawNonLineOrUncertified:raw.nonLineRecords, paperRecords:raw.paper, layer0,
      uncertifiedRootKinds:raw.uncertifiedRootKinds, modelRecords:raw.modelRecords,
      packedStructureBytesBeforePrune:packed}};
}

function freeze<T>(value:T):T {
  if (value && typeof value==="object") {
    for (const v of Object.values(value)) freeze(v);
    Object.freeze(value);
  }
  return value;
}
