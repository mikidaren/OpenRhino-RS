import type {MixedContourBlockReason} from "./mixedCadContourEvidence";
import type {P3,XY} from "./mixedContourGeometry";

const TAU=2*Math.PI, MAX_GEOMETRY=2048, MAX_SCOPES=64, MAX_SCOPE_EDGES=256, MAX_RINGS=32;
type Box=Readonly<{x:number;y:number;width:number;height:number}>;
export type MixedContourVisual=Readonly<{
  id:string;layer:string;elevationMetres:number;netAreaSquareMetres:number;
  holeCount:number;outlinePath:string;bounds:Box;records:readonly number[];
}>;
export type MixedContourPresentation=Readonly<{
  calibration:Readonly<{rawLength:number;knownMetres:number;metresPerRawUnit:number}>;
  noteCount:number;
  options:readonly MixedContourVisual[];
  blocked:readonly Readonly<{layer:string;reason:MixedContourBlockReason;recordCount:number}>[];
  unavailableReason?:"source-inventory"|"calibration"|"drawing-budget";
}>;
type Bag=Record<string,unknown>;
const bag=(x:unknown):x is Bag=>!!x&&typeof x==="object"&&!Array.isArray(x);
const finite=(x:unknown):x is number=>typeof x==="number"&&Number.isFinite(x);
const positive=(x:unknown):x is number=>finite(x)&&x>0;
const count=(x:unknown):x is number=>finite(x)&&Number.isSafeInteger(x)&&x>=0;
const named=(x:unknown):x is string=>typeof x==="string"&&x.length>0&&x.length<=100&&!/[\x00-\x1f\x7f]/.test(x);
const point=(x:unknown,z:number):x is P3=>Array.isArray(x)&&x.length===3&&finite(x[0])&&finite(x[1])&&x[2]===z;
const exact=(a:P3,b:P3)=>a[0]===b[0]&&a[1]===b[1]&&a[2]===b[2];
const bounded=(x:unknown,max:number):x is unknown[]=>Array.isArray(x)&&x.length<=max;
const angleMod=(a:number)=>((a%TAU)+TAU)%TAU;
const blockReasons=new Set<string>(["open-or-branched","scope-boundary","contact-or-uncertain",
  "unrepresentable-geometry","nested-island","scope-budget"]);

type Edge={kind:"LINE"|"ARC";start:P3;end:P3;record:number;
  arc?:{center:P3;radius:number;sweep:number}};
type Ring={edges:Edge[];area:number};
function ring(raw:unknown,elevation:number,orientation:"CCW"|"CW",seen:Set<number>):Ring|null {
  if(!bag(raw)||raw.orientation!==orientation||!positive(raw.areaSquareMetres)||
     !bounded(raw.edges,MAX_SCOPE_EDGES)||raw.edges.length<2) return null;
  const edges:Edge[]=[];
  for(const e of raw.edges){
    if(!bag(e)||(e.kind!=="LINE"&&e.kind!=="ARC")||!point(e.startMetres,elevation)||!point(e.endMetres,elevation)||
       exact(e.startMetres,e.endMetres)||!bag(e.source)||!count(e.source.record)||e.source.record===0||
       e.source.type!==e.kind||seen.has(e.source.record)||typeof e.reversed!=="boolean") return null;
    seen.add(e.source.record);
    const copied=(p:P3):P3=>[p[0],p[1],p[2]];
    const edge:Edge={kind:e.kind,start:copied(e.startMetres),end:copied(e.endMetres),record:e.source.record};
    if(e.kind==="ARC"){
      if(!point(e.centerMetres,elevation)||!positive(e.radiusMetres)||!finite(e.signedSweepRadians)||
         e.signedSweepRadians===0||Math.abs(e.signedSweepRadians)>=TAU ||
         (e.signedSweepRadians<0)!==e.reversed) return null;
      const p=e.centerMetres,r=e.radiusMetres,s=e.signedSweepRadians;
      const a=[(edge.start[0]-p[0])/r,(edge.start[1]-p[1])/r];
      const b=[(edge.end[0]-p[0])/r,(edge.end[1]-p[1])/r];
      const c=Math.cos(s),d=Math.sin(s);
      const error=Math.max(Math.abs(Math.hypot(...a)-1),Math.abs(Math.hypot(...b)-1),
        Math.hypot(a[0]!*c-a[1]!*d-b[0]!,a[0]!*d+a[1]!*c-b[1]!));
      if(!(error<1e-7)) return null; // don't let SVG manufacture a different circle
      edge.arc={center:copied(e.centerMetres),radius:e.radiusMetres,sweep:s};
    }
    edges.push(edge);
  }
  if(!edges.every((e,i)=>exact(e.end,edges[(i+1)%edges.length]!.start))) return null;
  return {edges,area:raw.areaSquareMetres};
}

