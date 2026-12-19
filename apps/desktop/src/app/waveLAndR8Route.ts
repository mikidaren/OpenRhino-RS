const engineCommands = new Set([
  "ShrinkWrap", "ClippingSections", "ClippingDrawings", "UpdateClippingDrawings",
  "ExtractClippingSections", "ExtractClippingSlices", "SaveClippingSectionCPlanes", "AutoCPlane",
]);
const lightweightCommands = new Set([
  "PointsOn", "PointsOff", "ClippingPlane", "Turntable", "SetMaterial", "SlicePlane",
  "ClearClippingSections", "SaveClippingSectionViews", "ViewClippingSections", "SelClippingPlane",
]);
/** A miss must not suspend or start either request. A matched but stale route is consumed without dispatching. */
export function prepareWaveLAndR8Route<C, E>(name: string, current: () => boolean,
  loadCommands: () => Promise<C>, loadEngine: () => Promise<E>) {
  const needsEngine = engineCommands.has(name);
  if (!needsEngine && !lightweightCommands.has(name)) return;
  return (async () => {
    if (!current()) return null;
    const [commands, engine] = await Promise.all([loadCommands(), needsEngine ? loadEngine() : undefined]);
    return current() ? {commands, engine} : null;
  })();
}
