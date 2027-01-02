// Native SetPt authoring tool (M2Tool) on KernelSessionV2.
// World set_pt and CPlane set_pt_in_frame via transform_batch, live native
// peek() previews, pre-/post-selection, clickable option pills, single-Undo commit.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import type { M2Command, M2PickMode, M2SetPtPreviewV2, M2Tool, M2ToolPorts } from "./m2ToolPortsV2";
import { createSplitResultPreviewV2 } from "./splitResultPreviewV2";

type Point = { x: number; y: number; z: number };
type AlignTo = "world" | "cplane";
export type SetPtOptionsV2 = {
  chart: KernelDisplayPlacementV2;
  units: MeasurementUnit;
  axes: [boolean, boolean, boolean];
  alignTo: AlignTo;
  target?: Point;
};
type SetPtSettings = Pick<SetPtOptionsV2,"axes"|"alignTo">;
export function createSetPtMemoryV2() {
  let last: SetPtSettings = {axes:[false,false,true],alignTo:"world"};
  return {
    read: (): SetPtSettings => ({axes:[...last.axes],alignTo:last.alignTo}),
    accept: (value: SetPtSettings) => {last={axes:[...value.axes],alignTo:value.alignTo};},
  };
}
// Both object and F10 editions share command defaults, not geometry or a picked target.
export const sharedSetPtMemoryV2 = createSetPtMemoryV2();
export type SetPtMemoryV2 = ReturnType<typeof createSetPtMemoryV2>;

type Draft = SetPtOptionsV2 & {
  hover?: Point;
  lease: ExactAuthoringLeaseV2;
  authorized?: () => boolean;
  selected: EditHit[];
  mode?: InteractiveSessionState;
  selecting: boolean;
  committing: boolean;
};

export function isSetPtCommandV2(name: string): boolean {
  return name === "SetPt";
}

const YES = /^(yes|true|on|1)$/i;
const NO = /^(no|false|off|0)$/i;

function setAxis(s: SetPtOptionsV2, axis: 0 | 1 | 2, value: boolean): boolean {
  const next: [boolean, boolean, boolean] = [...s.axes];
  next[axis] = value;
  s.axes = next;
  return true;
}

function setTargetComponent(s: SetPtOptionsV2, index: 0 | 1 | 2, value: number): boolean {
  if (s.alignTo === "cplane") {
    const { origin, x_axis, y_axis, normal } = s.chart;
    const axis = [x_axis, y_axis, normal][index];
    const base = s.target ?? origin;
    const previous = (base.x - origin.x) * axis.x + (base.y - origin.y) * axis.y + (base.z - origin.z) * axis.z;
    // Move the world target only along the selected local axis.
    const delta = value - previous;
    s.target = { x: base.x + axis.x * delta, y: base.y + axis.y * delta, z: base.z + axis.z * delta };
    return true;
  }
  const next: Point = { ...(s.target ?? { x: 0, y: 0, z: 0 }) };
  if (index === 0) next.x = value;
  else if (index === 1) next.y = value;
  else next.z = value;
  s.target = next;
  return true;
}

