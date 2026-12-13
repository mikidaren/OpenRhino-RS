// https://docs.mcneel.com/rhino/9/help/en-us/commands/extrudecrv.htm
// A bare distance is relative to the live preview. TOMO's explicit Height=
// option is a signed world-Z offset and deliberately bypasses this conversion.
export function extrusionOffset(baseZ: number, cursorZ: number, distance?: number): number {
  const delta = cursorZ - baseZ;
  if (distance === undefined) return Math.abs(delta) > 1e-12 ? delta : 0;
  // With no visible preview, use +Z (including keyboard-only commands).
  return delta < -1e-12 ? -distance : distance;
}
