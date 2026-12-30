type Point = [number, number, number];
type TwistInput = { angle: number; pivot: Point };
type Field = "angle" | "center" | "axis";

const numberToken = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
const angleKeys = new Set(["angle", "twist", "twistdeg"]);
const centerKeys = new Set(["center", "centre", "point", "base", "origin"]);

function keyField(key: string): Field | null {
  if (typeof key !== "string") return null;
  if (angleKeys.has(key)) return "angle";
  if (centerKeys.has(key)) return "center";
  return key === "axis" ? "axis" : null;
}

function finiteNumber(text: string): number | null {
  if (typeof text !== "string") return null;
  if (!numberToken.test(text)) return null;
  const n = Number(text);
  return Number.isFinite(n) ? n : null;
}

function point(text: string): Point | null {
  if (typeof text !== "string") return null;
  const items = text.trim().replace(/^\((.*)\)$/, "$1").split(",").map((item) => finiteNumber(item.trim()));
  return items.length === 3 && items.every((item) => item !== null) ? items as Point : null;
}

/** Validate the existing mesh-only world +Z Twist inputs, not an arbitrary-axis solver.
 * Nonempty console syntax owns all arguments; an empty acceptance instead reads
 * the separately held option chips (or the catalog defaults on a bare repeat). */
export function explicitTwist(rawArgs: string, acceptedOptions: Record<string, string>): TwistInput | null {
  const raw = typeof rawArgs === "string" ? rawArgs : "";
  const opts = acceptedOptions && typeof acceptedOptions === "object" && !Array.isArray(acceptedOptions) ? acceptedOptions : {};
  const values = new Map<Field, string>();
  const accept = (field: Field | null, text: string) => {
    if (field === null || values.has(field)) return false;
    values.set(field, text.trim());
    return true;
  };
  const args = raw.trim();
  if (args) {
    for (const token of args.replace(/\s*([=,])\s*/g, "$1").replace(/\(\s*([^)]*?)\s*\)/g, "($1)").split(/\s+/)) {
      if (token === "") continue;
      const eq = token.indexOf("=");
      const text = eq === -1 ? token : token.slice(eq + 1);
      const field = eq === -1
        ? text.includes(",") ? values.has("center") ? "axis" : "center" : "angle"
        : keyField(token.slice(0, eq).toLowerCase());
      if (!accept(field, text)) return null;
    }
  } else {
    for (const [key, text] of Object.entries(opts)) {
      const field = keyField(String(key).toLowerCase());
      if (field === "angle" || field === "center") {
        const normalized = String(text).replace(/\u2212/g, "-");
        const alphabet = field === "angle" ? /^[0-9.eEdDgG°+\- ]*$/ : /^[0-9.,()eE+\- ]*$/;
        // Check the entire raw value before accept() trims regular spacing.
        // Never turn unsupported punctuation/control characters into a number.
        if (!alphabet.test(normalized) || !accept(field, normalized)) return null;
      } else if (!accept(field, String(text))) return null;
    }
  }

  const angle = finiteNumber((values.get("angle") ?? "").replace(/(?:deg|°)$/i, ""));
  // The existing deformation computes t * angle * Math.PI before dividing
  // by 180, with t reaching one. Refuse a non-finite conversion, not a clamp.
  if (angle === null || !Number.isFinite(angle * Math.PI)) return null;
  const center = values.get("center");
  const pivot = center === undefined ? [0, 0, 0] as Point : point(center);
  if (!pivot) return null;
  const axis = values.get("axis");
  if (axis !== undefined) {
    const direction = point(axis);
    if (!direction || direction[0] !== 0 || direction[1] !== 0 || direction[2] <= 0) return null;
  }
  return { angle, pivot };
}

export function twistUsage(zh: boolean) {
  return zh
    ? "Twist：仅支持绕世界 +Z 轴扭转普通网格。请输入角度，例如 Twist Angle=45 Center=0,0,0；未修改模型。"
    : "Twist: only world +Z mesh twist is supported. Enter an angle, e.g. Twist Angle=45 Center=0,0,0. Model unchanged.";
}