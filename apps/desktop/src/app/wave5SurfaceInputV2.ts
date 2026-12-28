import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import { exactLineCoordinateV2 } from "./exactLineV2";
import type { EditHit } from "./orderedExactEditV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";

type Point = [number, number, number];
export const isBoundaryMoveV2 = (name: string, raw: string) => name === "MoveFace" && /(?:^|\s)_?ToBoundary(?:=(?:Yes|True|1))?(?:\s|$)/i.test(raw);
export const wave5SurfaceNames = ["MatchSrf","MergeSrf","Rebuild","ChangeDegree","Heightfield","MoveFace"] as const;
type Name = typeof wave5SurfaceNames[number];
export type Wave5SurfaceInputV2 = {
  name: Name;
  selected: EditHit[];
  points: Point[];
  chart: KernelDisplayPlacementV2;
  units: MeasurementUnit;
  uCount: number;
  vCount: number;
  degreeU: number;
  degreeV: number;
  continuity: 0|1|2;
  average: boolean;
  smooth: boolean;
  toPoint: boolean;
  width?: number;
  depth?: number;
  height: number;
  heights: number[];
  field?: "ucount"|"vcount"|"udegree"|"vdegree"|"width"|"depth"|"height"|"heights";
};
export const isWave5SurfaceV2=(name:string):name is Name=>(wave5SurfaceNames as readonly string[]).includes(name);
const xyz = ([x,y,z]:Point)=>({x,y,z});
const yesNo=(value:string):boolean|undefined=>/^(yes|true|on|1)$/i.test(value)?true:/^(no|false|off|0)$/i.test(value)?false:undefined;
const tag=(hit:EditHit|undefined,kind:"edge"|"face")=>hit?.component?.kind===kind?hit.component.id:undefined;
const face=(hit:EditHit|undefined)=>{
  const id=tag(hit,"face");return hit&&id?{body:hit.id,face:id}:undefined;
};

function footprint(s:Wave5SurfaceInputV2,hover?:Point) {
  const a=s.points[0],b=s.points[1]??hover;
  if(!a)return;
  const {x_axis:x,y_axis:y}=s.chart;
  const [ax,ay,az]=a;
  const vx=b?b[0]-ax:0,vy=b?b[1]-ay:0,vz=b?b[2]-az:0;
  const dx=vx*x.x+vy*x.y+vz*x.z,dy=vx*y.x+vy*y.y+vz*y.z;
  const width=s.width??Math.abs(dx),depth=s.depth??Math.abs(dy);
  if(!(width>0&&depth>0))return;
  const shiftX=dx<0?-width:0,shiftY=dy<0?-depth:0;
  return {width,depth,plane:{...s.chart,origin:{
    x:ax+x.x*shiftX+y.x*shiftY,y:ay+x.y*shiftX+y.y*shiftY,z:az+x.z*shiftX+y.z*shiftY,
  }}};
}

export function buildWave5SurfaceOpV2(s:Wave5SurfaceInputV2,hover?:Point):Record<string,unknown>|undefined {
  const [a,b]=s.selected;
  if(s.name==="MatchSrf"||s.name==="MergeSrf"){
    if(!a||!b||a.id===b.id)return;
    const ea=tag(a,"edge"),eb=tag(b,"edge"),edges={...(ea?{edge_a:ea}:{}),...(eb?{edge_b:eb}:{})};
    return s.name==="MatchSrf"
      ?{op:"match_srf",a:a.id,b:b.id,...edges,continuity:s.continuity,average:s.average}
      :{op:"merge_srf",a:a.id,b:b.id,...edges,smooth:s.smooth};
  }
  if(s.name==="Rebuild"||s.name==="ChangeDegree"){
    if(!s.selected.length)return;
    const targets=s.selected.map(h=>h.id),degree_u=s.degreeU,degree_v=s.degreeV;
    return s.name==="Rebuild"?{op:"rebuild_surface",targets,u_count:s.uCount,v_count:s.vCount,degree_u,degree_v}
      :{op:"change_surface_degree",targets,degree_u,degree_v};
  }
  if(s.name==="Heightfield"){
    const rect=footprint(s,hover);
    if(!rect||s.heights.length&&s.heights.length!==s.uCount*s.vCount)return;
    return {op:"heightfield",...rect,u_count:s.uCount,v_count:s.vCount,height:s.height,heights:s.heights};
  }
  const target=face(a);
  if(!target)return;
  if(s.toPoint){
    const point=s.points[0]??hover;
    if(point)return {op:"move_face_to_boundary",target,point:xyz(point)};
  }else{
    const boundary=face(b);
    if(boundary&&(boundary.body!==target.body||boundary.face!==target.face))return {op:"move_face_to_boundary",target,boundary};
  }
}

