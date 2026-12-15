import { insunitsToMeters, parseDxfText, type CadEntity, type CadImportOptions, type CadParsedDocument } from "./tomoCad";
import { inspectDxfLineEvidence, insertEvidenceKey } from "./dxfLineEvidence";

type Point = [number,number,number];
type Affine = readonly [number,number,number,number,number,number,number,number];
type Bounds = { min:Point; max:Point };
type Layer = Readonly<{name:string; color:Readonly<Point>; hidden:boolean; frozen:boolean; locked:boolean}>;
type Stroke = Readonly<{sourceOrdinal:number; layer:number; xy:readonly number[]; closed:boolean}>;
type Placement = Readonly<{sourceOrdinal:number; definition:number; layer:number; affine:Affine}>;
type Definition = Readonly<{name:string; strokes:readonly Stroke[]; children:readonly Placement[]}>;

export interface DxfLineReference {
  readonly schema: "tomo.dxf-line-reference/1";
  readonly unit: "m";
  readonly layers: readonly Layer[];
  readonly definitions: readonly Definition[];
  readonly placements: readonly Placement[];
  readonly includeLayers: readonly number[] | null;
}
const MAX_DEPTH=12, MAX_RECORDS=200_000, MAX_PACKED=32*1024*1024, MAX_SOURCE_CHARS=32*1024*1024;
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
  if (source.length>MAX_SOURCE_CHARS) throw Error("Retained DXF proof source limit");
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
    const block=doc.blocks[name], evidence=raw.definitions.get(name.toUpperCase());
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
function union(a:Bounds|null,b:Bounds|null):Bounds|null {
  if (!a) return b;
  if (!b) return a;
  return {min:a.min.map((v,i)=>Math.min(v,b.min[i])) as Point,max:a.max.map((v,i)=>Math.max(v,b.max[i])) as Point};
}
function transformed(box:Bounds, [a,b,c,d,x,y,s,z]:Affine):Bounds {
  const ax=[a*box.min[0],a*box.max[0]], bx=[b*box.min[0],b*box.max[0]];
  const cy=[c*box.min[1],c*box.max[1]], dy=[d*box.min[1],d*box.max[1]];
  const result:Bounds={
    min:[x+Math.min(...ax)+Math.min(...cy),y+Math.min(...bx)+Math.min(...dy),z+Math.min(s*box.min[2],s*box.max[2])],
    max:[x+Math.max(...ax)+Math.max(...cy),y+Math.max(...bx)+Math.max(...dy),z+Math.max(s*box.min[2],s*box.max[2])]};
  if (![...result.min,...result.max].every(Number.isFinite)) throw Error("Retained DXF bounds overflow");
  return result;
}

/** Framing only. Cache by definition + owner; do not use these conservative bounds to recenter. */
function placementBounds(ref:DxfLineReference, roots:readonly Placement[]) {
  const visible=(id:number)=>!ref.layers[id].hidden && !ref.layers[id].frozen;
  const selected=ref.includeLayers ? new Set(ref.includeLayers) : null;
  const layer0=ref.layers.findIndex(l=>l.name==="0");
  const memo=new Map<string,Bounds|null>();
  let remaining=1_500_000;
  const charge=(n:number)=>{
    remaining-=n;
    if (remaining<0) throw Error("Retained DXF layer-context work limit");
  };
  function local(id:number, owner:number):Bounds|null {
    if (!visible(owner)) return null;
    const key=id+":"+owner;
    if (memo.has(key)) return memo.get(key)!;
    if (memo.size>=MAX_RECORDS) throw Error("Retained DXF layer-context limit");
    const def=ref.definitions[id];
    charge(1+def.strokes.length+def.children.length);
    let box:Bounds|null=null;
    for (const sf of def.strokes) {
      const l=sf.layer===layer0 ? owner : sf.layer;
      if (!visible(l) || (selected && !selected.has(l))) continue;
      charge(sf.xy.length/2);
      const pt={min:[Infinity,Infinity,0] as Point,max:[-Infinity,-Infinity,0] as Point};
      for (let i=0;i<sf.xy.length;i++) {
        const k=i%2,v=sf.xy[i];pt.min[k]=Math.min(pt.min[k],v);pt.max[k]=Math.max(pt.max[k],v);
      }
      box=union(box,pt);
    }
    for (const child of def.children) {
      const childBox=local(child.definition,child.layer===layer0?owner:child.layer);
      if (childBox) box=union(box,transformed(childBox,child.affine));
    }
    memo.set(key,box);
    return box;
  }
  let box:Bounds|null=null;
  for (const p of roots) {
    const localBox=local(p.definition,p.layer);
    if (localBox) box=union(box,transformed(localBox,p.affine));
  }
  return box;
}
function byOrdinal(ref:DxfLineReference,sourceOrdinal:number):Placement|null {
  if (!Number.isSafeInteger(sourceOrdinal) || sourceOrdinal<0) return null;
  let lo=0, hi=ref.placements.length-1;
  while (lo<=hi) {
    const mid=(lo+hi)>>>1, occurrence=ref.placements[mid];
    if (occurrence.sourceOrdinal<sourceOrdinal) { lo=mid+1; continue; }
    if (occurrence.sourceOrdinal>sourceOrdinal) { hi=mid-1; continue; }
    return occurrence;
  }
  return null;
}
export function retainedReferenceBounds(ref:DxfLineReference, sourceOrdinal?:number) {
  if (sourceOrdinal===undefined) return placementBounds(ref,ref.placements);
  const root=byOrdinal(ref,sourceOrdinal);
  return root ? placementBounds(ref,[root]) : null;
}
/** No authored scene members are produced. */
export function selectRetainedLinePlacement(ref:DxfLineReference, sourceOrdinal:number) {
  const occurrence=byOrdinal(ref,sourceOrdinal);
  if (!occurrence) return null;
  const bounds=placementBounds(ref,[occurrence]);
  return bounds ? {sourceOrdinal,occurrence,definition:ref.definitions[occurrence.definition],bounds,readOnly:true as const} : null;
}
