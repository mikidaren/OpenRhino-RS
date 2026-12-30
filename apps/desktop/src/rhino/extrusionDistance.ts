import { parseModelLength } from "../core/measurement";
import type { RhinoUnitSystem } from "../types/blueprint";

// https://docs.mcneel.com/rhino/9/help/en-us/commands/extrudecrv.htm
// A bare distance is relative to the live preview. TOMO's explicit Height=
// option is a signed world-Z offset and deliberately bypasses this conversion.
export function extrusionOffset(baseZ: number, cursorZ: number, distance?: number): number {
  if (!Number.isFinite(baseZ) || !Number.isFinite(cursorZ)) return 0;
  if (distance !== undefined && !Number.isFinite(distance)) return 0;
  const delta = cursorZ - baseZ;
  if (distance === undefined) return Math.abs(delta) > 1e-12 ? delta : 0;
  // With no visible preview, use +Z (including keyboard-only commands).
  return delta < -1e-12 ? -distance : distance;
}

/** Read the complete scalar from the command, not a numeric prefix or the
 * catalog default that shadows H/Distance. Only the existing Z path is supported. */
export function explicitExtrusionHeight(raw: string, units: RhinoUnitSystem): number | null {
  if (typeof raw !== "string") return null;
  if (!raw.trim()) return 10; // Existing no-argument macro default, in model metres.
  const text = raw.trim().replace(/\s*=\s*/g, "=")
    .replace(/(?:^|\s)(?:Direction=0,0,1|Both=(?:false|no|0))(?=\s|$)/gi, " ")
    .trim().replace(/^(?:Height|H|Distance)=/i, "");
  const height = parseModelLength(text, units);
  return height !== null && Math.abs(height) > 1e-12 ? height : null;
}

/** The direct ExtrudeCrv command accepts a single explicit Solid=Yes|No.
 * Keep the legacy height parser and no-argument macro default unchanged. */
export function explicitExtrusionOptions(raw: string, units: RhinoUnitSystem):
  {height: number; solid?: "yes" | "no"} | {error: "solid" | "height"} {
  if (typeof raw !== "string") return {error:"height"};
  if (!raw.trim()) return {height: 10};
  const heightArgs: string[] = [];
  let solid: "yes" | "no" | undefined;
  for (const token of raw.trim().replace(/\s*=\s*/g, "=").split(/\s+/)) {
    if (!/^Solid(?:=|$)/i.test(token)) {
      heightArgs.push(token);
      continue;
    }
    const value = /^Solid=(yes|no)$/i.exec(token)?.[1].toLowerCase();
    if (solid || (value !== "yes" && value !== "no")) return {error:"solid"};
    solid = value;
  }
  const height = heightArgs.length ? explicitExtrusionHeight(heightArgs.join(" "), units) : null;
  return height === null ? {error:"height"} : {height, solid};
}
