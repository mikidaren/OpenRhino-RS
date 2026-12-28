/** The editable configuration on these literal sources is also their only output. */
export function blueprintLiteralEditor(kind: string) {
  switch (kind) {
    case "input.float_literal": return { pin: "value", type: "Float", height: 32 } as const;
    case "input.int_literal": return { pin: "value", type: "Int", height: 32 } as const;
    case "input.float_list": return { pin: "values", type: "FloatList", height: 88 } as const;
  }
}

const decimal = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;

/** Editing and leaving a field untouched must preserve the exact Number. */
export function formatBlueprintLiteralNumber(value: number): string {
  return Object.is(value, -0) ? "-0" : String(value);
}

export function parseBlueprintLiteralNumber(text: string, integer = false): number | null {
  const normalized = text.trim().replace(/\u2212/g, "-");
  if (!decimal.test(normalized)) return null;
  const value = Number(normalized);
  return (integer ? Number.isSafeInteger(value) : Number.isFinite(value)) ? value : null;
}

/** One flat, ordered numeric branch. Delimiters do not create list items. */
export function parseBlueprintFloatList(text: string): number[] | null {
  const trimmed = text.trim();
  const body = trimmed.startsWith("[") && trimmed.endsWith("]") ? trimmed.slice(1, -1) : trimmed;
  const values: number[] = [];
  for (const item of body.split(/[\s,;]+/)) {
    if (!item) continue;
    const value = parseBlueprintLiteralNumber(item);
    if (value === null) return null;
    values.push(value);
  }
  return values;
}
