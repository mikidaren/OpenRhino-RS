import {isCanonicalKernelEnabled,type CanonicalBody} from "../../api/canonicalKernel";
import {applyInteractivePoint,startInteractiveSession} from "../../rhino/interactive";
import type {Pt} from "../types";
import type {InteractiveSessionState,CurveData} from "../../types/blueprint";
import type {CPlaneState} from "../../viewport/cplane";

const usage="ExactExtrude 3 Rect 6,0 10,0.25 Preview (world XY, metres). Leave a clear X or Y gap.";

// Compare authoritative world coordinates, not a render cache. The straight
// prism family has linear edges, so each coordinate reaches its extrema at
// vertices. Also demand a gap in f32: intentionally conservative at survey scale.
function separate(body:CanonicalBody, axis:"x"|"y", a:number, b:number) {
  const {origin,x_axis,y_axis,normal}=body.placement;
  let min=Infinity,max=-Infinity,span=b-a;
  for(const {point:[x,y,z]} of body.vertices) {
    const world=origin[axis]+(x_axis[axis]*x+y_axis[axis]*y+normal[axis]*z);
    min=Math.min(min,world);max=Math.max(max,world);
    span=Math.max(span,Math.abs(x)+Math.abs(y)+Math.abs(z));
  }
  // Reserve rounding room for local tessellation, rotation and GPU packing,
  // including cancellation when the old placement and local offsets oppose.
  const margin=8*2**-23*span+16*Number.EPSILON*Math.abs(origin[axis]);
  return min<=max && ((a-max>margin && Math.fround(a)>Math.fround(max)) ||
    (min-b>margin && Math.fround(min)>Math.fround(b)));
}

type Pick={frame:CPlaneState;point:(session:InteractiveSessionState)=>Promise<Pt|undefined>};

async function pickCorners({frame,point}:Pick,layer:string) {
  const exact=(a:Pt,b:Pt)=>a.length===3 && a.every((v,i)=>v===b[i]);
  if(!exact(frame.origin,[0,0,0]) || !exact(frame.xAxis,[1,0,0]) || !exact(frame.yAxis,[0,1,0]))
    throw Error("Rect requires the World XY construction plane.");
  let session=startInteractiveSession("Rectangle",{},[]);
  for(;;){
    const p=await point(session);
    if(!p) return;
    if(!p.every(Number.isFinite) || p[2]!==0) throw Error("Rect requires points at world Z=0. Check object snaps.");
    const result=applyInteractivePoint(session,p,layer,[]);
    if(result.status==="continue" && result.session){session=result.session;continue;}
    // Never publish the ordinary curve. Keep the unrounded picked endpoints.
    const first=session.pickedPoints[0];
    if(result.status!=="commit" || !first) throw Error(usage);
    return [first[0],first[1],p[0],p[1]] as const;
  }
}

export async function solveRectangle(text:string,neighbours:readonly CanonicalBody[],layer:string,id:string,
    live:()=>boolean,solve:typeof import("./prismPilot").exactCommand,pick?:Pick) {
  const parts=text.trim().split(/\s+/);
  const valid=(n:string)=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(n) && Number.isFinite(Math.fround(Number(n)));
  const height=Number(parts[1]);
  if(!isCanonicalKernelEnabled() || !valid(parts[1]!) || !(height>0)) throw Error(usage);
  let x:number,y:number,u:number,v:number;
  if(pick){
    const corners=await pickCorners(pick,layer);
    if(!corners || !live()) return;
    [x,y,u,v]=corners;
  } else {
    const first=parts[3]?.split(",")??[],second=parts[4]?.split(",")??[];
    if(parts.length!==6 || parts[2]?.toLowerCase()!=="rect" || parts[5]?.toLowerCase()!=="preview" ||
        first.length!==2 || second.length!==2 || ![...first,...second].every(valid)) throw Error(usage);
    x=Number(first[0]);y=Number(first[1]);u=Number(second[0]);v=Number(second[1]);
  }
  const left=Math.min(x,u),bottom=Math.min(y,v),right=Math.max(x,u),top=Math.max(y,v);
  if(!(height>0 && left<right && bottom<top) ||
      !neighbours.length || !neighbours.every(body=>separate(body,"x",left,right) || separate(body,"y",bottom,top))) throw Error(usage);

  // Never publish the temporary outline. Reuse the same Rust world-profile
  // certificate; anchor the display near this rectangle, not the old solid.
  const plane:CPlaneState={name:"World XY",origin:[left,bottom,0],xAxis:[1,0,0],yAxis:[0,1,0]};
  const loop:CurveData={kind:"Polyline",closed:true,id:"outline",layer,points:[
    {x:left,y:bottom,z:0},{x:right,y:bottom,z:0},{x:right,y:top,z:0},{x:left,y:top,z:0}]};
  const result=await solve("ExactExtrude "+parts[1]+" CPlane",layer,id,null,null,live,[loop],plane);
  const {mesh,owner}=result;
  if(owner.archive.version!=="canonical" || owner.shellId!==id || mesh.id!==id ||
      mesh.layer!==layer || mesh.bakeSource) throw Error("Invalid Rect receipt.");
  return {...result,placedAddition:"separatedRect" as const};
}