export function wave5ComponentV2(s:Wave5SurfaceInputV2):"edge"|"face"|undefined {
  if(s.name==="MatchSrf"||s.name==="MergeSrf")return "edge";
  if(s.name==="MoveFace"&&(!s.selected.length||!s.toPoint))return "face";
}

export function wave5SelectingV2(s:Wave5SurfaceInputV2):boolean {
  return s.name==="MoveFace"?!!wave5ComponentV2(s):s.name!=="Heightfield";
}

export function wave5OptionsV2(s:Wave5SurfaceInputV2):Record<string,string> {
  switch(s.name){
    case "MatchSrf":return {Continuity:"G"+s.continuity,Average:s.average?"Yes":"No"};
    case "MergeSrf":return {Smooth:s.smooth?"Yes":"No"};
    case "Rebuild":return {UCount:String(s.uCount),VCount:String(s.vCount),UDegree:String(s.degreeU),VDegree:String(s.degreeV)};
    case "ChangeDegree":return {UDegree:String(s.degreeU),VDegree:String(s.degreeV)};
    case "Heightfield":return {UCount:String(s.uCount),VCount:String(s.vCount),Height:formatMeasurement(s.height,1,s.units),
      Width:s.width!==undefined?formatMeasurement(s.width,1,s.units):"Pick",Depth:s.depth!==undefined?formatMeasurement(s.depth,1,s.units):"Pick",
      Heights:s.heights.length?String(s.heights.length)+" samples":"Procedural"};
    case "MoveFace":return {Point:s.toPoint?"Yes":"No",Boundary:s.toPoint?"No":"Yes"};
  }
}

export function wave5PromptV2(s:Wave5SurfaceInputV2):string {
  if(s.field)return s.name+": enter "+s.field+".";
  if(s.name==="MatchSrf"||s.name==="MergeSrf"){
    if(!s.selected.length)return s.name+": pick the first surface edge.";
    if(s.selected.length===1)return s.name+": pick the matching edge on the second surface.";
  }else if(s.name==="MoveFace"){
    if(!s.selected.length)return "MoveFace ToBoundary: pick the face to move.";
    if(!buildWave5SurfaceOpV2(s))return s.toPoint
      ?"MoveFace ToBoundary: pick a target point or enter world x,y,z."
      :"MoveFace ToBoundary: pick the boundary face, or choose Point.";
  }else if(s.name==="Heightfield"){
    if(!s.points.length)return "Heightfield: pick the first footprint corner.";
    if(s.heights.length&&s.heights.length!==s.uCount*s.vCount)return "Heightfield: enter exactly UCount × VCount samples.";
    if(!buildWave5SurfaceOpV2(s))return "Heightfield: pick the opposite corner or enter Width and Depth.";
  }else if(!s.selected.length)return s.name+": select surfaces.";
  return s.name+": adjust options or press Enter to accept the native preview.";
}

