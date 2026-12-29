// Wave 4B exact Surface creation, editing & analysis tool (Box-grade M2Tool).
// Pure-Rust exact NURBS sheets with real 4-edge topology, live native Rust peekM2
// previews, clickable option pills, point picking / coordinate shortcuts, single-Undo commits.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import type { M2Command, M2Ghost, M2PickMode, M2Tool, M2ToolPorts } from "./m2ToolPortsV2";

import {applyWave5SurfaceTextV2,buildWave5SurfaceOpV2,isBoundaryMoveV2,isWave5SurfaceV2,wave5ComponentV2,wave5OptionsV2,wave5PromptV2,wave5SelectingV2,wave5SurfaceNames,type Wave5SurfaceInputV2} from "./wave5SurfaceInputV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {createSplitResultPreviewV2} from "./splitResultPreviewV2";

export type ExtraSurfaceCommandName = typeof wave5SurfaceNames[number]

  | "NetworkSrf"
  | "Patch"
  | "BlendSrf"
  | "FilletSrf"
  | "Flip"
  | "Dir"
  | "UnrollSrf"
  | "CutPlane"
  | "PlaneThroughPt"
  | "SrfPtGrid"
  | "ExtrudeCrvTapered"
  | "ExtrudeCrvToPoint"
  | "ExtrudeCrvAlongCrv"
  | "CreateSolid";

const EXTRA_SURFACE_NAMES = new Set<string>([
  ...wave5SurfaceNames,
  "NetworkSrf", "Patch", "BlendSrf", "FilletSrf", "Flip", "Dir", "UnrollSrf",
  "CutPlane", "PlaneThroughPt", "SrfPtGrid",
  "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "ExtrudeCrvAlongCrv", "CreateSolid",
]);

export function isExtraSurfaceCommandV2(name: string): name is ExtraSurfaceCommandName {
  return EXTRA_SURFACE_NAMES.has(name);
}

const CURVE_COMMANDS = new Set<ExtraSurfaceCommandName>([
  "NetworkSrf", "Patch", "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "ExtrudeCrvAlongCrv",
]);
const POINT_COMMANDS = new Set<ExtraSurfaceCommandName>([
  "CutPlane", "PlaneThroughPt", "SrfPtGrid",
]);

type Draft = {
  name: ExtraSurfaceCommandName;
  lease: ExactAuthoringLeaseV2;
  chart: KernelDisplayPlacementV2;
  units: MeasurementUnit;
  authorized?: () => boolean;
  creation?: ExactLayerCreationV2;
  selected: EditHit[];
  points: [number, number, number][];
  prefix: string;
  objectId?:string;
  mode?: InteractiveSessionState;
  sequence: number;
  preview?: { cmd: M2Command; ghost?: M2Ghost; refusal?:string };
  committing: boolean;
  hovering?:boolean;
  // Options
  g2: boolean;
  bulge: number;
  radius: number;
  explode: boolean;
  size: number;
  distance: number;
  draftAngleDeg: number;
  uCount: number;
  vCount: number;
  degreeU: number;
  degreeV: number;
} & Omit<Wave5SurfaceInputV2,"name">;

const observesFlip = ({name}:Draft) => name==="Dir"||name==="Flip";
const confirmsFlip = (s:Draft,raw:string) => s.name==="Dir"&&/^_?flip(?:\s*=\s*choose)?$/i.test(raw.trim());
const wave5 = (s:Draft):Wave5SurfaceInputV2|undefined => isWave5SurfaceV2(s.name) ? s as Draft & Wave5SurfaceInputV2 : undefined;
const sameHit = (a:EditHit,b:EditHit,name:ExtraSurfaceCommandName)=>a.id===b.id&&(name!=="MoveFace"||a.component?.id===b.component?.id);
const pairLimited = (name:string)=>name==="MatchSrf"||name==="MergeSrf"||name==="MoveFace";

function makeUuidList(count: number): string[] {
  const out: string[] = [];
  for (let i = 0; i < count; i++) {
    out.push(
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `srf-${Date.now()}-${i}-${Math.random().toString(16).slice(2)}`,
    );
  }
  return out;
}

const vec = (p: [number, number, number]) => ({ x: p[0], y: p[1], z: p[2] });

