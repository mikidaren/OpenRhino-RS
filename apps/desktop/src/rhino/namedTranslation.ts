import { parseModelLength } from "../core/measurement";

/** Move/Copy use metres in scripts, independently of display settings.
 * Undefined delegates legacy positional syntax; null means stop, never
 * replace malformed or ambiguous named input with the catalog's 10 m. */
export function namedTranslation(raw: string): [number,number,number] | null | undefined {
  if (!raw.includes("=")) return undefined;
  const match = /^\s*(?:Delta|Offset|Vector|Step)\s*=\s*([^=]+)$/i.exec(raw);
  if (!match) return null;
  const parts = match[1].trim().split(",");
  if (parts.length !== 3) return null;
  const [x,y,z] = parts.map(part => parseModelLength(part,"m"));
  return x == null || y == null || z == null ? null : [x,y,z];
}
