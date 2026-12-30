/** Conservative planar certificates for the verified mixed-DXF preview.
 * Geometry is normalized together per layer/elevation, never snapped. A
 * numerically marginal cross/touch/containment result refuses that scope. */
export type XY = readonly [number,number];
export type P3 = readonly [number,number,number];
export type Segment = Readonly<{
  kind:"line"|"arc"; from:XY; to:XY;
  arc?:Readonly<{center:XY;radius:number;angle:number;sweep:number}>;
}>;
export type DirectedSegment = Readonly<{segment:Segment;reversed:boolean}>;

export const CONTOUR_EPS=1e-9;
const E=CONTOUR_EPS, TAU=2*Math.PI;
export const plus=(a:XY,b:XY):XY=>[a[0]+b[0],a[1]+b[1]];
export const minus=(a:XY,b:XY):XY=>[a[0]-b[0],a[1]-b[1]];
export const scaled=(p:XY,k:number):XY=>[p[0]*k,p[1]*k];
export const dot=(a:XY,b:XY)=>a[0]*b[0]+a[1]*b[1];
export const cross=(a:XY,b:XY)=>a[0]*b[1]-a[1]*b[0];
export const norm=(p:XY)=>Math.hypot(p[0],p[1]);
export const close=(p:XY,q:XY)=>norm(minus(p,q))<=E;
const perpendicular=(p:XY):XY=>[-p[1],p[0]];
const clamp=(x:number,lo:number,hi:number)=>Math.max(lo,Math.min(hi,x));
const angleMod=(a:number)=>((a%TAU)+TAU)%TAU;

/** Standard +Z DXF angles; exact cardinal axes avoid a fake closure gap due to
 * sin(pi) alone. Non-cardinal LINE/ARC endpoints still must match exactly. */
export function dxfArcVector(degrees:number):XY {
  const cardinal=degrees===360 ? 0 : degrees;
  if(cardinal===0) return [1,0];
  if(cardinal===90) return [0,1];
  if(cardinal===180) return [-1,0];
  if(cardinal===270) return [0,-1];
  return [Math.cos(degrees*(Math.PI/180)),Math.sin(degrees*(Math.PI/180))];
}
export const dxfArcSweep=(start:number,end:number)=>{
  const delta=end-start;
  return (delta>0 ? delta : delta+360)*Math.PI/180;
};

function turnFromAngle(s:NonNullable<Segment["arc"]>,a:number){
  const d=angleMod(a-s.angle), slack=E/s.radius;
  return d>=TAU-slack ? 0 : d;
}
const pointAngle=(arc:NonNullable<Segment["arc"]>,p:XY)=>Math.atan2(p[1]-arc.center[1],p[0]-arc.center[0]);
const onSweep=(s:NonNullable<Segment["arc"]>,p:XY)=>turnFromAngle(s,pointAngle(s,p))<=s.sweep+E/s.radius;
const interior=(s:NonNullable<Segment["arc"]>,a:number)=>{
  const d=turnFromAngle(s,a), slack=E/s.radius;
  return d>slack && d<s.sweep-slack;
};
const circlePoint=(s:NonNullable<Segment["arc"]>,angle:number)=>
  plus(s.center,scaled([Math.cos(angle),Math.sin(angle)],s.radius));

function lineDomain(s:Segment,p:XY) {
  const d=minus(s.to,s.from), length=norm(d);
  if(!(length>0 && Number.isFinite(length))) return false;
  const along=dot(minus(p,s.from),d)/length;
  return along>=-E && along<=length+E;
}
function bounds(s:Segment){
  if(s.arc) return [s.arc.center[0]-s.arc.radius,s.arc.center[1]-s.arc.radius,
    s.arc.center[0]+s.arc.radius,s.arc.center[1]+s.arc.radius] as const;
  return [Math.min(s.from[0],s.to[0]),Math.min(s.from[1],s.to[1]),
    Math.max(s.from[0],s.to[0]),Math.max(s.from[1],s.to[1])] as const;
}
function boxesMayMeet(a:Segment,b:Segment){
  const p=bounds(a),q=bounds(b);
  return p[0]<=q[2]+E && q[0]<=p[2]+E && p[1]<=q[3]+E && q[1]<=p[3]+E;
}
const sharedIndex=(p:XY,shared:readonly XY[])=>shared.findIndex(x=>close(p,x));
function onlyShared(roots:readonly XY[],shared:readonly XY[]) {
  const seen=new Set<number>();
  for(const root of roots){
    const k=sharedIndex(root,shared);
    // Two roots at the same junction are too close to distinguish reliably.
    if(k<0 || seen.has(k)) return false;
    seen.add(k);
  }
  return seen.size===shared.length;
}

