import { boxWallCutCandidate } from "../../core/geometry/boxWallCutCandidate";
import { toPt, type Pt } from "../../core/geometry/math";
import { verticalWallOpening } from "../../core/geometry/verticalWallOpening";
import type { TriMeshData } from "../../types/blueprint";
import type { ExactScope, previewSlot } from "./useWallPreview";

export type WallScope = Pick<ExactScope, "session" | "revision" | "registry" | "busy" |
  "mixed" | "extras" | "face" | "meshes" | "curves" | "layers" | "selection" |
  "curveSelection" | "locked" | "hidden" | "deleted" | "lockedCurves" | "hiddenCurves"> & {
  marker: number;
  previewMeshes: readonly TriMeshData[];
  isStandalone: (id: string) => boolean;
};
export const EMPTY_WALL_OBSTACLES: readonly TriMeshData[] = [];

export type WallHost = {
  read: () => WallScope;
  busy: () => boolean;
  zh: boolean;
  commit: (patch:{sceneMeshes:TriMeshData[]; selectedMeshIds:string[]; selectedCurveIds:string[]}) => void;
};

function wallPair(s: WallScope, sweptId?:string) {
  const id = sweptId ?? s.selection[0], [curveId] = s.curveSelection;
  if (s.registry || s.busy || s.mixed || s.extras || s.face || !id || !curveId || id === curveId ||
      s.selection.length !== (sweptId === undefined ? 1 : 0) || s.curveSelection.length !== 1 ||
      !s.isStandalone(id) || !s.isStandalone(curveId) ||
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
function sameWallLease(a: WallScope, b: WallScope) {
  return a.session === b.session && a.revision === b.revision && a.marker === b.marker &&
    a.meshes === b.meshes && a.curves === b.curves && a.previewMeshes === b.previewMeshes &&
    a.selection === b.selection && a.curveSelection === b.curveSelection && a.layers === b.layers &&
    a.locked === b.locked && a.hidden === b.hidden && a.deleted === b.deleted &&
    a.lockedCurves === b.lockedCurves && a.hiddenCurves === b.hiddenCurves;
}

/** Command and gumball share one authority check; target discovery remains distinct. */
function wallLeaseCurrent(host:WallHost, initial:WallScope, start:NonNullable<ReturnType<typeof wallPair>>, sweptId?:string) {
  return () => {
    const s=host.read();
    if (host.busy() || !sameWallLease(initial,s)) return false;
    const live=wallPair(s,sweptId);
    return live?.wall===start.wall && live.profile===start.profile;
  };
}

export function previewWallHole(slot: ReturnType<typeof previewSlot>,
    host: WallHost, log: (kind:"error"|"result", message:string) => void) {
  const initial = host.read();
  const {meshes} = initial;
  const start = !host.busy() && wallPair(initial);
  const replacement = start && verticalWallOpening(start.wall, start.profile);
  if (!start || !replacement) return log("error", host.zh
    ? "MakeHole：普通场景中，请预选一面竖直长方体薄墙和墙面内不贴边的闭合矩形。两者及所在图层均须可见、未锁定。"
    : "MakeHole: preselect one vertical box wall and a closed rectangle inside its face in an ordinary scene. Both objects and their layers must be visible and unlocked.");

  const current = wallLeaseCurrent(host,initial,start);
  const patch = {sceneMeshes:meshes.map(m => m === start.wall ? replacement : m),
    selectedMeshIds:[replacement.id], selectedCurveIds:[]};
  const request = slot.start(current, () => {}, "preview", "MakeHole");
  presentWallHole(request,host,log,patch);
}

function presentWallHole(request: ReturnType<ReturnType<typeof previewSlot>["start"]>, host:WallHost,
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

// Conservative broad phase: include everything touching the swept envelope,
// even locked/hidden/unsupported meshes. Never infer a target by filtering to
// editable objects first. Off-axis, malformed or ambiguous scenes fail closed.
function envelope(s: WallScope) {
  if (s.selection.length || s.curveSelection.length !== 1 || s.busy || s.mixed || s.extras || s.registry) return;
  const curve = s.curves.find(c => c.id === s.curveSelection[0]);
  if (!curve?.closed || curve.points.length < 4 || curve.points.length > 5) return;
  const pts = curve.points.map(toPt);
  if (!pts.every(p => p.every(Number.isFinite))) return;
  const axis = pts.every(p=>p[0]===pts[0][0]) ? 0 : 1;
  const side = pts[0][axis];
  if (!pts.every(p => p[axis] === side)) return;
  const lo = pts[0].map((_,i)=>Math.min(...pts.map(p=>p[i])));
  const hi = pts[0].map((_,i)=>Math.max(...pts.map(p=>p[i])));
  const spans:{wall:WallScope["meshes"][number];low:number;high:number}[] = [];
  for (const wall of [...s.meshes, ...s.previewMeshes]) {
    const min = [Infinity,Infinity,Infinity], max = [-Infinity,-Infinity,-Infinity];
    if (!wall.positions.length) return;
    for (const p of wall.positions) {
      for (let k=0;k<3;k++) {
        if (!Number.isFinite(p[k])) return;
        min[k] = Math.min(min[k],p[k]); max[k] = Math.max(max[k],p[k]);
      }
    }
    if (min.some((low,k)=>k!==axis && (low>hi[k] || max[k]<lo[k]))) continue;
    spans.push({wall,low:min[axis]-side,high:max[axis]-side});
  }
  const touching = spans.filter(m => m.low<=0 && m.high>=0);
  if (touching.length !== 1) return;
  const start = wallPair(s,touching[0].wall.id);
  if (!start) return;
  // A through-opening is independent of overshoot. Certify the preview at
  // the signed back face, using the same vertex-minus-side arithmetic as
  // the release gate (a valid box has one bound exactly zero).
  const {low,high} = touching[0];
  const depth = low === 0 ? high : low;
  const solve = (d:number) => {
    const displacement:Pt = [0,0,0];
    displacement[axis] = d;
    return boxWallCutCandidate({action:"cut",displacement,outline:start.profile,
      outlineEditable:true,targets:[{wall:start.wall,editable:true}]});
  };
  const preview = solve(depth);
  if (!preview) return;
  const clear = (d:number) => !spans.some(m => m.wall!==start.wall &&
    m.low<=Math.max(0,d) && m.high>=Math.min(0,d));
  return { ...start, axis, clear, depth, preview, solve } as const;
}

export function prepareWallCut(slot: ReturnType<typeof previewSlot>,
    host:WallHost, log:(kind:"error"|"result",message:string)=>void) {
  if (host.busy() || slot.occupied()) return;
  const initial = host.read(), start = envelope(initial);
  if (!start) return;
  const {meshes} = initial;
  const { wall,profile,axis } = start;
  const current = wallLeaseCurrent(host,initial,start,wall.id);
  return {axis, id:profile.id!, current,
    // Positive means inward on either wall face; leave the actual release
    // gate in signed world coordinates, with its original exact threshold.
    thickness: Math.abs(start.depth),
    inwardDistance: (delta: number) => delta * Math.sign(start.depth),
    begin() {
    if (!current() || slot.occupied()) return;
    const request = slot.start(current,()=>{},"drag","MakeHole");
    let ready = false;
    const clear = (d:number) => request.live() && Number.isFinite(d) && start.clear(d);
    return {
      cancel:request.dismiss,
      sample(d:number) {
        const through = clear(d) && (start.depth > 0 ? d >= start.depth : d <= start.depth);
        if (ready !== through) {
          ready = through;
          request.drag(ready ? meshes.map(m=>m===wall ? start.preview : m) : undefined);
        }
        return ready;
      },
      release(d:number) {
        // Never reuse a last-good hover after a short, reversed or blocked release.
        const replacement = clear(d) && start.solve(d);
        if (!replacement) {
          if (request.dismiss()) log("error",host.zh ? "切割：请向内拖穿一面墙，不能碰到其他实体。"
            : "Cut: drag through exactly one wall, without touching another solid.");
          return;
        }
        presentWallHole(request,host,log,{sceneMeshes:meshes.map(m=>m===wall ? replacement : m),
          selectedMeshIds:[],selectedCurveIds:[profile.id!]});
      },
    };
  }};
}
export type WallCut = NonNullable<ReturnType<typeof prepareWallCut>>;
