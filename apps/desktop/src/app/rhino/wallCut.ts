import { boxWallCutCandidate } from "../../core/geometry/boxWallCutCandidate";
import { toPt, type Pt } from "../../core/geometry/math";
import { wallPair, presentWallHole, type WallHost } from "./wallHole";
import type { ExactScope, previewSlot } from "./exactRequest";

// Conservative broad phase: include everything touching the swept envelope,
// even locked/hidden/unsupported meshes. Never infer a target by filtering to
// editable objects first. Off-axis, malformed or ambiguous scenes fail closed.
function envelope(s: ExactScope) {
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
  const spans:{wall:ExactScope["meshes"][number];low:number;high:number}[] = [];
  for (const wall of s.meshes) {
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

export function prepareWallCut(slot: ReturnType<typeof previewSlot>, read:()=>ExactScope,
    host:WallHost, log:(kind:"error"|"result",message:string)=>void) {
  if (host.busy() || slot.occupied()) return;
  const initial = read(), start = envelope(initial);
  if (!start) return;
  const { session,revision,selection,curveSelection,meshes,curves,layers,locked,hidden,deleted,lockedCurves,hiddenCurves } = initial;
  const { wall,profile,axis } = start;
  const current = () => {
    const s = read();
    if (host.busy() || s.session !== session || s.revision !== revision || s.meshes !== meshes ||
      s.curves !== curves || s.selection !== selection || s.curveSelection !== curveSelection ||
      s.layers !== layers || s.locked !== locked || s.hidden !== hidden || s.deleted !== deleted ||
      s.lockedCurves !== lockedCurves || s.hiddenCurves !== hiddenCurves) return false;
    const live = wallPair(s,wall.id);
    return live?.wall === wall && live.profile === profile;
  };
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
