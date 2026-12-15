import type { CurveData, TriMeshData } from "../../types/blueprint";
import { takeValidatedMesh } from "./cadIoImport";
import { crossPt, subPt, type Pt } from "./math";

type Handle = { delete(): void };
type Table<T> = Handle & { count: number; get(i:number): T };
type Geometry = Handle & { isValid: boolean };
type Attributes = Handle & { id:string; name:string; layerIndex:number; materialIndex:number; visible:boolean; mode:{value:number}; activeSpace:{value:number}; isInstanceDefinitionObject:boolean };
type Item = Handle & { geometry():Geometry; attributes():Attributes };
type Document = Handle & {
  objects():Table<Item>;
  materials():Handle & {count:number};
  renderContent():Handle & {count:number};
  instanceDefinitions():Handle & {count:number};
  groups():{count:number};
  settings():Handle & { modelUnitSystem:unknown };
  layers():Handle & { findIndex(index:number): (Handle & {name:string; fullPath?:string;visible:boolean;locked:boolean;renderMaterialIndex:number;parentLayerId:string}) | null };
};
type Kind<T = object> = abstract new (...args:never[]) => Geometry & T;
/** Structural slice of an already initialized McNeel module. No loader, fetch or scene mutation. */
export interface Native3dmAPI {
  File3dm:{ fromByteArray(bytes:Uint8Array):Document|null };
  UnitSystem:Record<"Millimeters"|"Centimeters"|"Meters"|"Feet"|"Inches",unknown>;
  LineCurve:Kind<{pointAtStart:number[];pointAtEnd:number[]}>;
  PolylineCurve:Kind<{pointCount:number; point(i:number):number[]; isClosed:boolean}>;
  Mesh:Kind<{vertices():Table<number[]>; faces():Table<number[]>;vertexColors():Handle & {count:number};textureCoordinates():Handle & {count:number}}>;
  NurbsCurve:Kind; NurbsSurface:Kind; SubD:Kind;
}

type Batch = {meshes:TriMeshData[]; curves:CurveData[]};
type Report = {skipped: {index:number; id:string; type:string; reason:string; safeToOmit:boolean}[]; metresPerUnit:number};
class UnmappedRow extends Error {}
export type Native3dmPlan = Report & (
  | {status:"empty"}
  | {status:"complete"|"partial"; candidate:Batch}
);

function owned<T extends Handle,R>(h:T, fn:(item:T)=>R):R {
  try {return fn(h)} finally {h.delete()}
}

function triangles(p:Pt[], face:number[]):number[] {
  if (![3,4].includes(face.length) || face.some(i=>!Number.isInteger(i)||i<0||i>=p.length))
    throw Error("Invalid face indices");
  const [a,b,c,d]=face;
  const normal=(i:number,j:number,k:number)=>crossPt(subPt(p[j],p[i]),subPt(p[k],p[i]));
  const n=normal(a,b,c);
  if(d===undefined || d===c){
    if(!Math.hypot(...n))throw Error("Degenerate triangle");
    return [a,b,c];
  }
  // Require a planar simple quad. Pick its interior diagonal, preserving winding.
  const dot=(x:Pt,y:Pt)=>x[0]*y[0]+x[1]*y[1]+x[2]*y[2];
  const ad=subPt(p[d],p[a]);
  if(Math.abs(dot(n,ad))>1e-9*Math.hypot(...n)*Math.hypot(...ad))
    throw Error("Non-planar quad");
  if(dot(n,normal(a,c,d))>0)return [a,b,c,a,c,d];
  if(dot(normal(a,b,d),normal(b,c,d))>0)return [a,b,d,b,c,d];
  throw Error("Invalid quad");
}

/** On partial results require explicit acceptance before inserting anything.
 * Host handles existing UUID collisions, layer creation and one history entry. */
