import { useMemo } from "react";
import type { LayerState } from "./types";
import { sampleTrayObjectBrush, trayEditableMeshes, type TrayMaterialScope, type TrayObjectBrush } from "./sketchUpMaterial";

type View = Readonly<{ selectedMaterial: (TrayObjectBrush & { meshId: string }) | null; canApply: boolean }>;
const EMPTY_VIEW: View = Object.freeze({ selectedMaterial: null, canApply: false });
export const NO_SKETCHUP_MATERIAL_IDS: readonly string[] = Object.freeze([]);

interface MaterialViewInput {
  visible: boolean;
  ids: readonly string[];
  zh: boolean;
  // Only ordinary scenes use the render cache. The complex owners include
  // Maps that can mutate without a new reference, so those validate live.
  ordinaryOwners: boolean;
  session: object;
  revision: number;
  scene: TrayMaterialScope["scene"];
  arch: TrayMaterialScope["arch"];
  // Native layer state is a dependency identity. readScope performs the
  // separately typed conversion to boolean authorization masks.
  layers: readonly LayerState[];
  hidden: readonly string[];
  locked: readonly string[];
  deleted: readonly string[];
  readScope: () => TrayMaterialScope;
}

function describeSelection(scope: TrayMaterialScope, ids: readonly string[], zh: boolean): View {
  const rows = trayEditableMeshes(scope, ids);
  if (!rows.length) return EMPTY_VIEW;
  // The single row already passed scene-wide uniqueness and every mask.
  // Use the same PBR resolver without querying the entire scene a second time.
  const meshId = rows.length === 1 ? rows[0].id : null;
  const brush = meshId ? sampleTrayObjectBrush({ ...scope, scene: rows }, meshId, zh) : null;
  return { selectedMaterial: brush && meshId ? { ...brush, meshId } : null, canApply: true };
}

/** Render-only hint. Applying, editing or sampling must reauthorize on the live document. */
export function useSketchUpMaterialView({
  visible, ids, zh, ordinaryOwners, session, revision, scene, arch, layers,
  hidden, locked, deleted, readScope,
}: MaterialViewInput): View {
  // Only the expanded, visible Materials body consumes the display snapshot.
  // Never warm it on a hidden selection change. Reopening validates current state.
  const ordinaryView = useMemo(
    () => visible && ordinaryOwners && ids.length ? describeSelection(readScope(), ids, zh) : EMPTY_VIEW,
    [visible, ordinaryOwners, ids, zh, session, revision, scene, arch, layers, hidden, locked, deleted, readScope],
  );
  if (!visible || !ids.length) return EMPTY_VIEW;
  return ordinaryOwners ? ordinaryView : describeSelection(readScope(), ids, zh);
}
