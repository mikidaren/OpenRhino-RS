// Native SetPt authoring tool (M2Tool) on KernelSessionV2.
// World set_pt and CPlane set_pt_in_frame via transform_batch, live native
// peek() previews, pre-/post-selection, clickable option pills, single-Undo commit.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import type { M2Command, M2Ghost, M2PickMode, M2Tool, M2ToolPorts } from "./m2ToolPortsV2";

type Point = { x: number; y: number; z: number };
type AlignTo = "world" | "cplane";
type Draft = {
  lease: ExactAuthoringLeaseV2;
  chart: KernelDisplayPlacementV2;
  units: MeasurementUnit;
  authorized?: () => boolean;
  selected: EditHit[];
  axes: [boolean, boolean, boolean];
  alignTo: AlignTo;
  target?: Point;
  mode?: InteractiveSessionState;
  sequence: number;
  preview?: { cmd: M2Command; ghost?: M2Ghost };
  committing: boolean;
};

export function isSetPtCommandV2(name: string): boolean {
  return name === "SetPt";
}

const YES = /^(yes|true|on|1)$/i;
const NO = /^(no|false|off|0)$/i;

function setAxis(s: Draft, axis: 0 | 1 | 2, value: boolean): boolean {
  const next: [boolean, boolean, boolean] = [...s.axes];
  next[axis] = value;
  s.axes = next;
  return true;
}

function setTargetComponent(s: Draft, index: 0 | 1 | 2, value: number): boolean {
  const base: Point = s.target ?? (s.alignTo === "cplane" ? s.chart.origin : { x: 0, y: 0, z: 0 });
  const next: Point = { ...base };
  if (index === 0) next.x = value;
  else if (index === 1) next.y = value;
  else next.z = value;
  s.target = next;
  return true;
}

/** Parse whitespace-separated Rhino SetPt command-line tokens in active units. */
export function applySetPtOptionTextV2(s: Draft, raw: string): boolean {
  const tokens = raw.trim().split(/\s+/).filter(Boolean);
  if (!tokens.length) return false;
  let handled = false;
  for (const token of tokens) {
    const t = token.replace(/^_+/, "");
    const low = t.toLowerCase();
    if (low === "world" || low === "aligntoworld" || low === "frame=world") {
      s.alignTo = "world";
      handled = true;
      continue;
    }
    if (low === "cplane" || low === "aligntocplane" || low === "frame=cplane") {
      s.alignTo = "cplane";
      handled = true;
      continue;
    }
    const kv = /^(set([xyz])|align(frame|to))\s*=\s*(.+)$/i.exec(t);
    if (kv) {
      const val = kv[4].trim();
      if (/^set[xyz]$/i.test(kv[1])) {
        const axis: 0 | 1 | 2 = kv[2].toLowerCase() === "x" ? 0 : kv[2].toLowerCase() === "y" ? 1 : 2;
        if (YES.test(val)) { setAxis(s, axis, true); handled = true; continue; }
        if (NO.test(val)) { setAxis(s, axis, false); handled = true; continue; }
        handled = false;
        continue;
      }
      const frame = val.toLowerCase();
      if (frame === "world") { s.alignTo = "world"; handled = true; continue; }
      if (frame === "cplane") { s.alignTo = "cplane"; handled = true; continue; }
      continue;
    }
    const axisToggle = /^(?:set)?([xyz])$/i.exec(low);
    if (axisToggle) {
      const axis: 0 | 1 | 2 = axisToggle[1] === "x" ? 0 : axisToggle[1] === "y" ? 1 : 2;
      setAxis(s, axis, true);
      handled = true;
      continue;
    }
    const triple = /^([^,\s]+)\s*,\s*([^,\s]+)\s*,\s*([^,\s]+)$/.exec(t);
    if (triple) {
      const x = parseModelLength(triple[1], s.units);
      const y = parseModelLength(triple[2], s.units);
      const z = parseModelLength(triple[3], s.units);
      if (x !== null && y !== null && z !== null) {
        s.target = { x, y, z };
        handled = true;
        continue;
      }
      continue;
    }
    const bare = parseModelLength(t, s.units);
    if (bare !== null) {
      const active: (0 | 1 | 2)[] = [];
      if (s.axes[0]) active.push(0);
      if (s.axes[1]) active.push(1);
      if (s.axes[2]) active.push(2);
      const index: 0 | 1 | 2 = active.length === 1 ? active[0]! : s.axes[2] ? 2 : active[0] ?? 2;
      setTargetComponent(s, index, bare);
      handled = true;
      continue;
    }
  }
  return handled;
}

