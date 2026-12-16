import type { DisplayMode, RhinoOptionsState } from "../types/blueprint";

/** Analysis display modes and the Rhino profile keep their own backgrounds. */
export function sketchUpTrayBackground(
  options: RhinoOptionsState | undefined, profile:string, mode:DisplayMode,
): string | undefined {
  if (profile !== "sketchup" || (mode !== "rendered" && mode !== "shaded")) return;
  const color = options?.render?.sketchUpEnvironmentBackground;
  return typeof color === "string" && /^#[0-9a-f]{6}$/i.test(color) ? color : undefined;
}
