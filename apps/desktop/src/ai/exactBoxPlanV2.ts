import { simpleBoxIntent } from "./simpleBoxIntent";

type MetreEvidence = Readonly<{unit:"m";width:number;depth:number;height:number}>;
export type ReadyAiExactBoxV2 = Readonly<{
  kind:"ready";
  name:"Box";
  rawArgs:string;
  commandLine:string;
  metres:MetreEvidence;
}>;
type InvalidMetreEvidence = Readonly<{kind:"invalidMetres"}>;
const invalid = {kind:"invalidMetres"} as const;
const keys = ["unit","width","depth","height"] as const;
const positive = (value:unknown):value is number =>
  typeof value==="number" && Number.isFinite(value) && value>0;

/** This seam consumes an already verified local SI measurement, not an AI
 * command string. The suffix is part of the command contract: otherwise
 * Rust v2 authoring parses the value in the active document units. */
export function prepareAiBoxMetresV2(input:unknown):ReadyAiExactBoxV2|InvalidMetreEvidence {
  if(!input || typeof input!=="object" || Array.isArray(input) ||
      Object.keys(input).length!==keys.length || !keys.every(k=>Object.prototype.hasOwnProperty.call(input,k)))
    return invalid;
  const {unit,width,depth,height}=input as Record<typeof keys[number],unknown>;
  if(unit!=="m"||!positive(width)||!positive(depth)||!positive(height))return invalid;
  const metres=Object.freeze({unit,width,depth,height});
  // String() leaves the exact floating-point precision and scientific
  // notation intact. The existing exact command parser owns dimensional IO.
  const rawArgs=`Width=${width}m Depth=${depth}m Height=${height}m`;
  return Object.freeze({kind:"ready",name:"Box",rawArgs,commandLine:`Box ${rawArgs}`,metres});
}

/** Local, explicit-dimensions grammar only. Never infer a missing unit,
 * reinterpret an editable macro, or create ordinary/mesh fallback geometry. */
export function planLocalAiExactBoxV2(prompt:string):ReadyAiExactBoxV2|InvalidMetreEvidence|
  {kind:"needsDimensions";reason?:"non-positive"}|{kind:"unhandled"} {
  const box=simpleBoxIntent(prompt);
  if(!box)return {kind:"unhandled"};
  if(box.kind==="needs-dimensions")return box.reason ? {kind:"needsDimensions",reason:box.reason} : {kind:"needsDimensions"};
  return prepareAiBoxMetresV2({unit:"m",...box.dimensions});
}