function buildOptions(s: Draft): Record<string, string> {
  return {
    SetX: s.axes[0] ? "Yes" : "No",
    SetY: s.axes[1] ? "Yes" : "No",
    SetZ: s.axes[2] ? "Yes" : "No",
    AlignToWorld: s.alignTo === "world" ? "Yes" : "No",
    AlignToCPlane: s.alignTo === "cplane" ? "Yes" : "No",
    ...(s.target ? { X: formatMeasurement(s.target.x, 1, s.units), Y: formatMeasurement(s.target.y, 1, s.units), Z: formatMeasurement(s.target.z, 1, s.units) } : {}),
  };
}

function promptFor(s: Draft): string {
  if (!s.selected.length) return "SetPt: select object(s) to set point(s).";
  if (!s.axes.some(Boolean)) return "SetPt: enable at least one axis (SetX, SetY, or SetZ).";
  if (s.target) return `SetPt: ${s.selected.length} selected — adjust options or press Enter`;
  return "SetPt: enter a target point (x,y,z) or press Enter for the origin.";
}

function buildCommand(s: Draft, target: Point = s.target ?? (s.alignTo === "cplane" ? s.chart.origin : { x: 0, y: 0, z: 0 })): M2Command {
  const targets = s.selected.map((h) => ({ kind: "entity", id: h.id }));
  const transform: Record<string, unknown> = {
    kind: s.alignTo === "cplane" ? "set_pt_in_frame" : "set_pt",
    axes: [...s.axes],
    world_point: { x: target.x, y: target.y, z: target.z },
  };
  if (s.alignTo === "cplane") {
    transform.frame = {
      origin: s.chart.origin,
      x_axis: s.chart.x_axis,
      y_axis: s.chart.y_axis,
      normal: s.chart.normal,
    };
  }
  return { type: "transform_batch", targets, transform };
}

function acceptsHit(hit: EditHit): boolean {
  return hit.owns() && (hit.kind === "body" || hit.kind === "curve" || hit.kind === "point");
}

