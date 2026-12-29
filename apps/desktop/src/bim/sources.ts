// Avoid ambiguous GlobalIds before native append allocates opaque copy IDs.
// Only the first argument of a STEP entity can be an IfcRoot.GlobalId.
const root =
  /'(?:[^']|'')*'|\/\*[\s\S]*?\*\/|(#\d+\s*=\s*IFC\w+\s*\(\s*')([0-3][\w$]{21})'/gi;
const alphabet =
  "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
export function ids(text: string) {
  return new Set(Array.from(text.matchAll(root), (m) => m[2]).filter(Boolean));
}
export function distinct(text: string, used: ReadonlySet<string>) {
  const next = new Map<string, string>(),
    local = ids(text);
  return text.replace(root, (token, prefix: string, key: string) => {
    if (!prefix || !used.has(key)) return token;
    if (!next.has(key)) {
      let value = "";
      do {
        const bytes = crypto.getRandomValues(new Uint8Array(22));
        value = Array.from(bytes, (b, i) => alphabet[b & (i ? 63 : 3)]).join(
          "",
        );
      } while (used.has(value) || local.has(value));
      next.set(key, value);
      local.add(value);
    }
    return prefix + next.get(key) + "'";
  });
}
export type SourceLint = {
  status: string;
  count: number;
  issues: { row?: number; code: string; message: string }[];
};