/** Option pills set the input field without staging an intermediate default. */
export function applyWave5SurfaceTextV2(s:Wave5SurfaceInputV2,raw:string):boolean {
  const input=raw.trim().replace(/^_+/,"");
  if(!input)return false;
  const low=input.toLowerCase(),kv=/^([a-z]+)\s*=\s*(.*)$/i.exec(input);
  const fieldPill=/^(ucount|vcount|udegree|vdegree|width|depth|height|heights)$/.test(low);
  const key=kv?.[1]?.toLowerCase()??(fieldPill?low:s.field??low),value=kv?.[2]?.trim()??(s.field&&!fieldPill?input:"");
  if(s.name==="MatchSrf"){
    const label=(kv&&key==="continuity"?value:low).toLowerCase();
    const continuity=/^g?([012])$/.exec(label);
    if(continuity){s.continuity=Number(continuity[1]) as 0|1|2;return true;}
    if(label==="position"||label==="tangency"||label==="curvature"){s.continuity=label==="position"?0:label==="tangency"?1:2;return true;}
    if(low==="continuity"){s.continuity=((s.continuity+1)%3) as 0|1|2;return true;}
    if(key==="average"){const b=kv?yesNo(value):!s.average;if(b===undefined)return false;s.average=b;return true;}
  }
  if(s.name==="MergeSrf"&&key==="smooth"){
    const b=kv?yesNo(value):!s.smooth;if(b===undefined)return false;s.smooth=b;return true;
  }
  if(s.name==="MoveFace"){
    if(low==="toboundary")return true;
    if(key==="boundary"){s.toPoint=false;s.points=[];return true;}
    if(key==="point"){
      const b=kv?yesNo(value):true;
      if(b!==undefined){s.toPoint=b;s.points=[];return true;}
    }
    const parsed=exactLineCoordinateV2(key==="point"&&kv?value:input,s.units);
    if("point" in parsed&&s.selected.length){s.toPoint=true;s.points=[parsed.point];return true;}
    return false;
  }
  const count=s.name==="Rebuild"||s.name==="Heightfield";
  const degree=s.name==="Rebuild"||s.name==="ChangeDegree";
  const hf=s.name==="Heightfield";
  const field=key==="ucount"||key==="vcount"?count?key:undefined:
    key==="udegree"||key==="vdegree"?degree?key:undefined:
    key==="width"||key==="depth"||key==="height"||key==="heights"?hf?key:undefined:undefined;
  if(field){
    if(!value&&!kv){s.field=field;return true;}
    if(field==="width"||field==="depth"||field==="height"){
      const v=parseModelLength(value,s.units);
      if(v===null||field!=="height"&&!(v>0))return false;
      s[field]=v;
    }else if(field==="heights"){
      if(/^procedural$/i.test(value))s.heights=[];
      else{
        const stripped=value.trim().replace(/^\[/,"").replace(/\]$/,"");
        const parts=stripped.split(/[\s,;]+/).filter(Boolean),samples=parts.map(Number);
        if(!parts.length||samples.some(v=>!Number.isFinite(v)))return false;
        s.heights=samples;
      }
    }else{
      const n=Number(value);
      if(!Number.isSafeInteger(n)||n<1||n>65536)return false;
      if(field==="udegree"||field==="vdegree"){
        if(n>32)return false;
        if(field==="udegree"){s.degreeU=n;s.uCount=Math.max(s.uCount,n+1);}
        else{s.degreeV=n;s.vCount=Math.max(s.vCount,n+1);}
      }else{
        if(n<2)return false;
        if(field==="ucount"){s.uCount=n;s.degreeU=Math.min(s.degreeU,n-1);}
        else{s.vCount=n;s.degreeV=Math.min(s.degreeV,n-1);}
      }
    }
    s.field=undefined;return true;
  }
  if(hf&&!kv&&!s.field){
    const p=exactLineCoordinateV2(input,s.units);
    if("point" in p){s.points=s.points.length?[s.points[0],p.point]:[p.point];return true;}
    const n=parseModelLength(input,s.units);if(n!==null){s.height=n;return true;}
  }
  return false;
}
