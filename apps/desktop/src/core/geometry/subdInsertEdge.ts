import { cloneSubDCage, subdivisionEdgeKey, type SubDCage } from "./subd";
import type { Pt } from "./math";
type Edge = readonly [number, number];
type InsertResult = { ok: true; cage: SubDCage; insertedEdges: [number, number][] } | { ok: false; error: string };
type Incident = { face: number; slot: number };
const key = (edge:Edge) => subdivisionEdgeKey(...edge);
const fail=(error:string):InsertResult=>({ok:false,error});

/** Split the full opposite-edge quad ring of a directed control edge. */
export function insertSubDEdgeRing(cage:SubDCage, seed:Edge, offset:number|{distance:number}, selected:readonly Edge[]=[seed]):InsertResult {
  if(typeof offset==="number" && !(offset>0 && offset<1))return fail("Enter a proportion strictly between 0 and 1.");
  const incident=new Map<string,Incident[]>();
  for(let fi=0;fi<cage.faces.length;fi++){
    const face=cage.faces[fi]!;
    if(face.length<3||new Set(face).size!==face.length||face.some(i=>!Number.isInteger(i)||i<0||i>=cage.vertices.length))return fail("The control cage contains an invalid face.");
    for(let slot=0;slot<face.length;slot++){
      const k=key([face[slot]!,face[(slot+1)%face.length]!]), owners=incident.get(k);
      if(owners)owners.push({face:fi,slot});else incident.set(k,[{face:fi,slot}]);
    }
  }
  const seedKey=key(seed);
  if(!incident.has(seedKey))return fail("Select a real control-cage edge.");
  const splits=new Map<string,Edge>([[seedKey,seed]]);
  const quads=new Map<number,{first:string;second:string;slot:number}>();
  const pending=[seedKey];
  for(let i=0;i<pending.length;i++){
    const k=pending[i]!,edge=splits.get(k)!,owners=incident.get(k)!;
    if(owners.length>2)return fail("The selected ring crosses a non-manifold edge.");
    for(const {face:fi,slot} of owners){
      const f=cage.faces[fi]!;
      if(f.length!==4)return fail("The selected ring reaches a non-quad face.");
      const a=f[(slot+2)%4]!,b=f[(slot+3)%4]!;
      const opposite:Edge=f[slot]===edge[0]?[b,a]:[a,b];
      const opp=key(opposite),known=splits.get(opp);
      if(known&&(known[0]!==opposite[0]||known[1]!==opposite[1]))return fail("The ring does not have a consistent orientation.");
      if(!known){splits.set(opp,opposite);pending.push(opp);}
      const recorded=quads.get(fi);
      if(recorded&&recorded.first!==k&&recorded.second!==k)return fail("The selected ring crosses itself inside a quad.");
      if(!recorded)quads.set(fi,{first:k,second:opp,slot});
    }
  }
  // An explicit multi-pick must describe this complete ring, never a partial or second strip.
  const keys = new Set(selected.map(key));
  if (!keys.has(seedKey) || keys.size!==selected.length ||
      (keys.size>1 && (keys.size!==splits.size || [...keys].some(k=>!splits.has(k)))))
    return fail("Select one seed edge or exactly one complete ring.");
  const ratios=new Map<string,number>();
  const out=cloneSubDCage(cage),insertedEdges:[number,number][]=[];
  const vertexByEdge=new Map<string,number>();
  for(const [k,[a,b]] of splits){
    const p=cage.vertices[a]!,q=cage.vertices[b]!;
    const length=Math.hypot(q[0]-p[0],q[1]-p[1],q[2]-p[2]);
    const ratio=typeof offset==="number" ? offset : offset.distance/length;
    if (!(length>0 && Number.isFinite(length) && ratio>0 && ratio<1))
      return fail("The offset must be positive and shorter than every crossing edge.");
    ratios.set(k,ratio);
    const v:Pt=[0,1,2].map(i=>p[i]!*(1-ratio)+q[i]!*ratio) as Pt;
    if(!v.every(Number.isFinite)||[p,q].some(end=>end.every((coord,i)=>coord===v[i])))return fail("An edge split would produce coincident or non-finite vertices.");
    vertexByEdge.set(k,out.vertices.push(v)-1);
  }
  out.faces=cage.faces.flatMap((f,fi)=>{
    const split=quads.get(fi);if(!split)return [[...f]];
    const {first,second,slot}=split;
    const a=f[slot]!,b=f[(slot+1)%4]!,c=f[(slot+2)%4]!,d=f[(slot+3)%4]!;
    const e=vertexByEdge.get(first)!,g=vertexByEdge.get(second)!;
    insertedEdges.push([e,g]);return [[a,e,g,d],[e,b,c,g]];
  });
  if(cage.softCreases){
    const weights: NonNullable<SubDCage["softCreases"]> = [];
    for(const [a,b,x,y] of cage.softCreases){
      const k=key([a,b]),v=vertexByEdge.get(k);
      if(v===undefined) weights.push([a,b,x,y]);
      else {
        const ratio=ratios.get(k)!;
        const t=splits.get(k)![0]===a?ratio:1-ratio;
        const m=x*(1-t)+y*t;
        weights.push([a,v,x,m],[v,b,m,y]);
      }
    }
    out.softCreases=weights;
  }
  if(cage.creases){
    const creases:[number,number][]=[];
    for(const [a,b] of cage.creases){
      const v=vertexByEdge.get(key([a,b]));
      if(v===undefined)creases.push([a,b]);else creases.push([a,v],[v,b]);
    }
    out.creases=creases;
  }
  return {ok:true,cage:out,insertedEdges};
}
