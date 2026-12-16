import type { ParsedCommand } from "./commands";

type Field = "radius" | "center" | "start" | "end" | "segments";
type Result = "legacy" | "unsupported-mode" | "invalid";
const NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
const finite = (value: string) => NUMBER.test(value) && Number.isFinite(Number(value));
const coordinates = (value: string) => {
  const parts = value.split(",");
  return parts.length === 3 && parts.every(finite);
};
const mode = /^[-_!]*(?:3point|startpoint|throughpoint|tangent|direction|midpoint|extension|tilted|deformable|length)(?:=|$)/i;
const centerMode = /^[-_!]*center(?:=(?:yes|no|on|off|true|false))?$/i;

function named(key: string): [Field, string] | undefined {
  // Catalog keys are case-folded; auxiliary primitive options are exact keys.
  switch (key.toLowerCase()) {
    case "radius": return ["radius", "Radius"];
    case "center": return ["center", "Center"];
    case "angle": return ["end", "Angle"];
  }
  switch (key) {
    case "startDeg": case "start_deg": case "StartAngle": return ["start", key];
    case "endDeg": case "end_deg": return ["end", key];
    case "segments": case "Segments": return ["segments", key];
  }
}

/** Verify every explicit ordinary Arc argument before legacy primitive authoring.
 * Keep unsuffixed world metres/degrees exactly as the existing constructor. */
export function arcDirectGuard({rawArgs, options}: Pick<ParsedCommand, "rawArgs" | "options">): Result {
  const raw = rawArgs.trim();
  if (!raw) return "legacy"; // Bare viewport and legacy macro semantics aren't in this guard.
  const fields = new Map<Field, string>();
  for (const rawToken of raw.replace(/\s*=\s*/g, "=").split(/\s+/)) {
    const token = rawToken.replace(/^\(([^()]*)\)$/, "$1");
    if (mode.test(token) || centerMode.test(token)) return "unsupported-mode";
    const eq = token.indexOf("=");
    let field: Field, key: string, value: string;
    if (eq >= 0) {
      const assignment = named(token.slice(0, eq));
      if (!assignment) return "invalid";
      [field, key] = assignment;
      value = token.slice(eq + 1);
    } else {
      value = token;
      if (coordinates(value)) { field = "center"; key = "Center"; }
      else if (finite(value) && !fields.has("radius")) { field = "radius"; key = "Radius"; }
      else if (finite(value)) { field = "end"; key = "Angle"; }
      else return "invalid";
    }
    // Do not pass a token if the existing dispatcher would use another value.
    if (fields.has(field) || options[key] !== value) return "invalid";
    if (field === "center" ? !coordinates(value) : !finite(value)) return "invalid";
    if ((field === "radius" || field === "segments") && Number(value) <= 0) return "invalid";
    fields.set(field, value);
  }
  const start = Number(fields.get("start") ?? 0), end = Number(fields.get("end") ?? options.Angle ?? 180);
  return Number.isFinite(end - start) && end !== start ? "legacy" : "invalid";
}
