import { parseModelLength } from "../core/measurement";
import type { RhinoUnitSystem } from "../types/blueprint";

/** Empty input is a prompt, never an implicit ten-metre extrusion. */
export function surfaceExtrusionArgs(raw: string, units: RhinoUnitSystem) {
  let height: number | null = null;
  let direction: [number, number, number] | undefined;
  const tokens = raw.trim().replace(/\s*=\s*/g, "=").replace(/\s*,\s*/g, ",")
    .replace(/(\d)\s+(mm|cm|m|in|ft)\b/gi, "$1$2").split(/\s+/);
  for (const token of tokens) {
    if (/^Solid=(yes|true|1)$/i.test(token)) continue;
    if (/^(Direction|Axis)=/i.test(token)) {
      const parts = token.slice(token.indexOf("=") + 1).split(",");
      if (direction || parts.length !== 3 || parts.some(s => !/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(s))) return null;
      direction = [Number(parts[0]), Number(parts[1]), Number(parts[2])];
      const length = Math.hypot(...direction);
      if (!Number.isFinite(length) || !length) return null;
      continue;
    }
    if (height !== null) return null;
    height = parseModelLength(token.replace(/^(Height|H|Distance)=/i, ""), units);
    if (!height) return null;
  }
  return height === null ? null : { height, direction };
}
