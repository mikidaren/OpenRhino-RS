export type ParameterSpec = { label?: string; required?: boolean } & (
  | { type: "number"; min?: number; max?: number; default?: number }
  | { type: "boolean"; default?: boolean }
  | { type: "string"; choices?: readonly string[]; default?: string }
);
export type ParameterSchema = Readonly<Record<string, ParameterSpec>>;
export type ParameterValues = Readonly<Record<string, number | boolean | string>>;

/** Only schema-declared parameters are coerced. Legacy handlers retain their own aliases and units. */
export function readParameters(schema: ParameterSchema, options: Readonly<Record<string, string>>): ParameterValues {
  const values: Record<string, string | number | boolean> = Object.create(null);
  const safeSchema = schema && typeof schema === "object" && !Array.isArray(schema) ? schema : {};
  const safeOptions = options && typeof options === "object" && !Array.isArray(options) ? options : {};
  const optionBag = safeOptions as Record<string, unknown>;
  const keys = Object.keys(optionBag);
  for (const [name, spec] of Object.entries(safeSchema as Record<string, unknown>)) {
    if (!spec || typeof spec !== "object" || Array.isArray(spec)) continue;
    const key = keys.find(k => k.toLowerCase() === name.toLowerCase());
    const raw = key === undefined ? (spec as { default?: unknown }).default : optionBag[key];
    if (raw === undefined) {
      if ((spec as { required?: boolean }).required) throw new Error(`Missing parameter: ${name}`);
      continue;
    }
    const text = String(raw).trim();
    if ((spec as { type?: string }).type === "number") {
      const n = Number(text);
      const min = (spec as { min?: number }).min;
      const max = (spec as { max?: number }).max;
      if (!text || !Number.isFinite(n)) throw new Error(`Invalid number for ${name}: ${text}`);
      if (min !== undefined) {
        if (!Number.isFinite(min) || n < min) throw new Error(`Invalid number for ${name}: ${text}`);
      }
      if (max !== undefined) {
        if (!Number.isFinite(max) || n > max) throw new Error(`Invalid number for ${name}: ${text}`);
      }
      if (min !== undefined && max !== undefined && min > max) throw new Error(`Invalid number for ${name}: ${text}`);
      values[name] = n;
    } else if ((spec as { type?: string }).type === "boolean") {
      if (!/^(true|false|yes|no|0|1)$/i.test(text)) throw new Error(`Invalid boolean for ${name}: ${text}`);
      values[name] = /^(true|yes|1)$/i.test(text);
    } else {
      const choices = (spec as { choices?: readonly string[] }).choices;
      if (Array.isArray(choices) && !choices.includes(text)) throw new Error(`Invalid choice for ${name}: ${text}`);
      values[name] = text;
    }
  }
  return values;
}