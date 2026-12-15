import type { ParsedCommand } from "./commands";

type Point=[number,number,number];

export function rectangularArrayOffsets(counts:Point,spacing:Point):Point[]|null {
  const total=counts[0]*counts[1]*counts[2];
  if(!counts.every(n=>Number.isSafeInteger(n)&&n>=1) || !Number.isSafeInteger(total) || total<2 || total>5001 ||
    !spacing.every((v,k)=>Number.isFinite(v*(counts[k]-1)) && (counts[k]===1 || v!==0))) return null;
  const offsets:Point[]=[];
  for(let x=0;x<counts[0];x++)for(let y=0;y<counts[1];y++)for(let z=0;z<counts[2];z++) {
    if(x || y || z) offsets.push([x*spacing[0] || 0,y*spacing[1] || 0,z*spacing[2] || 0]);
  }
  return offsets;
}

/** Inspect user-supplied keys, never the command catalog's option defaults. */
export function explicitArrayComplete(parsed:ParsedCommand,mode:"linear"|"polar"):boolean {
  const required=mode==="linear"?["Count","Step"]:["Count","Center","Angle"];
  return required.every(key=>parsed.explicitOptions?.has(key) && !!parsed.options[key]?.trim());
}