export function createExactSetPtToolV2(p: M2ToolPorts): M2Tool {
  let d: Draft | undefined;
  let queue: Promise<void> = Promise.resolve();

  const live = (s: Draft) => {
    const l = p.current();
    const mode = p.session();
    return d === s && !!l && l.documentId === s.lease.documentId && l.revision === s.lease.revision &&
      s.authorized?.() !== false && (s.mode ? mode === s.mode : !mode) && s.selected.every((h) => h.owns());
  };

  function cancel(announce = true): boolean {
    if (!d) return false;
    const s = d;
    d = undefined;
    s.sequence++;
    p.paint(undefined);
    if (s.mode && p.session() === s.mode) p.setSession(null);
    if (announce) p.report("info", "SetPt: cancelled. No geometry changed.");
    return true;
  }

  function syncMode(s: Draft) {
    const current = (): boolean => d === s && p.session() === mode;
    const mode: InteractiveSessionState = {
      commandName: "SetPt",
      stepIndex: s.selected.length,
      prompt: promptFor(s),
      options: buildOptions(s),
      pickedPoints: [],
      pickConstraint: { kind: "cplane" },
      canFinishWithEnter: s.selected.length > 0 && s.axes.some(Boolean),
      selectedTargetIds: s.selected.map((h) => h.id),
      exactDocumentCancel: () => { if (current()) cancel(false); },
      exactCurveConstruction: {
        point: (pt) => {
          if (!current() || s.committing) return;
          s.target = { x: pt[0], y: pt[1], z: pt[2] };
          refresh(s);
        },
        preview: () => null,
        text: (raw) => {
          if (!current() || s.committing) return;
          if (raw.trim()) {
            if (applySetPtOptionTextV2(s, raw)) refresh(s);
          } else {
            void commit(s);
          }
        },
        finish: () => { if (current()) void commit(s); },
      },
    };
    s.mode = mode;
    p.setSession(mode);
  }

  function queuePreview(s: Draft) {
    const seq = ++s.sequence;
    s.preview = undefined;
    if (!s.selected.length || !s.axes.some(Boolean) || !live(s)) {
      p.paint(undefined);
      return;
    }
    const cmd = buildCommand(s);
    const task = async () => {
      if (seq !== s.sequence || !live(s)) return;
      let ghost: M2Ghost | undefined;
      try {
        ghost = await p.peek(s.lease, cmd);
      } catch {
        ghost = undefined;
      }
      if (seq !== s.sequence || !live(s)) return;
      if (ghost && (ghost.lease.documentId !== s.lease.documentId || ghost.lease.revision !== s.lease.revision)) {
        ghost = undefined;
      }
      s.preview = { cmd, ghost };
      p.paint(ghost);
    };
    queue = queue.then(task, task);
  }

  function refresh(s: Draft) {
    syncMode(s);
    queuePreview(s);
  }

  async function commit(s: Draft): Promise<boolean> {
    if (s.committing || !live(s)) return false;
    if (!s.selected.length) {
      p.report("error", "SetPt: select at least one object first.");
      cancel(false);
      return true;
    }
    if (!s.axes.some(Boolean)) {
      p.report("error", "SetPt: enable at least one axis (SetX, SetY, or SetZ).");
      cancel(false);
      return true;
    }
    s.committing = true;
    // A fast Enter waits for any in-flight native peek on the leased scratch revision.
    await queue;
    if (!live(s)) return false;
    const cmd = s.preview?.cmd ?? buildCommand(s);
    const res = await p.execute(s.lease, cmd);
    if (d === s) {
      d = undefined;
      p.paint(undefined);
      if (s.mode && p.session() === s.mode) p.setSession(null);
    }
    if (res.kind === "published" || res.kind === "committed") {
      p.clear();
      p.report("result", "SetPt: exact result committed.");
    } else if (res.kind === "unchanged") {
      p.report("info", "SetPt: unchanged.");
    } else {
      p.report("error", `SetPt: ${res.message ?? res.code ?? res.kind}`);
    }
    return true;
  }

  return {
    start(name, raw, units, chart, authorized) {
      if (!isSetPtCommandV2(name)) return false;
      const lease = p.current();
      if (!lease) {
        p.report("error", "SetPt: no active exact document.");
        return true;
      }
      cancel(false);
      const draft: Draft = {
        lease,
        chart,
        units,
        authorized,
        selected: p.selected().filter(acceptsHit),
        axes: [false, false, true],
        alignTo: "world",
        sequence: 0,
        committing: false,
      };
      if (raw.trim()) applySetPtOptionTextV2(draft, raw);
      d = draft;
      refresh(draft);
      return true;
    },
    active: () => !!d,
    managesSelection: () => !!d,
    cancel,
    pick(hit) {
      if (!d || !acceptsHit(hit)) return false;
      if (!d.selected.some((h) => h.id === hit.id)) d.selected.push(hit);
      refresh(d);
      return true;
    },
    pickGroup(hits, mode: M2PickMode) {
      if (!d) return false;
      const valid = hits.filter(acceptsHit);
      if (mode === "replace") d.selected = valid;
      else if (mode === "add") {
        for (const h of valid) if (!d.selected.some((x) => x.id === h.id)) d.selected.push(h);
      } else if (mode === "remove") {
        const drop = new Set(valid.map((h) => h.id));
        d.selected = d.selected.filter((x) => !drop.has(x.id));
      } else {
        for (const h of valid) {
          const i = d.selected.findIndex((x) => x.id === h.id);
          if (i >= 0) d.selected.splice(i, 1);
          else d.selected.push(h);
        }
      }
      refresh(d);
      return true;
    },
    text(raw) {
      if (!d || d.committing) return false;
      if (!raw.trim()) return false;
      if (applySetPtOptionTextV2(d, raw)) {
        refresh(d);
        return true;
      }
      return false;
    },
    finish: () => (d ? commit(d) : false),
  };
}