/** Parse whitespace-separated Rhino SetPt command-line tokens in active units. */
export function applySetPtOptionTextV2(s: SetPtOptionsV2, raw: string): boolean {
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
    const alignPill = /^alignto(world|cplane)=(yes|no)$/.exec(low);
    if (alignPill) {
      s.alignTo = (alignPill[1] === "world") === (alignPill[2] === "yes") ? "world" : "cplane";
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
      setAxis(s, axis, low.length === 1 ? !s.axes[axis] : true);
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

export function setPtOptionPillsV2(s: SetPtOptionsV2): Record<string, string> {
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
  if (s.selecting) return s.selected.length ? 'SetPt: '+s.selected.length+' selected — Enter to finish selecting.'
    : "SetPt: select object(s) to set point(s).";
  if (!s.axes.some(Boolean)) return "SetPt: enable at least one axis (SetX, SetY, or SetZ).";
  if (s.target) return `SetPt: ${s.selected.length} selected — adjust options or press Enter`;
  return "SetPt: pick or enter a target point, or press Enter to accept the preview.";
}

function buildCommand(s: Draft, target: Point = s.target ?? s.hover ?? (s.alignTo === "cplane" ? s.chart.origin : { x: 0, y: 0, z: 0 })): M2Command {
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

export function createExactSetPtToolV2(p: M2ToolPorts, memory = sharedSetPtMemoryV2): M2Tool {
  let d: Draft | undefined;
  let read: {draft:Draft;command:M2Command;abort:AbortController}|undefined;
  let receipt: {draft:Draft;command:M2Command;result:M2SetPtPreviewV2}|undefined;
  const sameCommand=(a:M2Command,b:M2Command)=>a===b||JSON.stringify(a)===JSON.stringify(b);
  const preview = createSplitResultPreviewV2({
    observeFrame: true,
    paint: p.paint,
    async peek(lease, command) {
      const draft=d;
      if(!draft||!live(draft))return;
      const abort=new AbortController(),work=read={draft,command,abort};
      receipt=undefined;
      try{
        let result:M2SetPtPreviewV2;
        if(p.peekSetPt)result=await p.peekSetPt(lease,command,abort.signal);
        else{
          const ghost=await p.peek(lease,command);
          result=ghost?{kind:"projection",ghost}:{kind:"rejected"};
        }
        if(abort.signal.aborted||!live(draft))return;
        if(result.kind==="projection"&&(result.ghost.lease.documentId!==lease.documentId||result.ghost.lease.revision!==lease.revision))
          result={kind:"rejected"};
        receipt={draft,command,result};
        return result.kind==="projection"?result.ghost:undefined;
      }finally{if(read===work)read=undefined;}
    },
  });

  const live = (s: Draft) => {
    const l = p.current();
    const mode = p.session();
    return d === s && !!l && l.documentId === s.lease.documentId && l.revision === s.lease.revision &&
      s.authorized?.() !== false && (s.mode ? mode === s.mode : !mode) && s.selected.every((h) => h.owns());
  };

  function clearPreview(){
    read?.abort.abort();receipt=undefined;preview.clear();
  }
  function stagePreview(s:Draft,confirm=false,retain=false,command=buildCommand(s)){
    if(read?.draft===s&&!sameCommand(read.command,command))read.abort.abort();
    if(confirm)preview.confirm(s.lease,command,[],()=>live(s));
    else preview.show(s.lease,command,[],()=>live(s),retain);
  }

  function cancel(announce = true): boolean {
    if (!d) return false;
    const s = d;
    d = undefined;
    clearPreview();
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
      options: { ...setPtOptionPillsV2(s), ...(s.selecting ? { __selecting: "Yes" } : {}) },
      pickedPoints: [],
      pickConstraint: { kind: "cplane" },
      canFinishWithEnter: s.selected.length > 0 && (s.selecting || s.axes.some(Boolean)),
      selectedTargetIds: s.selected.map((h) => h.id),
      exactTransformPostSelect: s.selecting ? current : undefined,
      exactDocumentCancel: () => { if (current()) cancel(false); },
      exactCurveConstruction: {
        point: (pt) => {
          if (!current() || s.committing || s.selecting) return;
          s.target = { x: pt[0], y: pt[1], z: pt[2] };
          s.hover = undefined;
          syncMode(s);
          if (s.axes.some(Boolean) && live(s)) stagePreview(s,true);
          else clearPreview();
        },
        hover: ([x,y,z]) => {
          if (!current() || s.committing || s.selecting || s.target || !s.axes.some(Boolean) ||
              (s.hover?.x === x && s.hover.y === y && s.hover.z === z) || !live(s)) return;
          s.hover = {x,y,z};
          stagePreview(s,false,true);
        },
        hoverInvalid: () => {
          if (!current() || s.committing || !s.hover) return;
          s.hover = undefined;
          refreshPreview(s);
        },
        preview: () => null,
        text: (raw) => {
          if (!current() || s.committing) return;
          if (raw.trim()) update(s, raw);
          else void finish(s);
        },
        finish: () => { if (current()) void finish(s); },
      },
    };
    s.mode = mode;
    p.setSession(mode);
  }

  function refresh(s: Draft) {
    syncMode(s);
    refreshPreview(s);
  }

  function refreshPreview(s: Draft) {
    if (s.selected.length && (!s.selecting || s.target) && s.axes.some(Boolean) && live(s)) {
      stagePreview(s);
    } else clearPreview();
  }

  function update(s: Draft, raw: string): boolean {
    const previous = s.target;
    if (!raw.trim() || !applySetPtOptionTextV2(s, raw)) return false;
    if (s.target !== previous) {
      s.hover = undefined;
      if (s.selected.length) s.selecting = false;
    }
    refresh(s);
    return true;
  }

  function finish(s: Draft): boolean | Promise<boolean> {
    if (s.selecting && s.selected.length && live(s)) {
      s.selecting = false;
      refresh(s);
      return true;
    }
    return commit(s);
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
    const cmd = buildCommand(s);
    stagePreview(s,true,false,cmd);
    await preview.settled();
    if (!live(s)) return false;
    const review=receipt?.draft===s&&sameCommand(receipt.command,cmd)?receipt.result:undefined;
    if(review?.kind==="unchanged"){
      memory.accept(s);cancel(false);p.report("info","SetPt: unchanged.");return true;
    }
    if(review?.kind!=="projection"){
      s.committing=false;clearPreview();
      p.report("info",review?.message??"SetPt: no native preview. Geometry remains unchanged.");
      return true;
    }
    // Finish on the first real viewport opportunity; an offscreen result
    // must not force the user to pan back or press Enter again.
    const frame = preview.frame();
    if (frame?.status === "pending") await frame.done;
    if (frame?.status === "retired" || !live(s)) return false;
    const res = await p.execute(s.lease, cmd);
    if (res.kind === "published" || res.kind === "committed" || res.kind === "unchanged") memory.accept(s);
    if (d === s) {
      d = undefined;
      clearPreview();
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
      const selected = p.selected().filter(acceptsHit);
      const draft: Draft = {
        lease,
        chart,
        units,
        authorized,
        selected,
        ...memory.read(),
        selecting: selected.length === 0,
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
      if (d.committing) return true;
      if (!d.selected.some((h) => h.id === hit.id)) d.selected.push(hit);
      refresh(d);
      return true;
    },
    pickGroup(hits, mode: M2PickMode) {
      if (!d) return false;
      if (d.committing) return true;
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
      return !!d && !d.committing && update(d, raw);
    },
    finish: () => (d ? finish(d) : false),
  };
}
