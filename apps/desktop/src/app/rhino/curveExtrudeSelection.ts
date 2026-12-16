// A single-profile manipulator must never silently extrude the first
// object in scene order. Check raw selection as well as eligible records.
export function singleExtrudeProfile<T extends { id?: string }>(
  curves: readonly string[], meshes: readonly string[], eligible: readonly T[],
): T | undefined {
  if (meshes.length || curves.length !== 1 || eligible.length !== 1) return;
  const record = eligible[0];
  return record?.id && record.id === curves[0] ? record : undefined;
}
