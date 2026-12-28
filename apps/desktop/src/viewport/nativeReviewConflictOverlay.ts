import {Box3,Box3Helper,Group,Vector3} from "three";
import type {DesignConfirmationNotice} from "../components/NativeTomoAIDesignNotices";
export type ConflictMarker={key:string;kind:string;level:string;sourceSha256:string;side:"current"|"accepted";bounds:[number,number,number][]};
function bounds(value:unknown):[number,number,number][]|undefined{
  if(!Array.isArray(value)||value.length!==2||!value.every(a=>Array.isArray(a)&&a.length===3&&a.every(Number.isFinite)))return;
  const [a,b]=value as number[][];
  if(a.some((x,i)=>x>b[i]))return;
  return [a,b].map(v=>v.map(n=>n*.001) as [number,number,number]);
}
/** Only numeric bounds emitted in a real notice. Instance/member names
 * remain descriptive, never fabricated geometry or selectable native IDs. */
export function reviewConflictMarkers(notices?:readonly DesignConfirmationNotice[]|null):ConflictMarker[]{
  const result:ConflictMarker[]=[];
  notices?.forEach((notice,i)=>{
    const pin=notice.source_context?.source_sha256??notice.source_sha256;
    if(!pin||! /^[0-9a-f]{64}$/.test(pin))return;
    const level=notice.conflict?.level_id??notice.local_change?.level_id;
    if(!level)return;
    notice.conflict?.examples?.forEach((example,j)=>{
      if(!example.kind)return;
      for(const side of ["current","accepted"] as const){
        const b=bounds(example[side]?.bounds_mm);
        if(b)result.push({key:`${i}:${j}:${side}`,kind:example.kind,level,sourceSha256:pin,side,bounds:b});
      }
    });
  });
  return result;
}
export function buildNativeReviewConflictOverlay(markers:readonly ConflictMarker[]){
  const group=new Group();group.name="Nominal native review evidence (read-only)";
  for(const marker of markers){
    const box=new Box3(new Vector3(...marker.bounds[0]),new Vector3(...marker.bounds[1]));
    const wire=new Box3Helper(box,marker.side==="current"?0xef5f38:0xffbf55);
    wire.name=marker.key;wire.renderOrder=10;wire.raycast=()=>{};
    const material=wire.material;
    if(!Array.isArray(material)){material.depthTest=false;material.depthWrite=false;}
    group.add(wire);
  }
  return {group,dispose(){for(const child of [...group.children]){
    const wire=child as Box3Helper;wire.geometry.dispose();if(!Array.isArray(wire.material))wire.material.dispose();wire.removeFromParent();
  }group.removeFromParent();}};
}
