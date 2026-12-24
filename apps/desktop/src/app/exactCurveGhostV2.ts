import type { Pt } from "./types";

type XYZ={x:number;y:number;z:number};
type Request={points:XYZ[];mode:"controls"|"interpolate";degree?:number;closed:false};
type Sampler=(request:Request)=>Promise<XYZ[]|undefined>;
let loaded:Promise<typeof import("tomo-body-wasm")>|undefined;
async function sample(request:Request):Promise<XYZ[]|undefined>{
  const wasm=await (loaded??=import("tomo-body-wasm").then(async m=>{await m.default();return m;}));
  const response=JSON.parse(wasm.preview_point_curve_v2(JSON.stringify(request)));
  if(response?.ok!==true||!Array.isArray(response.points)||response.points.length!==65||
     !response.points.every((p:XYZ)=>p&&[p.x,p.y,p.z].every(Number.isFinite)))return;
  return response.points;
}
const xyz=([x,y,z]:Pt):XYZ=>({x,y,z});
const same=(a:Pt|undefined,b:Pt)=>a?.every((v,i)=>v===b[i]);
/** One instance per immutable point draft. Only current-cursor samples are
 * shown. A delayed completion can repaint but never replace the session or
 * mutate any committed geometry. */
export function createPointCurveGhostV2(points:readonly Pt[],mode:Request["mode"],degree?:number,sampler:Sampler=sample){
  let cursor:Pt|undefined, sampled:XYZ[]|undefined, generation=0;
  return {
    hover(point:Pt,repaint:()=>void){
      if(same(cursor,point))return;
      cursor=[...point];sampled=undefined;
      const mine=++generation,last=points[points.length-1];
      if(!last||!point.every(Number.isFinite))return;
      const distance=Math.hypot(last[0]-point[0],last[1]-point[1],last[2]-point[2]);
      const proposed=distance<=1e-9?points:[...points,point];
      if(proposed.length<2||proposed.length>64)return;
      void sampler({points:proposed.map(xyz),mode,degree,closed:false}).then(result=>{
        if(mine!==generation)return;
        sampled=result;repaint();
      }).catch(()=>{if(mine===generation){sampled=undefined;repaint();}});
    },
    invalidate(){++generation;cursor=undefined;sampled=undefined;},
    preview(point:Pt){return same(cursor,point)?sampled:undefined;},
  };
}
