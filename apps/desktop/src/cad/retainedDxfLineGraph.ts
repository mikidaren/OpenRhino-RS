// Persisted read-only line graph; intentionally independent of DXF source bytes and parsing.
export type Point = [number,number,number];
export type Affine = readonly [number,number,number,number,number,number,number,number];
type Bounds = { min:Point; max:Point };
export type Layer = Readonly<{name:string; color:Readonly<Point>; hidden:boolean; frozen:boolean; locked:boolean}>;
export type Stroke = Readonly<{sourceOrdinal:number; layer:number; xy:readonly number[]; closed:boolean}>;
export type Placement = Readonly<{sourceOrdinal:number; definition:number; layer:number; affine:Affine}>;
export type Definition = Readonly<{name:string; strokes:readonly Stroke[]; children:readonly Placement[]}>;

export interface DxfLineReference {
  readonly schema: "tomo.dxf-line-reference/1";
  readonly unit: "m";
  readonly layers: readonly Layer[];
  readonly definitions: readonly Definition[];
  readonly placements: readonly Placement[];
  readonly includeLayers: readonly number[] | null;
}
export const MAX_RETAINED_DXF_RECORDS=200_000;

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
    if (memo.size>=MAX_RETAINED_DXF_RECORDS) throw Error("Retained DXF layer-context limit");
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