function buildOp(s: Draft): Record<string, unknown> | undefined {
  const ids = s.selected.map((h) => h.id);
  switch (s.name) {
    case "NetworkSrf":
      if (ids.length < 2) return;
      if (ids.length >= 4) {
        const half = Math.floor(ids.length / 2);
        return { op: "network_srf", u_curves: ids.slice(0, half), v_curves: ids.slice(half) };
      }
      return { op: "network_srf", u_curves: ids, v_curves: [] };
    case "Patch":
      if (!ids.length) return;
      return { op: "patch", boundaries: ids, u_spans: 8, v_spans: 8 };
    case "BlendSrf":
      if (ids.length < 2) return;
      return { op: "blend_srf", a: ids[0], b: ids[1], g2: s.g2, bulge: s.bulge };
    case "FilletSrf":
      if (ids.length < 2) return;
      return { op: "fillet_srf", a: ids[0], b: ids[1], radius: s.radius };
    case "Flip":
    case "Dir":
      if (!ids.length) return;
      return { op: "flip_surface", targets: ids };
    case "UnrollSrf":
      if (!ids.length) return;
      return { op: "unroll_srf", targets: ids, explode: s.explode };
    case "CutPlane": {
      const origin = s.points[0] ?? [s.chart.origin.x, s.chart.origin.y, s.chart.origin.z];
      return { op: "cut_plane", origin: vec(origin), normal: s.chart.normal, size: s.size };
    }
    case "PlaneThroughPt": {
      const pts = s.points.length >= 3
        ? s.points
        : [
            [s.chart.origin.x, s.chart.origin.y, s.chart.origin.z] as [number, number, number],
            [s.chart.origin.x + s.size, s.chart.origin.y, s.chart.origin.z] as [number, number, number],
            [s.chart.origin.x + s.size * 0.5, s.chart.origin.y + s.size, s.chart.origin.z] as [number, number, number],
          ];
      return { op: "plane_through_pt", points: pts.map(vec) };
    }
    case "SrfPtGrid": {
      const nu = s.uCount;
      const nv = s.vCount;
      const pts: [number, number, number][] = [];
      if (s.points.length === nu * nv) {
        pts.push(...s.points);
      } else {
        for (let iu = 0; iu < nu; iu++) {
          for (let iv = 0; iv < nv; iv++) {
            const x = s.chart.origin.x + (s.size * iu) / Math.max(1, nu - 1);
            const y = s.chart.origin.y + (s.size * iv) / Math.max(1, nv - 1);
            const z = s.chart.origin.z;
            pts.push([x, y, z]);
          }
        }
      }
      return { op: "srf_pt_grid", u_count: nu, v_count: nv, degree_u: s.degreeU, degree_v: s.degreeV, points: pts.map(vec) };
    }
    case "ExtrudeCrvTapered":
      if (!ids.length) return;
      return { op: "extrude_crv_tapered", profile: ids[0], direction: s.chart.normal, distance: s.distance, draft_angle_deg: s.draftAngleDeg };
    case "ExtrudeCrvToPoint": {
      if (!ids.length) return;
      const apex = s.points[0] ?? [s.chart.origin.x, s.chart.origin.y, s.chart.origin.z + s.distance];
      return { op: "extrude_crv_to_point", profile: ids[0], apex: vec(apex) };
    }
    case "ExtrudeCrvAlongCrv":
      if (ids.length < 2) return;
      return { op: "extrude_crv_along_crv", profile: ids[0], path: ids[1] };
    case "CreateSolid":
      if (ids.length < 2) return;
      return { op: "create_solid", sources: ids };
  }
}

