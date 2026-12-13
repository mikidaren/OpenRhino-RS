import { parseModelLength } from "../measurement";

// Blueprint values stay in metres regardless of the document display unit.
export function isLengthField(kind: string, pin: string): boolean {
  return (kind === "solid.box" && (pin === "width" || pin === "depth" || pin === "height"))
    || (kind === "solid.extrude" && pin === "direction");
}

export function parseLengthDraft(raw: string): number | null {
  return parseModelLength(raw, "m");
}
