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
  const keys = Object.keys(options);
  for (const [name, spec] of Object.entries(schema)) {
    const key = keys.find(k => k.toLowerCase() === name.toLowerCase());
    const raw = key === undefined ? spec.default : options[key];
    if (raw === undefined) {
      if (spec.required) throw new Error(`Missing parameter: ${name}`);
      continue;
    }
    const text = String(raw).trim();
    if (spec.type === "number") {
      const n = Number(text);
      if (!text || !Number.isFinite(n) || (spec.min !== undefined && n < spec.min)
        || (spec.max !== undefined && n > spec.max)) throw new Error(`Invalid number for ${name}: ${text}`);
      values[name] = n;
    } else if (spec.type === "boolean") {
      if (!/^(true|false|yes|no|0|1)$/i.test(text)) throw new Error(`Invalid boolean for ${name}: ${text}`);
      values[name] = /^(true|yes|1)$/i.test(text);
    } else {
      if (spec.choices && !spec.choices.includes(text)) throw new Error(`Invalid choice for ${name}: ${text}`);
      values[name] = text;
    }
  }
  return values;
}
