/** Content is still validated by the project codec. A reserved name must never
 * fall back to the geometry importer on a decode error. Keep this module light
 * so the viewport does not eagerly load projectIO. */

const RESERVED_WINDOWS_NAMES = new Set([
  "CON", "PRN", "AUX", "NUL",
  "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
  "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
]);

function hasValidBaseName(name: string): boolean {
  const trimmed = name.trim();
  if (!trimmed) return false;
  if (/[<>:"/\\|?*]/.test(name)) return false;
  if (/[.\s]$/.test(name)) return false;
  const base = trimmed.split(/[\\/]/).pop() ?? trimmed;
  const stem = (base.split(".")[0] ?? "").toUpperCase();
  if (RESERVED_WINDOWS_NAMES.has(stem)) return false;
  return true;
}

export function isTomo3DProjectFileName(name: string): boolean {
  if (typeof name !== "string" || !hasValidBaseName(name)) return false;
  return /(?:\.(?:tomo(?:3d)?|orbp)|\.(?:tomo3d|openrhino|blueprint)\.json)$/i.test(name.trim());
}

export function probesProjectFile(name: string): boolean {
  if (typeof name !== "string" || !hasValidBaseName(name)) return false;
  return /\.(?:json|tomo|tomo3d|orbp)$/i.test(name.trim());
}