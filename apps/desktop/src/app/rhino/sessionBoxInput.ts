import {parseModelLength,type MeasurementUnit} from "../../core/measurement";
import {centeredCanonicalBox} from "./canonicalBoxInput";
import type {CanonicalBoxInput} from "./canonicalBox";

type Input=Readonly<{kind:"pick"}|{kind:"dimensions";box:CanonicalBoxInput}|{kind:"unsupported"}>;
const unsupported={kind:"unsupported"} as const;

/** Bare Box uses the shared picker; typed Box accepts precisely three lengths. */
export function parseSessionBoxInput(raw:string,units:MeasurementUnit):Input {
  let rest=raw.trim();
  if(!rest)return {kind:"pick"};
  const lengths=new Map<string,number>();
  while(rest){
    const match=/^(width|depth|height)\s*=\s*(\S+)(?:\s+|$)/i.exec(rest);
    if(!match)return unsupported;
    const key=match[1].toLowerCase(),value=parseModelLength(match[2],units);
    if(lengths.has(key)||value===null||value<=0)return unsupported;
    lengths.set(key,value);
    rest=rest.slice(match[0].length);
  }
  const w=lengths.get("width"),d=lengths.get("depth"),h=lengths.get("height");
  return w===undefined||d===undefined||h===undefined
    ? unsupported : {kind:"dimensions",box:centeredCanonicalBox([w,d,h])};
}