function buildOptions(s: Draft): Record<string, string> {
  const w=wave5(s);if(w)return {...wave5OptionsV2(w),...(wave5SelectingV2(w)?{__selecting:"Yes"}:{})};
  const opts: Record<string, string> = {};
  if (s.name === "BlendSrf") {
    opts.Continuity = s.g2 ? "G2" : "G1";
    opts.Bulge = s.bulge.toFixed(2);
  } else if (s.name === "FilletSrf") {
    opts.Radius = formatMeasurement(s.radius, 1, s.units);
  } else if (s.name === "UnrollSrf") {
    opts.Explode = s.explode ? "Yes" : "No";
  } else if (s.name === "CutPlane" || s.name === "PlaneThroughPt") {
    opts.Size = formatMeasurement(s.size, 1, s.units);
  } else if (s.name === "SrfPtGrid") {
    opts.U = String(s.uCount);
    opts.V = String(s.vCount);
    opts.Size = formatMeasurement(s.size, 1, s.units);
  } else if (s.name === "ExtrudeCrvTapered") {
    opts.Distance = formatMeasurement(s.distance, 1, s.units);
    opts.DraftAngle = `${s.draftAngleDeg.toFixed(1)}°`;
  } else if (s.name === "ExtrudeCrvToPoint") {
    opts.Height = formatMeasurement(s.distance, 1, s.units);
  } else if (s.name === "Dir") {
    opts.Flip = "Choose";
  }
  return opts;
}

function isReady(s: Draft): boolean {
  const w=wave5(s);if(w)return !!buildWave5SurfaceOpV2(w);
  if (POINT_COMMANDS.has(s.name)) return true;
  if (s.name === "BlendSrf" || s.name === "FilletSrf" || s.name === "CreateSolid" || s.name === "NetworkSrf" || s.name === "ExtrudeCrvAlongCrv") {
    return s.selected.length >= 2;
  }
  return s.selected.length >= 1;
}

function promptFor(s: Draft): string {
  const w=wave5(s);if(w)return wave5PromptV2(w);
  if (s.name === "Dir") {
    return s.selected.length
      ? `Dir: ${s.selected.length} surface selected — click Flip or press Enter to flip normals`
      : "Dir: select surface(s) to inspect or flip normal direction";
  }
  if (POINT_COMMANDS.has(s.name)) {
    return `${s.name}: pick point(s) in viewport or press Enter for CPlane default (${s.points.length} picked)`;
  }
  if (CURVE_COMMANDS.has(s.name)) {
    return s.selected.length
      ? `${s.name}: ${s.selected.length} curve(s) selected — adjust options or press Enter`
      : `${s.name}: select curve(s)`;
  }
  return s.selected.length
    ? `${s.name}: ${s.selected.length} surface/body selected — adjust options or press Enter`
    : `${s.name}: select surface/body`;
}

function applyOptionText(s: Draft, raw: string): boolean {
  const w=wave5(s);if(w)return applyWave5SurfaceTextV2(w,raw);
  const t = raw.trim().replace(/^_+/, "");
  if (!t) return false;
  const low = t.toLowerCase();
  if (low === "g1") { s.g2 = false; return true; }
  if (low === "g2") { s.g2 = true; return true; }
  const kv = /^([a-z]+)\s*=\s*(.+)$/i.exec(t);
  if (kv) {
    const key = kv[1].toLowerCase();
    const val = kv[2].trim();
    const boolVal = /^(yes|true|1|on)$/i.test(val);
    const numVal = Number(val);
    if (key === "explode") { s.explode = boolVal; return true; }
    if (key === "continuity") {
      if (val.toLowerCase() === "g1") { s.g2 = false; return true; }
      if (val.toLowerCase() === "g2") { s.g2 = true; return true; }
    }
    if (key === "bulge" && Number.isFinite(numVal) && numVal > 0) { s.bulge = numVal; return true; }
    if ((key === "draftangle" || key === "angle") && Number.isFinite(numVal)) { s.draftAngleDeg = Math.max(-60, Math.min(60, numVal)); return true; }
    if (key === "u" && Number.isInteger(numVal) && numVal >= 2 && numVal <= 32) { s.uCount = numVal; return true; }
    if (key === "v" && Number.isInteger(numVal) && numVal >= 2 && numVal <= 32) { s.vCount = numVal; return true; }
    if (key === "radius" || key === "size" || key === "distance" || key === "height") {
      const len = parseModelLength(val, s.units);
      if (len !== null && len > 0) {
        if (key === "radius") s.radius = len;
        else if (key === "size") s.size = len;
        else s.distance = len;
        return true;
      }
    }
    return false;
  }
  const len = parseModelLength(t, s.units);
  if (len !== null && len > 0) {
    if (s.name === "FilletSrf") { s.radius = len; return true; }
    if (s.name === "CutPlane" || s.name === "PlaneThroughPt" || s.name === "SrfPtGrid") { s.size = len; return true; }
    if (s.name === "ExtrudeCrvTapered" || s.name === "ExtrudeCrvToPoint") { s.distance = len; return true; }
    if (s.name === "BlendSrf") { s.bulge = len; return true; }
  }
  return false;
}

