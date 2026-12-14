import { boxWallOpening } from "../../core/geometry/boxWallOpening";
import type { TriMeshData } from "../../types/blueprint";
import type { ExactScope, previewSlot } from "./exactRequest";

export type WallHost = {
  busy: () => boolean;
  zh: boolean;
  commit: (patch:{sceneMeshes:TriMeshData[]; selectedMeshIds:string[]; selectedCurveIds:string[]}) => void;
};

export function wallPair(s: ExactScope, sweptId?:string) {
  const id = sweptId ?? s.selection[0], [curveId] = s.curveSelection;
  if (s.registry || s.busy || s.mixed || s.extras || s.face || !id || !curveId || id === curveId ||
      s.selection.length !== (sweptId === undefined ? 1 : 0) || s.curveSelection.length !== 1 ||
      s.locked.includes(id) || s.hidden.includes(id) || s.deleted.includes(id) ||
      s.lockedCurves.includes(curveId) || s.hiddenCurves.includes(curveId)) return null;

  const walls = s.meshes.filter(m => m.id === id || m.id === curveId);
  const profiles = s.curves.filter(c => c.id === curveId || c.id === id);
  if (walls.length !== 1 || walls[0].id !== id || profiles.length !== 1 || profiles[0].id !== curveId) return null;
  const [wall] = walls, [profile] = profiles;
  // OnFace authors on the active layer, not necessarily the wall's. Check
  // both owners at preflight and Confirm; never move either to make it fit.
  for (const name of new Set([wall.layer, profile.layer])) {
    const owners = s.layers.filter(l => l.name === name);
    if (!name || owners.length !== 1 || owners[0].layerLocked || owners[0].layerHidden) return null;
  }
  return {wall, profile};
}

// Share only the single-use panel ticket. This ordinary mesh edit neither
// stages an exact registry nor acquires a worker or a kernel handle.
export function previewWallHole(slot: ReturnType<typeof previewSlot>, read: () => ExactScope,
    host: WallHost, log: (kind:"error"|"result", message:string) => void) {
  const initial = read();
  const {session, revision, meshes, curves, selection, curveSelection, layers} = initial;
  const start = !host.busy() && wallPair(initial);
  const replacement = start && boxWallOpening(start.wall, start.profile);
  if (!start || !replacement) return log("error", host.zh
    ? "MakeHole：普通场景中，请预选轴对齐薄墙和墙面内不贴边的闭合矩形。两者及所在图层均须可见、未锁定。"
    : "MakeHole: preselect one axis-aligned box wall and a closed rectangle inside its face in an ordinary scene. Both objects and their layers must be visible and unlocked.");

  const current = () => {
    const s = read();
    if (host.busy() || session !== s.session || revision !== s.revision ||
        selection !== s.selection || curveSelection !== s.curveSelection ||
        meshes !== s.meshes || curves !== s.curves || layers !== s.layers) return false;
    const live = wallPair(s);
    return live?.wall === start.wall && live.profile === start.profile;
  };
  const patch = {sceneMeshes:meshes.map(m => m === start.wall ? replacement : m),
    selectedMeshIds:[replacement.id], selectedCurveIds:[]};
  const request = slot.start(current, () => {}, "preview", "MakeHole");
  presentWallHole(request,host,log,patch);
}

export function presentWallHole(request: ReturnType<ReturnType<typeof previewSlot>["start"]>, host:WallHost,
    log:(kind:"error"|"result", message:string)=>void, patch:Parameters<WallHost["commit"]>[0]) {
  request.ready({
    message:host.zh ? "MakeHole · 网格矩形贯通窗，保留轮廓" : "MakeHole · rectangular mesh through-opening, keep outline",
    patch,
    confirm() {
      if (!request.live() || !request.dismiss()) return;
      host.commit(patch);
      log("result", host.zh ? "MakeHole：已贯通，保留原轮廓。" : "MakeHole: wall cut through. Outline kept.");
    },
  });
}
