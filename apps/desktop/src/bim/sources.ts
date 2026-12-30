const root =
  /'(?:[^']|'')*'|\/\*[\s\S]*?\*\/|(#\d+\s*=\s*IFC\w+\s*\(\s*')([0-3][\w$]{21})'/gi;
const alphabet =
  "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

function safeText(text: unknown) {
  return typeof text === "string" ? text : text == null ? "" : String(text);
}

function safeSet(used: unknown) {
  if (used instanceof Set) return used;
  if (Array.isArray(used)) return new Set(used);
  if (used && typeof used === "object") {
    try {
      return new Set(Object.values(used as Record<string, unknown>));
    } catch {
      return new Set();
    }
  }
  return new Set();
}

function randomValues(n: number) {
  const out = new Uint8Array(n);
  const cryptoObj =
    typeof globalThis !== "undefined" ? (globalThis as { crypto?: { getRandomValues?: (a: Uint8Array) => void } }).crypto : undefined;
  if (cryptoObj?.getRandomValues) {
    cryptoObj.getRandomValues(out);
    return out;
  }
  for (let i = 0; i < n; i++) out[i] = Math.floor(Math.random() * 256);
  return out;
}

export function ids(text: unknown) {
  const t = safeText(text);
  const result = new Set<string>();
  try {
    for (const m of t.matchAll(root)) if (m?.[2]) result.add(String(m[2]));
  } catch {
    /* ignore */
  }
  return result;
}

export function distinct(text: unknown, used: unknown) {
  const t = safeText(text);
  const usedSet = safeSet(used);
  const next = new Map<string, string>();
  const local = ids(t);
  try {
    return t.replace(root, (token: string, prefix: string, key: string) => {
      if (!prefix || !usedSet.has(key)) return token;
      if (!next.has(key)) {
        let value = "";
        do {
          const bytes = randomValues(22);
          value = Array.from(bytes, (b, i) => alphabet[b & (i ? 63 : 3)]).join(
            "",
          );
        } while (usedSet.has(value) || local.has(value));
        next.set(key, value);
        local.add(value);
      }
      return (prefix ?? "") + (next.get(key) ?? key) + "'";
    });
  } catch {
    return t;
  }
}

export type SourceLint = {
  status: string;
  count: number;
  issues: { row?: number; code: string; message: string }[];
};