export function planNative3dm(api:Native3dmAPI, bytes:Uint8Array):Native3dmPlan {
  const doc=api.File3dm.fromByteArray(bytes);
  if(!doc)throw Error("Invalid native 3DM");
  return owned(doc,d=>{
    if (owned(d.instanceDefinitions(),t=>t.count)) throw Error("Unsupported blocks");
    if (owned(d.materials(),t=>t.count) || owned(d.renderContent(),t=>t.count)) throw Error("Unsupported materials or render content");
    if (d.groups().count) throw Error("Unsupported groups");
    let budget=250000;
    const consume=(n:number)=>{ if ((budget-=n)<0) throw Error("Geometry limit exceeded"); return n; };
    const u=api.UnitSystem;
    const scale=owned(d.settings(),s=>new Map<unknown,number>([
      [u.Millimeters,.001],[u.Centimeters,.01],[u.Meters,1],[u.Inches,.0254],[u.Feet,.3048]
    ]).get(s.modelUnitSystem));
    if(!scale)throw Error("Unknown or unsupported model units");
    const pt=(v:number[]):Pt=>{
      const result:Pt=[v[0]*scale,v[1]*scale,v[2]*scale];
      if(!result.every(Number.isFinite))throw Error("Invalid coordinates");
      return result;
    };
    const candidate:Batch={meshes:[],curves:[]},skipped:Report["skipped"]=[];
    const seen=new Set<string>();
    owned(d.layers(), layers=>owned(d.objects(),objects=>{
      if(objects.count>5000)throw Error("Object limit exceeded");
      for(let index=0;index<objects.count;index++){
        let id="",type="Unknown";
        try {
          owned(objects.get(index),obj=>owned(obj.attributes(),attrs=>owned(obj.geometry(),g=>{
            id=attrs.id;
            type=g instanceof api.SubD?"SubD":g instanceof api.NurbsCurve?"NurbsCurve":
              g instanceof api.NurbsSurface?"NurbsSurface":g.constructor.name;
            if(attrs.isInstanceDefinitionObject)throw Error("Definition member, not a placed object");
            if(!attrs.visible || attrs.mode.value===1 || attrs.activeSpace.value!==1)
              throw new UnmappedRow("Hidden or outside model space");
            if(!(g instanceof api.LineCurve || g instanceof api.PolylineCurve || g instanceof api.Mesh))
              throw new UnmappedRow("No editable mapping");
            if(attrs.mode.value!==0 || attrs.materialIndex>=0)
              throw Error("Locked or material assignment");
            if(!g.isValid || !id || /^0{8}(-0{4}){3}-0{12}$/.test(id) || seen.has(id))
              throw Error("Invalid geometry or missing/duplicate UUID");
            const layerHandle=layers.findIndex(attrs.layerIndex);
            if(!layerHandle)throw Error("Missing layer");
            const layer=owned(layerHandle,l=>{
              // Don't resolve leaf visibility alone: an apparently visible
              // child may inherit a hidden ancestor. Nested rows stay excluded.
              if(!l.visible) throw new UnmappedRow("Hidden layer");
              if(l.parentLayerId!=="00000000-0000-0000-0000-000000000000")
                throw new UnmappedRow("Nested layer (not imported)");
              if(l.locked || l.renderMaterialIndex>=0)
                throw Error("Locked or material layer");
              return l.fullPath||l.name;
            });
            if(!layer)throw Error("Unnamed layer");
            const name=attrs.name||type;
            if(g instanceof api.Mesh){
              if(owned(g.vertexColors(),t=>t.count) || owned(g.textureCoordinates(),t=>t.count))
                throw Error("Mesh colors or texture coordinates");
              // SDK mesh vertices may already be Float32. A round-trip check alone misses
              // lost source precision. Bound half a source ULP plus viewport rounding
              // per vertex; two such endpoints bound the edge error by 0.5 mm.
              const p=owned(g.vertices(),v=>Array.from({length:consume(v.count)},(_,j)=>{
                const source=v.get(j), point=pt(source);
                const error=point.map((x,k)=>{
                  const exponent=Math.max(-126,Math.floor(Math.log2(Math.abs(source[k]))));
                  return 2**(exponent-24)*scale + Math.abs(Math.fround(x)-x);
                });
                if(Math.hypot(...error)>0.00025)throw Error("Mesh precision: >0.5 mm risk. 网格远离原点，请在源文件选用局部基点另存；TOMO 不自动改坐标。");
                return point;
              }));
              const indices:number[]=[];
              owned(g.faces(),f=>{
                const count=consume(f.count);
                for(let j=0;j<count;j++){
                  try { indices.push(...triangles(p,f.get(j))) }
                  catch(e){ throw Error("face index "+j+": "+(e instanceof Error?e.message:String(e))) }
                }
              });
              if(!indices.length)throw Error("Empty mesh");
              candidate.meshes.push({...takeValidatedMesh(name,layer,p,indices),id});
            }else{
              const line=g instanceof api.LineCurve;
              const pts=g instanceof api.LineCurve?[pt(g.pointAtStart),pt(g.pointAtEnd)]:g instanceof api.PolylineCurve?
                Array.from({length:consume(g.pointCount)},(_,j)=>pt(g.point(j))):[];
              const closed=g instanceof api.PolylineCurve&&g.isClosed;
              if(closed&&pts.length&&pts[0].every((x,i)=>x===pts[pts.length-1][i]))pts.pop();
              if(pts.length<(closed?3:2))throw Error("Insufficient points");
              candidate.curves.push({id,name,layer,kind:line?"Line":"Polyline",closed,
                points:pts.map(([x,y,z])=>({x,y,z}))});
            }
            seen.add(id);
          })));
        } catch(e){skipped.push({index,id,type,safeToOmit:e instanceof UnmappedRow,reason:e instanceof Error?e.message:String(e)})}
      }
    }));
    const report={metresPerUnit:scale,skipped};
    return seen.size?{...report,status:skipped.length?"partial":"complete",candidate}:{...report,status:"empty"};
  });
}

/** Only known visibility and representation exclusions may reach UI confirmation. */
export function readImportableNative3dm(api:Native3dmAPI, bytes:Uint8Array, allowPartial = false) {
  const plan=planNative3dm(api,bytes);
  if(plan.status==="empty" || (plan.status==="partial" &&
      (!allowPartial || plan.skipped.some(row=>!row.safeToOmit)))){
    if(!plan.skipped.length)throw Error("No editable geometry");
    const blockers=allowPartial?plan.skipped.filter(row=>!row.safeToOmit):plan.skipped;
    const relevant=blockers.length?blockers:plan.skipped;
    const details=relevant.slice(0,allowPartial?1:5).map(({index,type,reason})=>
      `#${index+1} ${type}: ${reason}`);
    const more=relevant.length-details.length;
    const prefix=allowPartial?`Skipped ${plan.skipped.length} source object(s); `:"Unsupported objects: ";
    throw Error(prefix+details.join("; ")+(more?`; +${more} more`:""));
  }
  return plan;
}

/** Strict consumer, for callers needing a full import. */
export function readCompleteNative3dm(api:Native3dmAPI, bytes:Uint8Array) {
  return readImportableNative3dm(api,bytes);
}