function drawPath(rings:readonly Ring[]):{outlinePath:string;bounds:Box}|null{
  // Normalize about this candidate for a stable SVG fit at far WCS origins.
  // Coordinates and circles remain exact evidence until this display transform.
  const origin=rings[0]!.edges[0]!.start;
  let scale=0;
  for(const r of rings) for(const e of r.edges){
    for(const p of [e.start,e.end]) scale=Math.max(scale,Math.abs(p[0]-origin[0]),Math.abs(p[1]-origin[1]));
    if(e.arc) scale=Math.max(scale,Math.abs(e.arc.center[0]-origin[0])+e.arc.radius,
      Math.abs(e.arc.center[1]-origin[1])+e.arc.radius);
  }
  if(!positive(scale)) return null;
  const map=(p:P3):XY=>[(p[0]-origin[0])/scale,-(p[1]-origin[1])/scale];
  let left=Infinity,top=Infinity,right=-Infinity,bottom=-Infinity;
  const mark=([x,y]:XY)=>{
    left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);
  };
  const path:string[]=[];
  for(const r of rings){
    const start=map(r.edges[0]!.start);
    mark(start);path.push(`M ${start[0]} ${start[1]}`);
    for(const e of r.edges){
      const p=map(e.end);
      mark(p);
      if(!e.arc){path.push(`L ${p[0]} ${p[1]}`);continue;}
      const {center,radius,sweep}=e.arc,c=map(center),r=radius/scale;
      if(!positive(r)) return null;
      const a=Math.atan2(e.start[1]-center[1],e.start[0]-center[0]);
      // Direction is reversed for the SVG Y-down frame. Arc extrema are
      // included only where the actual signed sweep passes the cardinal ray.
      const d=sweep<0?-1:1;
      const directions:readonly XY[]=[[1,0],[0,1],[-1,0],[0,-1]];
      for(let i=0;i<directions.length;i++){
        const theta=i*Math.PI/2,turn=angleMod((theta-a)*d);
        if(turn>Math.abs(sweep)+1e-10 && turn<TAU-1e-10) continue;
        const u=directions[i]!;
        mark([c[0]+r*u[0],c[1]-r*u[1]]);
      }
      path.push(`A ${r} ${r} 0 ${Math.abs(sweep)>Math.PI?1:0} ${sweep<0?1:0} ${p[0]} ${p[1]}`);
    }
    path.push("Z");
  }
  const width=right-left,height=bottom-top;
  if(!positive(width)||!positive(height)) return null;
  return {outlinePath:path.join(" "),bounds:Object.freeze({x:left,y:top,width,height})};
}

export function mixedContourViewBox(bounds:Box,requestedZoom:number):string {
  const zoom=finite(requestedZoom)?Math.max(1,Math.min(16,requestedZoom)):1;
  const margin=Math.max(bounds.width,bounds.height)*.08;
  const w=(bounds.width+2*margin)/zoom,h=(bounds.height+2*margin)/zoom;
  return [bounds.x+(bounds.width-w)/2,bounds.y+(bounds.height-h)/2,w,h].join(" ");
}

/** Project an untrusted Worker reply to the tiny data-only presentation.
 * Discard any extra fields, especially payloads pretending to be TEXT,
 * command scripts, authority or document IDs. Never retain the input object. */
