import { parseModelLength, type MeasurementUnit } from "../core/measurement";
import { applyInteractivePoint, startInteractiveSession, type SessionStepOutcome } from "./interactive";

type Point = [number, number, number];
const decimal = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;

function point(text: string, units: MeasurementUnit = "m"): Point | null {
  const parts = text.replace(/^\((.*)\)$/, "$1").split(",");
  if (parts.length !== 3) return null;
  const values = parts.map(v => parseModelLength(v, units));
  if (values.some(v => v === null || !Number.isFinite(v))) return null;
  return [values[0]!, values[1]!, values[2]!];
}

function parseAxis(text: string, units: MeasurementUnit): Point | null {
  const low = text.trim().toLowerCase();
  if (low === "x") return [1, 0, 0];
  if (low === "y") return [0, 1, 0];
  if (low === "z") return [0, 0, 1];
  return point(text, units);
}

const fail = (reason: string): SessionStepOutcome => ({
  status: "cancel", session: null, logMessage: "Scale1D: " + reason,
});

/** Read raw arguments: the general command parser pre-populates Factor=1.5 and
 * Axis=X, even when a user mistypes a field or supplies three coordinates. */
export function explicitScale1D(raw: string, targetIds: string[], units: MeasurementUnit = "m"): SessionStepOutcome {
  if (typeof raw !== "string") return fail("Expected arguments.");
  const options = new Map<string, string>();
  const positional: string[] = [];
  const aliases: Record<string, string> = {
    direction: "axis", scale: "factor", scalefactor: "factor",
    base: "center", centre: "center", point: "center", origin: "center",
  };
  for (const token of raw.trim().replace(/\s*=\s*/g, "=").replace(/\s*,\s*/g, ",").split(/\s+/)) {
    if (!token) continue;
    if (!token.includes("=")) { positional.push(token); continue; }
    const [key, value, extra] = token.split("=");
    const k = aliases[key.toLowerCase()] ?? key.toLowerCase();
    if (!["copy", "axis", "center", "factor"].includes(k) || options.has(k) || !value || extra !== undefined)
      return fail("Invalid or duplicate option: " + token);
    options.set(k, value);
  }
  const copyText = options.get("copy") ?? "No";
  if (!/^(yes|no|true|false|1|0)$/i.test(copyText)) return fail("Use Copy=Yes or Copy=No.");
  const copy = /^(yes|true|1)$/i.test(copyText);
  options.delete("copy");

  if (!options.size && positional.length === 3 && positional[0].includes(",")) {
    let session = startInteractiveSession("Scale1D", { Copy: copy ? "Yes" : "No" }, targetIds);
    for (const token of positional) {
      const p = point(token, units);
      if (!p) return fail("Expected three finite x,y,z points.");
      const outcome = applyInteractivePoint(session, p, "Default", []);
      if (outcome.status === "commit") return outcome;
      if (!outcome.session || outcome.session.pickedPoints.length === session.pickedPoints.length)
        return fail("First reference point must differ from the base.");
      session = outcome.session;
    }
    return fail("Expected base, reference and destination.");
  }
  // Legacy positional order: factor, center, axis.
  for (const value of positional) {
    const key = value.includes(",") ? (options.has("center") ? "axis" : "center") : "factor";
    if (options.has(key)) return fail("Too many arguments.");
    options.set(key, value);
  }
  const factor = options.get("factor") ?? "";
  const pivot = point(options.get("center") ?? "0,0,0", units);
  const axis = parseAxis(options.get("axis") ?? "", units);
  if (!decimal.test(factor) || !Number.isFinite(Number(factor)) || !pivot || !axis)
    return fail("Supply Factor and Axis=x,y,z with optional Center=x,y,z, or three points.");
  const length = Math.hypot(axis[0], axis[1], axis[2]);
  if (length < 1e-12 || !Number.isFinite(length)) return fail("Supply a finite nonzero axis.");
  return {
    status: "commit", session: null, logMessage: `Scale1D ×${factor}`,
    transformAction: {
      kind: "scale1d", targetIds, pivot, copy, scaleFactor: Number(factor),
      scaleAxis: [axis[0] / length, axis[1] / length, axis[2] / length],
    },
  };
}
