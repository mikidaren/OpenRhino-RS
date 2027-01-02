import { parseModelLength } from "../measurement";

// Blueprint values stay in metres regardless of the document display unit.
export function isLengthField(kind: string, pin: string): boolean {
  return (kind === "curve.catenary" && ["from","to","origin","end","sag","length"].includes(pin))
    || (kind === "curve.parabola" && ["center","origin","span","height","length"].includes(pin))
    || (kind === "curve.hyperbola" && ["center","a","b","radius","height"].includes(pin))
    || (kind === "solid.box" && (pin === "width" || pin === "depth" || pin === "height"))
    || (kind === "curve.rectangle" && (pin === "width" || pin === "depth"))
    || ((kind === "curve.circle" || kind === "curve.fillet_corners") && pin === "radius")
    || (kind === "nurbs.sweep2" && pin === "thickness")
    || (kind === "solid.extrude" && pin === "direction");
}

export function parseLengthDraft(raw: string): number | null {
  return parseModelLength(raw, "m");
}
