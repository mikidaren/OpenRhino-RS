import type { Pt } from "./types";
import type { ExactInterpolationOptionsV2 } from "./exactSurfacePickToolV2";

type XYZ={x:number;y:number;z:number};
type Request={points:XYZ[];mode:"controls"|"interpolate";degree?:number;closed:boolean}&ExactInterpolationOptionsV2;
type Sampler=(request:Request)=>Promise<XYZ[]|undefined>;
let loaded:Promise<typeof import("tomo-body-wasm")>|undefined;
async function sample(request:Request,current?:()=>boolean):Promise<XYZ[]|undefined>{
  const wasm=await (loaded??=import("tomo-body-wasm").then(async m=>{await m.default();return m;}));
  if(current?.()===false)return;
  const response=JSON.parse(wasm.preview_point_curve_v2(JSON.stringify(request)));
  if(response?.ok!==true||!Array.isArray(response.points)||response.points.length!==65||
     !response.points.every((p:XYZ)=>p&&[p.x,p.y,p.z].every(Number.isFinite)))return;
  return response.points;
}
const xyz=([x,y,z]:Pt):XYZ=>({x,y,z});
const same=(a:Pt|undefined,b:Pt)=>a?.every((v,i)=>v===b[i]);
const finitePt=(p:Pt)=>p.every(Number.isFinite);
const distance=(a:Pt,b:Pt)=>Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2]);
export function withoutCurveSeamV2(points:readonly Pt[]):readonly Pt[]{
  return points.length>1&&distance(points[0],points[points.length-1])<=1e-9?points.slice(0,-1):points;
}

/** Synchronous clamped or periodic uniform B-spline evaluator matching Rust's exact knot vector
 * in `point_curves_v2.rs` so Control Point Curve preview renders at 60fps without
 * flashing blank while the WASM sampler is in flight or unavailable. */
export function sampleControlPointCurveV2(
  points:readonly Pt[],
  degree?:number,
  samples=65,
  closed=false,
):XYZ[]|undefined{
  const count=points.length;
  if(count<2||samples<2||points.some(p=>!finitePt(p)))return;
  const deg=Math.min(degree??3,count-1);
  if(!Number.isInteger(deg)||deg<1)return;
  const controls=closed?[...points,...points.slice(0,deg)]:points;
  const n=controls.length,end=n-deg;
  const knots=new Array<number>(n+deg+1);
  for(let i=0;i<knots.length;i++)knots[i]=closed?i-deg:Math.min(Math.max(i-deg,0),end);
  const out:XYZ[]=new Array(samples);
  const d:Pt[]=new Array(deg+1);
  for(let s=0;s<samples;s++){
    if(!closed&&s===0){out[s]=xyz(controls[0]);continue;}
    if(!closed&&s===samples-1){out[s]=xyz(controls[n-1]);continue;}
    const u=(s/(samples-1))*end;
    let span=n-1;
    for(let i=deg;i<n;i++){
      if(u>=knots[i]&&u<knots[i+1]){span=i;break;}
    }
    for(let j=0;j<=deg;j++){
      const p=controls[span-deg+j];
      d[j]=[p[0],p[1],p[2]];
    }
    for(let r=1;r<=deg;r++){
      for(let j=deg;j>=r;j--){
        const left=knots[span-deg+j];
        const right=knots[span+1+j-r];
        const denom=right-left;
        const alpha=denom>0?(u-left)/denom:0;
        const prev=d[j-1],curr=d[j];
        d[j]=[
          prev[0]*(1-alpha)+curr[0]*alpha,
          prev[1]*(1-alpha)+curr[1]*alpha,
          prev[2]*(1-alpha)+curr[2]*alpha,
        ];
      }
    }
    const p=d[deg];
    if(!finitePt(p))return;
    out[s]=xyz(p);
  }
  return out;
}

