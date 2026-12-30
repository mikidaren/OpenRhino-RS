import type { DxfLineReference } from "./retainedDxfLineGraph";
type Definition = DxfLineReference["definitions"][number];
type Placement = DxfLineReference["placements"][number];
type Stroke = Definition["strokes"][number];

const MAX_CONTEXTS=200_000, MAX_WORK=1_000_000, MAX_PACKED=32*1024*1024;

/** Apply a layer selection to project authority, not just visibility. Child
 * contexts respect the nearest named INSERT, even under an unchecked (but
 * still visible) parent. No excluded root, stroke or layer metadata is saved.
 */
export function pruneRetainedDxfReference(ref:DxfLineReference):DxfLineReference|null {
  if (!ref || !Array.isArray(ref.layers) || !Array.isArray(ref.definitions) || !Array.isArray(ref.placements))
    throw Error("Invalid retained CAD reference");
  const zero=ref.layers.findIndex(l=>l?.name==="0");
  if (zero<0) throw Error("Missing CAD Layer 0");
  const visible=(id:number)=>!!ref.layers[id] && !ref.layers[id].hidden && !ref.layers[id].frozen;
  const selected=ref.includeLayers ? new Set(ref.includeLayers) : null;
  const owns=(layer:number,owner:number)=>layer===zero ? owner : layer;
  const usedLayers=new Set<number>([zero]);
  const definitions:Definition[]=[], roots:Placement[]=[];
  const contexts=new Map<string,number|null>(), unique=new Map<string,number>();
  const visiting=new Set<string>();
  const variants=new Map<number,number>();
  const names=new Set(ref.definitions.map(d=>d.name.toUpperCase()));
  let work=0,packed=0;
  function charge(byteCount:number, workCount:number) {
    work+=workCount; packed+=byteCount;
    if (work>MAX_WORK || packed>MAX_PACKED) throw Error("Retained CAD layer selection limit");
  }

  function compile(id:number,owner:number):number|null {
    if (!visible(owner)) return null;
    const context=id+":"+owner;
    if (contexts.has(context)) return contexts.get(context)!;
    if (visiting.has(context)) throw Error("Cyclic retained CAD definition");
    if (contexts.size>=MAX_CONTEXTS) throw Error("Retained CAD layer context limit");
    const def=ref.definitions[id];
    if (!def) return null;
    visiting.add(context);
    try {
    charge(0,1+def.strokes.length+def.children.length);
    const strokes:Stroke[]=[], children:Placement[]=[];
    const signature=[String(id)];
    for (const s of def.strokes) {
      const layer=owns(s.layer,owner);
      if (!visible(layer) || (selected && !selected.has(layer))) continue;
      strokes.push({...s,layer});
      usedLayers.add(layer);
      signature.push("s"+s.sourceOrdinal+":"+layer);
    }
    for (const p of def.children) {
      const definition=compile(p.definition,owns(p.layer,owner));
      if (definition===null) continue;
      children.push({...p,definition});
      signature.push("i"+p.sourceOrdinal+":"+definition+":"+p.layer);
    }
    if (!strokes.length && !children.length) { contexts.set(context,null); return null; }
    const key=signature.join("|"), existing=unique.get(key);
    if (existing!==undefined) { contexts.set(context,existing); return existing; }
    let ordinal=variants.get(id) ?? 0;
    let name=def.name;
    if (ordinal>0) {
      do {
        const suffix=" #"+(ordinal+1);
        name=def.name.slice(0,255-suffix.length)+suffix;
        ordinal++;
      } while (names.has(name.toUpperCase()));
      names.add(name.toUpperCase());
    } else ordinal=1;
    variants.set(id,ordinal);
    charge(64+name.length*2+children.length*80,0);
    for (const s of strokes) charge(24+s.xy.length*8,0);
    const next=definitions.length;
    definitions.push({name,strokes,children});
    contexts.set(context,next); unique.set(key,next);
    return next;
    } finally {
      visiting.delete(context);
    }
  }
  for (const p of ref.placements) {
    charge(0,1);
    const definition=compile(p.definition,p.layer);
    if (definition!==null) { charge(80,0); roots.push({...p,definition}); }
  }
  if (!roots.length) return null;

  // Layer 0 remains the neutral carrier for unselected parent names;
  // all kept strokes already carry their selected effective layers.
  const remap=new Map<number,number>([[zero,0]]);
  const originalZero=ref.layers[zero];
  const actualZero=definitions.some(d=>d.strokes.some(s=>s.layer===zero));
  const layers:DxfLineReference["layers"][number][]=[actualZero ? originalZero :
    Object.freeze({name:"0",color:Object.freeze([255,255,255] as const),hidden:false,frozen:false,locked:false})];
  for (const old of usedLayers) if (old!==zero) {
    remap.set(old,layers.length);
    layers.push(ref.layers[old]);
  }
  const placement=(p:Placement)=>Object.freeze({...p,layer:remap.get(p.layer) ?? 0});
  return Object.freeze({
    schema:ref.schema,unit:ref.unit,includeLayers:null,layers:Object.freeze(layers),
    placements:Object.freeze(roots.map(placement)),
    definitions:Object.freeze(definitions.map(def=>Object.freeze({...def,
      strokes:Object.freeze(def.strokes.map(s=>Object.freeze({...s,layer:remap.get(s.layer)!}))),
      children:Object.freeze(def.children.map(placement)),
    }))),
  });
}