export function createExactExtraSurfaceToolV2(
  p: M2ToolPorts,
  read: () => KernelReadProjectionV2 | undefined,
): M2Tool {
  let d: Draft | undefined;
  let queue: Promise<void> = Promise.resolve();
  const flipPreview = createSplitResultPreviewV2({observeFrame:true,
    peek:(lease,command)=>p.peek(lease,command),paint:ghost=>p.paint(ghost),
  });

  const live = (s: Draft) => {
    const l = p.current();
    const mode = p.session();
    return d === s && !!l && l.documentId === s.lease.documentId && l.revision === s.lease.revision &&
      s.authorized?.() !== false && s.creation?.current() !== false && (s.mode ? mode === s.mode : !mode) && s.selected.every((h) => h.owns());
  };

  function cancel(announce = true): boolean {
    if (!d) return false;
    const s = d;
    d = undefined;
    s.sequence++;
    if(observesFlip(s))flipPreview.clear();else p.paint(undefined);
    if (s.mode && p.session() === s.mode) p.setSession(null);
    if (announce) p.report("info", `${s.name}: cancelled. No geometry changed.`);
    return true;
  }

  function buildCommand(s: Draft,hover?:[number,number,number]): M2Command | undefined {
    const w=wave5(s);
    const op = w?buildWave5SurfaceOpV2(w,hover):buildOp(s);
    if (!op) return;
    if(w){
      const output=s.creation?.surfaceOutput;
      const replacement=w.name==="MergeSrf"&&read()?.documentGraph?.status==="ready"?s.objectId:undefined;
      return {type:"extra_surface_op",output_prefix:s.prefix,op,...(output?{layer:output.layer,object_ids:[output.objectId]}:replacement?{object_ids:[replacement]}:{})};
    }
    const view = read();
    const output = s.creation?.surfaceOutput;
    const layer = output?.layer ?? (view?.documentGraph?.status === "ready"
      ? view.documentGraph.layers.find((l) => l.visible && !l.locked)?.id
      : undefined);
    const needIds = s.name === "Flip" || s.name === "Dir" ? 0 : Math.max(1, s.selected.length);
    const cmd: Record<string, unknown> = {
      type: "extra_surface_op",
      output_prefix: s.prefix,
      op,
    };
    if (layer && needIds > 0) {
      cmd.layer = layer;
      cmd.object_ids = needIds === 1 && output ? [output.objectId] : makeUuidList(needIds);
    }
    return cmd;
  }

  function syncMode(s: Draft) {
    const current = (): boolean => d === s && p.session() === mode;
    s.hovering=false;
    const w=wave5(s),pointInput=!observesFlip(s)&&(!w||w.name==="Heightfield"||w.name==="MoveFace"&&w.toPoint&&w.selected.length>0);
    const mode: InteractiveSessionState = {
      commandName: s.name,
      stepIndex: s.selected.length + s.points.length,
      prompt: promptFor(s),
      options: buildOptions(s),
      pickedPoints: [...s.points],
      pickConstraint: { kind: "cplane" },
      canFinishWithEnter: isReady(s),
      selectedTargetIds: s.selected.map((h) => h.id),
      exactDocumentCancel: () => { if (current()) cancel(false); },
      ...(observesFlip(s)?{exactTransformPostSelect:current}:w&&wave5SelectingV2(w)?wave5ComponentV2(w)?{exactComponentPostSelect:current}:{exactTransformPostSelect:current}:{}),
      exactCurveConstruction: {
        point: (pt) => {
          if (!current()||!pointInput||s.committing) return;
          if(w?.name==="Heightfield")s.points=s.points.length?[s.points[0],pt]:[pt];
          else if(w?.name==="MoveFace")s.points=[pt];
          else s.points.push(pt);
          refresh(s);
        },
        ...(w&&pointInput?{hover:(pt:[number,number,number])=>{if(current()&&!s.committing&&!isReady(s)&&(w.name==="MoveFace"||s.points.length>0)){s.hovering=true;schedule(s,pt);}},hoverInvalid:()=>{if(s.hovering&&current()&&!s.committing){s.hovering=false;schedule(s);}}}:{}),
        preview: () => null,
        text: (raw) => {
          if (!current()||s.committing) return;
          if (raw.trim()) {
            if(confirmsFlip(s,raw)){void commit(s);return;}
            if (applyOptionText(s, raw)) refresh(s);
            else if(w)p.report("info",`${w.name}: unrecognized option "${raw.trim()}". ${promptFor(s)}`);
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

  function refresh(s: Draft) {
    syncMode(s);schedule(s);
  }

  function schedule(s:Draft,hover?:[number,number,number]) {
    const seq = ++s.sequence,mode=s.mode;
    s.preview = undefined;
    const cmd = buildCommand(s,hover);
    if(observesFlip(s)){
      if(cmd&&live(s))flipPreview.show(s.lease,cmd,["body"],()=>live(s));
      else flipPreview.clear();
      return;
    }
    if (!cmd || !live(s)) {
      p.paint(undefined);
      return;
    }
    const task = async () => {
      if (seq !== s.sequence || !live(s)) return;
      let ghost: M2Ghost | undefined,refusal:string|undefined;
      try {
        ghost = await p.peek(s.lease, cmd,message=>{refusal=message;});
      } catch {
        ghost = undefined;
      }
      if (!live(s)||(seq!==s.sequence&&(!hover||!s.hovering||mode!==s.mode))) return;
      if (ghost && (ghost.lease.documentId !== s.lease.documentId || ghost.lease.revision !== s.lease.revision)) {
        ghost = undefined;
      }
      if(!hover||isReady(s))s.preview = { cmd, ghost,refusal };
      p.paint(ghost);
    };
    queue = queue.then(task, task);
  }

  async function commit(s: Draft): Promise<boolean> {
    if (s.committing || !live(s)) return false;
    if (!isReady(s)) {
      p.report("info", promptFor(s));
      return true;
    }
    s.committing = true;
    const flip = observesFlip(s) ? buildCommand(s) : undefined;
    if(flip){
      // Confirm this exact orientation receipt; do not require the user to
      // change view if a certified result's first paint is offscreen.
      flipPreview.confirm(s.lease,flip,["body"],()=>live(s));
      await flipPreview.settled();
      if(!live(s))return false;
      const frame=flipPreview.frame();
      if(frame?.status==="pending")await frame.done;
      if(frame?.status==="retired"||!live(s))return false;
    }
    if(wave5(s)){
      await queue;
      if(!live(s)){s.committing=false;return false;}
      if(!s.preview?.ghost){s.committing=false;p.report("info",`${s.name}: ${s.preview?.refusal??"no native preview; adjust the selections or options and try again."}`);return true;}
    }
    const cmd = flip ?? s.preview?.cmd ?? buildCommand(s);
    if (!cmd) {
      s.committing=false;
      p.report("info", promptFor(s));
      return true;
    }
    const res = await p.execute(s.lease, cmd).catch(()=>({kind:"rejected",message:"The exact transaction could not be confirmed."} as const));
    if (d === s) {
      d = undefined;
      if(observesFlip(s))flipPreview.clear();else p.paint(undefined);
      if (s.mode && p.session() === s.mode) p.setSession(null);
    }
    if (res.kind === "published" || res.kind === "committed") {
      p.clear();
      p.report("result", `${s.name}: exact surface result committed.`);
    } else if (res.kind === "unchanged") {
      p.report("info", `${s.name}: unchanged.`);
    } else {
      p.report("error", `${s.name}: ${res.message ?? ("code" in res?res.code:undefined) ?? res.kind}`);
    }
    return true;
  }

  function acceptsHit(s: Draft, hit: EditHit): boolean {
    if (!hit.owns()) return false;
    if(s.name==="MoveFace")return hit.kind==="body"&&hit.component?.kind==="face";
    if(s.name==="Heightfield")return false;
    if (POINT_COMMANDS.has(s.name)) return false;
    return CURVE_COMMANDS.has(s.name) ? hit.kind === "curve" : hit.kind === "body";
  }

  return {
    start(name, raw, units, chart, authorized,creation) {
      if (!isExtraSurfaceCommandV2(name)||name==="MoveFace"&&!isBoundaryMoveV2(name,raw)) return false;
      const lease = p.current();
      if (!lease) {
        p.report("error", `${name}: no active exact document.`);
        return true;
      }
      cancel(false);
      const wantKind = CURVE_COMMANDS.has(name) ? "curve" : "body";
      const preSelected = POINT_COMMANDS.has(name)||name==="Heightfield"
        ? []
        : [...(pairLimited(name)?p.selectedComponents?.()??[]:[]),...p.selected()].filter((h) => h.owns() && h.kind === wantKind);
      const draft: Draft = {
        name,
        lease,
        chart,
        units,
        authorized,creation,
        selected: [],
        points: [],
        prefix: p.mint(),
        objectId:name==="MergeSrf"&&read()?.documentGraph?.status==="ready"?makeUuidList(1)[0]:undefined,
        sequence: 0,
        committing: false,
        g2: false,
        bulge: 1.0,
        radius: 0.5,
        explode: false,
        size: 4.0,
        distance: 3.0,
        draftAngleDeg: 5.0,
        uCount: isWave5SurfaceV2(name)?8:2,
        vCount: isWave5SurfaceV2(name)?8:2,
        degreeU: isWave5SurfaceV2(name)?3:1,
        degreeV: isWave5SurfaceV2(name)?3:1,
        continuity:1,average:false,smooth:false,toPoint:false,height:1,heights:[],
      };
      for(const hit of preSelected){
        if(acceptsHit(draft,hit)&&!draft.selected.some(h=>sameHit(h,hit,name))&&(!pairLimited(name)||draft.selected.length<2))draft.selected.push(hit);
      }
      const init=raw.trim().replace(/^_?(?:Surface|ToBoundary)(?:\s+|$)/i,"");
      if(init){
        const tokens=isWave5SurfaceV2(name)&&init.includes("=")
          ?init.split(/\s+(?=_?[a-z]+\s*=)/i):init.split(/\s+/);
        for(const token of tokens)applyOptionText(draft,token);
      }
      d = draft;
      refresh(draft);
      if(confirmsFlip(draft,init)&&isReady(draft))void commit(draft);
      return true;
    },
    active: () => !!d,
    componentPicking:()=>{const w=d&&wave5(d);return w?wave5ComponentV2(w):undefined;},
    managesSelection: () => !!d,
    cancel,
    pick(hit) {
      if (!d || d.committing || !acceptsHit(d, hit)) return false;
      const ix=d.selected.findIndex(h=>sameHit(h,hit,d!.name));
      if(ix>=0){if(hit.component)d.selected[ix]=hit;}
      else if(!pairLimited(d.name)||d.selected.length<2)d.selected.push(hit);
      else d.selected[1]=hit;
      refresh(d);
      return true;
    },
    pickGroup(hits, mode: M2PickMode) {
      if (!d||d.committing) return false;
      if(pairLimited(d.name)&&mode==="replace"&&hits.length===1)return this.pick(hits[0]);
      const valid = hits.filter((h) => acceptsHit(d!, h));
      const name=d.name;
      if (mode === "replace") d.selected = pairLimited(name)?valid.slice(0,2):valid;
      else if (mode === "add") {
        for(const h of valid){
          const i=d.selected.findIndex(x=>sameHit(x,h,name));
          if(i>=0){if(h.component)d.selected[i]=h;}
          else if(!pairLimited(name)||d.selected.length<2)d.selected.push(h);
          else d.selected[1]=h;
        }
      } else if (mode === "remove") {
        d.selected = d.selected.filter(x=>!valid.some(h=>sameHit(x,h,name)));
      } else {
        for (const h of valid) {
          const i = d.selected.findIndex((x) => sameHit(x,h,name));
          if (i >= 0) d.selected.splice(i, 1);
          else if(!pairLimited(name)||d.selected.length<2)d.selected.push(h);
          else d.selected[1]=h;
        }
      }
      refresh(d);
      return true;
    },
    text(raw) {
      if (!d||d.committing) return false;
      if(confirmsFlip(d,raw)){void commit(d);return true;}
      if (applyOptionText(d, raw)) {
        refresh(d);
        return true;
      }
      return false;
    },
    finish: () => (d ? commit(d) : false),
  };
}
