import type {ExactStepSchemaV2} from "./exactAuthoringV2";

export function exactStepSchemaV2(raw:string):ExactStepSchemaV2|undefined {
  const input=raw.trim();
  if(!input)return "ap242";
  const schema=/^Schema\s*=\s*(AP214|AP242)$/i.exec(input)?.[1]?.toLowerCase();
  return schema==="ap214"||schema==="ap242"?schema:undefined;
}
