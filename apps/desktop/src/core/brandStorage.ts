/** A read fallback only, not a wholesale copy of untrusted localStorage.
 * Existing validators still own each setting; only new keys are written.
 * A saved empty string is a deliberate value, not a missing preference. */
export function readBrandPreference(storage: Pick<Storage, "getItem">, key: string): string | null {
  const value = storage.getItem(key);
  if (value !== null || !key.startsWith("tomo3d.")) return value;
  return storage.getItem("openrhino." + key.slice("tomo3d.".length));
}
