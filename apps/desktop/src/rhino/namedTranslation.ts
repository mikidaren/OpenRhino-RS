import { parseModelLength } from "../core/measurement";

/** Move/Copy use metres in scripts, independently of display settings.
 * Undefined means no named argument; null means stop, never
 * replace malformed or ambiguous named input with the catalog's 10 m. */
export function namedTranslation(raw: string): [number,number,number] | null | undefined {
  if (typeof raw !== "string" || !raw.includes("=")) return undefined;
  const match = /^\s*(?:Delta|Offset|Vector|Step)\s*=\s*([^=]+)$/i.exec(raw);
  if (!match) return null;
  return readDelta(match[1]);
}

/** Copy requires an explicit complete vector outside the two-point tool. */
export function explicitCopyTranslation(raw:string): [number,number,number] | null {
  if (typeof raw !== "string") return null;
  return raw.includes("=") ? namedTranslation(raw) ?? null : readDelta(raw);
}

export function copyTranslationUsage(zh:boolean) {
  return zh ? "Copy：请输入完整的 XYZ 位移（如 Copy Delta=2,0,0），或单独运行 Copy 选两点。未修改模型。"
    : "Copy: enter a complete XYZ delta (e.g. Copy Delta=2,0,0), or run Copy on its own to pick two points. No geometry changed.";
}

function readDelta(raw:string): [number,number,number] | null {
  const parts = raw.trim().split(",");
  if (parts.length !== 3) return null;
  const [x,y,z] = parts.map(part => parseModelLength(part,"m"));
  return x == null || y == null || z == null ? null : [x,y,z];
}

/** Explicit Move supports a signed world-X distance or a complete XYZ vector. */
export function explicitMoveTranslation(raw: string): [number, number, number] | null {
  if (typeof raw !== "string") return null;
  if (raw.includes("=")) return namedTranslation(raw) ?? null;
  const positional = raw.trim().replace(/^\(([^()]*)\)$/, "$1");
  if (positional.includes(",")) return readDelta(positional);
  const distance = parseModelLength(positional, "m");
  return distance === null ? null : [distance, 0, 0];
}

export function moveTranslationUsage(zh: boolean) {
  return zh ? "Move：请输入距离或完整的 XYZ 位移（如 Move Delta=2,0,0），或单独运行 Move 选两点。未修改模型。"
    : "Move: enter a distance or complete XYZ delta (e.g. Move Delta=2,0,0), or run Move on its own to pick two points. No geometry changed.";
}