/** Lightweight centripetal Catmull-Rom preview through authored interpolation points. */
export function sampleInterpCurveV2(points:readonly Pt[],samples=65):XYZ[]|undefined{
  const n=points.length;
  if(n<2||samples<2||points.some(p=>!finitePt(p)))return;
  if(n===2){
    const [a,b]=points;
    return Array.from({length:samples},(_,i)=>{
      const t=i/(samples-1);
      return {x:a[0]+(b[0]-a[0])*t,y:a[1]+(b[1]-a[1])*t,z:a[2]+(b[2]-a[2])*t};
    });
  }
  const segCount=n-1;
  const dist=(a:Pt,b:Pt)=>Math.hypot(b[0]-a[0],b[1]-a[1],b[2]-a[2]);
  const out:XYZ[]=[];
  const perSeg=Math.max(2,Math.ceil((samples-1)/segCount));
  for(let i=0;i<segCount;i++){
    const p1=points[i],p2=points[i+1];
    const p0:Pt=i>0?points[i-1]:[2*p1[0]-p2[0],2*p1[1]-p2[1],2*p1[2]-p2[2]];
    const p3:Pt=i+2<n?points[i+2]:[2*p2[0]-p1[0],2*p2[1]-p1[1],2*p2[2]-p1[2]];
    const t0=0;
    const t1=t0+Math.sqrt(Math.max(1e-9,dist(p0,p1)));
    const t2=t1+Math.sqrt(Math.max(1e-9,dist(p1,p2)));
    const t3=t2+Math.sqrt(Math.max(1e-9,dist(p2,p3)));
    const lerpPt=(a:Pt,b:Pt,ta:number,tb:number,t:number):Pt=>{
      const d=tb-ta;
      if(d<=1e-12)return a;
      const w=(t-ta)/d;
      return [a[0]+(b[0]-a[0])*w,a[1]+(b[1]-a[1])*w,a[2]+(b[2]-a[2])*w];
    };
    const steps=i===segCount-1?perSeg:perSeg-1;
    for(let s=0;s<=steps;s++){
      if(i>0&&s===0)continue;
      const u=t1+(s/perSeg)*(t2-t1);
      const a1=lerpPt(p0,p1,t0,t1,u);
      const a2=lerpPt(p1,p2,t1,t2,u);
      const a3=lerpPt(p2,p3,t2,t3,u);
      const b1=lerpPt(a1,a2,t0,t2,u);
      const b2=lerpPt(a2,a3,t1,t3,u);
      const c=lerpPt(b1,b2,t1,t2,u);
      if(!finitePt(c))return;
      out.push(xyz(c));
    }
  }
  return out.length>=2?out:undefined;
}

/** One instance per immutable point draft. Only current-cursor samples are
 * shown. A delayed completion can repaint but never replace the session or
 * mutate any committed geometry. */
export function createPointCurveGhostV2(points:readonly Pt[],mode:Request["mode"],degree?:number,
    {sampler=sample,closed=false,interpolation={}}:{sampler?:Sampler;closed?:boolean;interpolation?:ExactInterpolationOptionsV2}={}){
  const explicit=!!(interpolation.knotStyle||interpolation.startTangent||interpolation.endTangent);
  const useSyncFallback=sampler===sample&&!explicit;
  const accepted=closed?withoutCurveSeamV2(points):points;
  const closedInterpolation=mode==="interpolate"&&closed;
  let cursor:Pt|undefined, sampled:XYZ[]|undefined, generation=0;
  let acceptedSamples:XYZ[]|undefined, acceptedPending=false;
  function request(proposed:readonly Pt[],current:()=>boolean){
    const effectiveDegree=mode==="controls"&&degree!==undefined?Math.min(degree,proposed.length-1):degree;
    const input={points:proposed.map(xyz),mode,degree:effectiveDegree,closed,...interpolation};
    return sampler===sample?sample(input,current):sampler(input);
  }
  function proposedFor(point:Pt):readonly Pt[]|undefined{
    const last=points[points.length-1];
    if(!last||!finitePt(point))return;
    const supplied=distance(last,point)<=1e-9?points:[...points,point];
    const proposed=closed?withoutCurveSeamV2(supplied):supplied;
    if(proposed.length<(closedInterpolation?4:2)||proposed.length>64)return;
    return proposed;
  }
  function syncSample(proposed:readonly Pt[]):XYZ[]|undefined{
    return mode==="controls"?sampleControlPointCurveV2(proposed,degree,65,closed):
      closed?undefined:sampleInterpCurveV2(proposed);
  }
  return {
    hover(point:Pt,repaint:()=>void){
      if(same(cursor,point))return;
      cursor=[...point];sampled=undefined;
      const mine=++generation;
      const proposed=proposedFor(point);
      if(!proposed||((acceptedPending||acceptedSamples)&&proposed.length===accepted.length&&
          proposed.every((p,i)=>same(p,accepted[i]))))return;
      void request(proposed,()=>mine===generation).then(result=>{
        if(mine!==generation)return;
        sampled=result;repaint();
      }).catch(()=>{if(mine===generation){sampled=undefined;repaint();}});
    },
    prepareAccepted(repaint:()=>void,current:()=>boolean){
      if((!closedInterpolation&&!explicit)||accepted.length<(closedInterpolation?4:2)||acceptedPending||acceptedSamples)return;
      acceptedPending=true;
      void request(accepted,current).then(result=>{
        if(!result||!current())return;
        acceptedSamples=result;repaint();
      }).catch(()=>{/* No approximate fit replaces native closed or optioned samples. */})
        .finally(()=>{acceptedPending=false;});
    },
    invalidate(){++generation;cursor=undefined;sampled=undefined;},
    acceptedPreview(){return acceptedSamples??(useSyncFallback?syncSample(accepted):undefined);},
    preview(point:Pt){
      if(same(cursor,point)&&sampled)return sampled;
      const proposed=useSyncFallback&&proposedFor(point);
      return (proposed?syncSample(proposed):undefined)??acceptedSamples;
    },
  };
}