function lineLine(a:Segment,b:Segment,shared:readonly XY[]) {
  const d=minus(a.to,a.from),e=minus(b.to,b.from),p=minus(b.from,a.from);
  const ld=norm(d),le=norm(e), den=cross(d,e);
  if(!(ld>0 && le>0 && Number.isFinite(ld) && Number.isFinite(le))) return false;
  if(Math.abs(den)>E*ld*le){
    const t=cross(p,e)/den,u=cross(p,d)/den;
    if(t< -E/ld || t>1+E/ld || u< -E/le || u>1+E/le) return shared.length===0;
    return onlyShared([plus(a.from,scaled(d,t))],shared);
  }
  const normal=perpendicular(scaled(d,1/ld)), n=dot(p,normal), m=dot(minus(b.to,a.from),normal);
  if((n>E && m>E)||(n< -E && m< -E)) return shared.length===0;
  const unit=scaled(d,1/ld), s=dot(p,unit), t=dot(minus(b.to,a.from),unit);
  const overlap=Math.min(ld,Math.max(s,t))-Math.max(0,Math.min(s,t));
  if(overlap< -E) return shared.length===0;
  // A straight continuation is allowed only where the projections have no
  // overlapping interior. This also refuses coincident and reversed copies.
  return shared.length===1 && overlap<=0;
}

function cardinalTangentAt(line:Segment,s:NonNullable<Segment["arc"]>,point:XY) {
  const d=minus(line.to,line.from),r=minus(point,s.center);
  return (d[0]===0 && r[1]===0 && Math.abs(Math.abs(r[0])-s.radius)<=E) ||
    (d[1]===0 && r[0]===0 && Math.abs(Math.abs(r[1])-s.radius)<=E);
}
function lineArc(line:Segment,curve:Segment,shared:readonly XY[]) {
  const s=curve.arc!,direction=minus(line.to,line.from),len=norm(direction);
  if(!(len>0 && Number.isFinite(len) && s.radius>0 && Number.isFinite(s.radius))) return false;
  const axis=scaled(direction,1/len), delta=minus(s.center,line.from);
  const dist=Math.abs(cross(axis,delta)), gap=s.radius-dist;
  if(gap< -E) return shared.length===0;
  const foot=plus(line.from,scaled(axis,dot(axis,delta)));
  const valid=(p:XY)=>lineDomain(line,p) && onSweep(s,p);
  if(gap<=E){
    // The uncertainty in the roots near tangency is O(sqrt(r * epsilon)),
    // not epsilon. Refuse potential contact near either bounded endpoint.
    const envelope=Math.sqrt(E*(2*s.radius+E));
    const d=minus(line.to,line.from), len=norm(d);
    const along=dot(minus(foot,line.from),d)/len;
    if(along<-envelope || along>len+envelope) return shared.length===0;
    if(shared.length===1 && close(foot,shared[0]!) && cardinalTangentAt(line,s,shared[0]!)) return true;
    const endGap=Math.min(norm(minus(foot,curve.from)),norm(minus(foot,curve.to)));
    return shared.length===0 && !onSweep(s,foot) && endGap>envelope;
  }
  const offset=Math.sqrt(gap*(s.radius+dist));
  return onlyShared([plus(foot,scaled(axis,-offset)),plus(foot,scaled(axis,offset))].filter(valid),shared);
}

