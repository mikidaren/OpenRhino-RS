import type { RhinoUnitSystem } from "../../types/blueprint";
import { parseModelLength } from "../../core/measurement";
import { resolveCommandInput, type ParsedCommand } from "../../rhino/commands";
import { findOptString } from "../sceneHelpers";

const aliases=["Dist","D","Value","Distance"];
const distanceKeys=new Set(aliases.map(s=>s.toLowerCase()));

/** Parse the authored mode and distance once, before applying the two owner
 * policies. A catalog placeholder only sets a default, never a write intent. */
function readAuthoredPushPull(command:ParsedCommand,units:RhinoUnitSystem) {
  const supplied=command.explicitOptions ?? resolveCommandInput("PushPull "+command.rawArgs)?.explicitOptions;
  const hasDistance=!!supplied && [...supplied].some(key=>distanceKeys.has(key.toLowerCase()));
  const hasMode=/(?:^|[\s(])mode\s*=/i.test(command.rawArgs);
  return {
    hasDistance,
    distance:hasDistance ? parseModelLength(findOptString(command.options,aliases) ?? "",units) : null,
    hasMode,
    mode:hasMode ? findOptString(command.options,["Mode"]) : undefined,
  };
}

export function readPushPullInput(command:ParsedCommand,units:RhinoUnitSystem,defaultExtrude:boolean) {
  const {hasDistance,distance,mode}=readAuthoredPushPull(command,units);
  const extrude=mode ? !/(extend|move)/i.test(mode) : defaultExtrude;
  if (!hasDistance) return {kind:"prompt" as const,extrude};
  return distance ? {kind:"ready" as const,distance,extrude} : {kind:"invalid" as const};
}

/** A text prompt owns one captured face and one explicit commit, not the
 * catalog's numeric placeholder. Retry option-only or invalid input safely. */
export function createPushPullTextIntent(units:RhinoUnitSystem,defaultExtrude:boolean,current:()=>boolean) {
  let taken=false, extrude=defaultExtrude;
  return (raw:string)=>{
    if (taken || !current()) return {kind:"stale" as const};
    const text=raw.trim().replace(/(\d)\s+(mm|cm|m|in|ft)\b/gi,"$1$2");
    const reply=readPushPullInput(resolveCommandInput("PushPull "+text)!,units,extrude);
    if (reply.kind==="prompt") extrude=reply.extrude;
    if (reply.kind==="ready") taken=true;
    return reply;
  };
}
