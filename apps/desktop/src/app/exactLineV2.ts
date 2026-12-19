import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {Vec3} from "../types/blueprint";

export type ExactLineCommandV2=Readonly<{type:"line";id:string;start:Vec3;end:Vec3}>;
const MIN_LENGTH_M=1e-9;
const namedPoint=/^\s*(from|to)\s*=/i;

export function isExplicitExactLineV2(name:string,raw:string):boolean {
  return name==="Line"&&namedPoint.test(raw);
}

export function exactLineFromWorldPointsV2(start:Vec3,end:Vec3,id:string):ExactLineCommandV2|undefined {
  if(!id.trim()||/[\x00-\x1f\x7f-\x9f]/.test(id))return;
  const a={x:start.x,y:start.y,z:start.z},b={x:end.x,y:end.y,z:end.z};
  const length=Math.hypot(Math.hypot(b.x-a.x,b.y-a.y),b.z-a.z);
  if(![a.x,a.y,a.z,b.x,b.y,b.z,length].every(Number.isFinite)||length<=MIN_LENGTH_M)return;
  return {type:"line",id,start:a,end:b};
}

function parseWorldPoint(text:string,units:MeasurementUnit):Vec3|undefined {
  const coords=text.split(",");
  if(coords.length!==3)return;
  const [x,y,z]=coords.map(coord=>parseModelLength(coord,units));
  if(x!=null&&y!=null&&z!=null)return {x,y,z};
}

/** Bare coordinates use document units; world picks are already in metres. */
export function prepareExactLineV2(raw:string,units:MeasurementUnit,id:string):ExactLineCommandV2|undefined {
  if(raw.length>2048||/[\r\n]/.test(raw))return;
  const named=/^(from|to)\s*=\s*(.*?)\s+(from|to)\s*=\s*(.*?)$/i.exec(raw.trim());
  if(!named||named[1].toLowerCase()===named[3].toLowerCase())return;
  const first=parseWorldPoint(named[2],units),second=parseWorldPoint(named[4],units);
  if(!first||!second)return;
  return named[1].toLowerCase()==="from"?exactLineFromWorldPointsV2(first,second,id):exactLineFromWorldPointsV2(second,first,id);
}