function arcArc(a:Segment,b:Segment,shared:readonly XY[]) {
  const s=a.arc!,t=b.arc!;
  if(s.center[0]===t.center[0] && s.center[1]===t.center[1] && s.radius===t.radius){
    // Same analytic circle. Endpoints in the interior or a midpoint in a
    // coextensive arc imply overlapping boundaries, not a vertex.
    if(interior(s,t.angle+t.sweep/2)||interior(t,s.angle+s.sweep/2)) return false;
    for(const [edge,other] of [[a,t],[b,s]] as const){
      for(const p of [edge.from,edge.to]){
        if(interior(other,pointAngle(other,p))) return false;
        if(onSweep(other,p) && sharedIndex(p,shared)<0) return false;
      }
    }
    return true;
  }
  const delta=minus(t.center,s.center),d=norm(delta),sum=s.radius+t.radius,diff=Math.abs(s.radius-t.radius);
  if(d>sum+E || d<diff-E) return shared.length===0;
  if(d<=E || Math.abs(d-sum)<=E || Math.abs(d-diff)<=E) return false;
  const x=(d*d+(s.radius-t.radius)*(s.radius+t.radius))/(2*d);
  const h2=(s.radius-x)*(s.radius+x);
  if(h2<=0 || !Number.isFinite(h2)) return false;
  const axis=scaled(delta,1/d), p=plus(s.center,scaled(axis,x));
  const offset=scaled(perpendicular(axis),Math.sqrt(h2));
  const roots=[minus(p,offset),plus(p,offset)].filter(r=>onSweep(s,r)&&onSweep(t,r));
  return onlyShared(roots,shared);
}

/** Only explicit graph incidences may touch. Bounding boxes cannot certify
 * intersections; they are used solely to avoid disjoint pair calculations. */
export function mixedSegmentsClear(a:Segment,b:Segment,shared:readonly XY[]):boolean {
  if(!boxesMayMeet(a,b)) return shared.length===0;
  if(a.arc && b.arc) return arcArc(a,b,shared);
  if(a.arc) return lineArc(b,a,shared);
  if(b.arc) return lineArc(a,b,shared);
  return lineLine(a,b,shared);
}
export function directedArea({segment:s,reversed}:DirectedSegment) {
  const contribution=s.arc
    ? (cross(s.arc.center,minus(s.to,s.from))+s.arc.radius*s.arc.radius*s.arc.sweep)/2
    : cross(s.from,s.to)/2;
  return reversed ? -contribution : contribution;
}

function pointSegmentDistance(p:XY,s:Segment) {
  if(s.arc){
    if(onSweep(s.arc,p)) return Math.abs(norm(minus(p,s.arc.center))-s.arc.radius);
    return Math.min(norm(minus(p,s.from)),norm(minus(p,s.to)));
  }
  const v=minus(s.to,s.from),lenSq=dot(v,v);
  if(!(lenSq>0 && Number.isFinite(lenSq))) return norm(minus(p,s.from));
  const t=clamp(dot(minus(p,s.from),v)/lenSq,0,1);
  return norm(minus(p,plus(s.from,scaled(v,t))));
}

/** A ray through arc chords is used only once proved equivalent at this
 * query: the query is outside every analytic arc-to-chord deformation
 * envelope. Within the envelope, return unknown instead of guessing. */
export function mixedContourContains(loop:readonly DirectedSegment[],query:XY):boolean|null {
  let parity=false;
  function ray(a:XY,b:XY){
    if((a[1]>query[1])!==(b[1]>query[1])){
      const x=a[0]+(b[0]-a[0])*(query[1]-a[1])/(b[1]-a[1]);
      if(x>query[0]) parity=!parity;
    }
  }
  for(const {segment:s,reversed} of loop){
    const from=reversed?s.to:s.from,to=reversed?s.from:s.to;
    if(!s.arc){
      if(pointSegmentDistance(query,s)<=E) return null;
      ray(from,to);continue;
    }
    if(!Number.isFinite(s.arc.sweep) || s.arc.sweep<=0 || !Number.isFinite(s.arc.radius) || s.arc.radius<=0) return null;
    const count=Math.ceil(s.arc.sweep/(Math.PI/16)),step=s.arc.sweep/count;
    const sagitta=s.arc.radius*(1-Math.cos(step/2));
    if(pointSegmentDistance(query,s)<=sagitta+E) return null;
    const start=s.arc.angle+(reversed?s.arc.sweep:0),sense=reversed?-1:1;
    let prev=from;
    for(let i=1;i<=count;i++){
      const next=i===count?to:circlePoint(s.arc,start+sense*i*step);
      ray(prev,next);prev=next;
    }
  }
  return parity;
}