export function readMixedContourPresentation(input:unknown):MixedContourPresentation|null{
  if(!bag(input)||input.schema!=="tomo.mixed-dxf-contours/1"||input.mode!=="read-only-geometry-evidence"||
     input.authority!=="none"||!bag(input.text)||input.text.role!=="display-only"||input.text.contentIncluded!==false||
     !count(input.text.recordCount)||input.text.recordCount>12000||!bag(input.calibration)) return null;
  const m=input.calibration;
  if(!positive(m.rawLength)||!positive(m.knownMetres)||!positive(m.metresPerRawUnit)||
     !(Math.abs((m.rawLength*m.metresPerRawUnit)/m.knownMetres-1)<1e-8)) return null;
  const calibration=Object.freeze({rawLength:m.rawLength,knownMetres:m.knownMetres,metresPerRawUnit:m.metresPerRawUnit});
  const base={calibration,noteCount:input.text.recordCount};
  const options:MixedContourVisual[]=[],blocked:MixedContourPresentation["blocked"][number][]=[];
  if(input.status==="unavailable"){
    const reason=input.reason;
    if(reason!=="source-inventory"&&reason!=="calibration"&&reason!=="drawing-budget") return null;
    return Object.freeze({...base,unavailableReason:reason,options:Object.freeze(options),blocked:Object.freeze(blocked)});
  }
  if(input.status!=="complete"||!bounded(input.scopes,MAX_SCOPES)) return null;
  const ids=new Set<string>(), records=new Set<number>(),scopes=new Set<string>();
  let total=0;
  for(const s of input.scopes){
    if(!bag(s)||!named(s.layer)||!count(s.recordCount)||s.recordCount===0||
       (s.elevationMetres!==null&&!finite(s.elevationMetres))) return null;
    const key=JSON.stringify([s.layer,s.elevationMetres]);
    if(scopes.has(key)) return null;
    scopes.add(key);
    total+=s.recordCount;
    if(total>MAX_GEOMETRY) return null;
    if(s.status==="blocked"){
      if(typeof s.reason!=="string"||!blockReasons.has(s.reason)) return null;
      blocked.push(Object.freeze({layer:s.layer,reason:s.reason as MixedContourBlockReason,recordCount:s.recordCount}));
      continue;
    }
    if(s.status!=="eligible"||!finite(s.elevationMetres)||!bounded(s.candidates,MAX_RINGS)||!s.candidates.length) return null;
    const before=records.size;
    for(const option of s.candidates){
      if(!bag(option)||!named(option.id)||!/^contour-[1-9][0-9]*$/.test(option.id)||
         ids.has(option.id)||!positive(option.netAreaSquareMetres)||
         !bounded(option.holes,MAX_RINGS-1)) return null;
      const outer=ring(option.outer,s.elevationMetres,"CCW",records);
      if(!outer||option.id!==`contour-${Math.min(...outer.edges.map(e=>e.record))}`) return null;
      const rings=[outer];
      for(const hole of option.holes){
        const inner=ring(hole,s.elevationMetres,"CW",records);
        if(!inner) return null;
        rings.push(inner);
      }
      if(records.size-before>s.recordCount||records.size>MAX_GEOMETRY||
         Math.abs((outer.area-rings.slice(1).reduce((sum,hole)=>sum+hole.area,0))/option.netAreaSquareMetres-1)>1e-8)
        return null;
      const drawable=drawPath(rings);
      if(!drawable) return null;
      ids.add(option.id);
      options.push(Object.freeze({id:option.id,layer:s.layer,elevationMetres:s.elevationMetres,
        netAreaSquareMetres:option.netAreaSquareMetres,holeCount:rings.length-1,...drawable,
        records:Object.freeze(rings.flatMap(r=>r.edges.map(e=>e.record)))}));
    }
    if(records.size-before!==s.recordCount) return null;
  }
  return Object.freeze({...base,options:Object.freeze(options),blocked:Object.freeze(blocked)});
}
