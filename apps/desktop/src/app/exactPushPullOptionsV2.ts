import {parseModelLength,type MeasurementUnit} from "../core/measurement";

/** The default is the native automatic PushPull. The explicitly chosen
 * Extrude and Extend operations are distinct kernel commands. */
export type ExactPushPullOptionsV2=Readonly<{mode?:"extrude"|"extend";distance?:number}>;
export function parseExactPushPullOptionsV2(raw:string,units:MeasurementUnit):ExactPushPullOptionsV2|undefined{
  let text=raw.trim();
  if(!text)return {};
  const length=parseModelLength(text,units);
  if(length!==null&&Number.isFinite(length)&&length!==0)return {distance:length};
  let mode:ExactPushPullOptionsV2["mode"],distance:number|undefined;
  while(text){
    const named=/^_?(mode|distance|dist|d|value)\s*=\s*(\S+?)(?:\s+(mm|cm|m|in|ft)(?=\s|$))?(?:\s+|$)/i.exec(text);
    if(!named)return;
    const [,key,value,unit]=named;
    if(key.toLowerCase()==="mode"){
      const next=value.toLowerCase();
      if(mode||unit||next!=="extrude"&&next!=="extend")return;
      mode=next;
    }else{
      const next=parseModelLength(value+(unit??""),units);
      if(distance!==undefined||next===null||!Number.isFinite(next)||next===0)return;
      distance=next;
    }
    text=text.slice(named[0].length).trim();
  }
  return {...(mode?{mode}:{}),...(distance!==undefined?{distance}:{})};
}
