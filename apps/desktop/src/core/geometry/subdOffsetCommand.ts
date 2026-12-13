import { parseModelLength } from "../measurement";
import type { ControlOffsetOptions } from "./subdOffset";

// Use raw arguments, not catalog defaults. A generated distance or an
// unrecognized offset method must never create a copy.
export function parseSubDOffset(raw: string, units: Parameters<typeof parseModelLength>[1]): ControlOffsetOptions {
  const usage = "OffsetSubD: select whole SubDs, then use Offset=ControlPoints Distance=100mm [BothSides=Yes|No] [Solid=No]. Smooth surface distance is approximate.";
  const args = new Map<string,string>();
  for (const token of raw.trim().split(/\s+/)) {
    const pair = /^(offset|distance|bothsides|solid)=([^=]+)$/i.exec(token);
    if (!pair || args.has(pair[1].toLowerCase())) throw Error(usage);
    args.set(pair[1].toLowerCase(), pair[2].toLowerCase());
  }
  const distance = parseModelLength(args.get("distance") ?? "", units);
  const sides = args.get("bothsides") ?? "no";
  if (!distance || args.get("offset") !== "controlpoints" || (args.get("solid") ?? "no") !== "no" ||
      !["yes","no"].includes(sides)) throw Error(usage);
  return { offset:"ControlPoints", distance, bothSides:sides === "yes", solid:false };
}
