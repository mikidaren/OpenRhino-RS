import {isCanonicalKernelEnabled,type CanonicalBody} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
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

export async function solveRectangle(text:string,body:CanonicalBody,layer:string,id:string,
    live:()=>boolean,solve:typeof import("./prismPilot").exactCommand) {
  const parts=text.trim().split(/\s+/);
  const first=parts[3]?.split(",")??[],second=parts[4]?.split(",")??[];
  const numbers=[parts[1]!,...first,...second];
  if(!isCanonicalKernelEnabled() || parts.length!==6 || parts[2]?.toLowerCase()!=="rect" ||
      parts[5]?.toLowerCase()!=="preview" || first.length!==2 || second.length!==2 ||
      !numbers.every(n=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(n) && Number.isFinite(Math.fround(Number(n)))))
    throw Error(usage);
  const [height,x,y,u,v]=numbers.map(Number) as [number,number,number,number,number];
  const left=Math.min(x,u),bottom=Math.min(y,v),right=Math.max(x,u),top=Math.max(y,v);
  if(!(height>0 && left<right && bottom<top) ||
      !(separate(body,"x",left,right) || separate(body,"y",bottom,top))) throw Error(usage);

  // Never publish the temporary outline. Reuse the same Rust world-profile
  // certificate; anchor the display near this rectangle, not the old solid.
  const plane:CPlaneState={name:"World XY",origin:[left,bottom,0],xAxis:[1,0,0],yAxis:[0,1,0]};
  const loop:CurveData={kind:"Polyline",closed:true,id:"outline",layer,points:[
    {x:left,y:bottom,z:0},{x:right,y:bottom,z:0},{x:right,y:top,z:0},{x:left,y:top,z:0}]};
  const result=await solve("ExactExtrude "+parts[1]+" CPlane",layer,id,null,null,live,[loop],plane);
  const {mesh,owner}=result;
  if(owner.archive.version!=="canonical" || owner.shellId!==id || mesh.id!==id ||
      mesh.layer!==layer || mesh.bakeSource) throw Error("Invalid Rect receipt.");
  return {...result,placedAddition:true};
}
