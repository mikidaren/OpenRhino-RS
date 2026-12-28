// Wave 4B exact Surface creation, editing & analysis tool (Box-grade M2Tool).
// Pure-Rust exact NURBS sheets with real 4-edge topology, live native Rust peekM2
// previews, clickable option pills, point picking / coordinate shortcuts, single-Undo commits.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import type { M2Command, M2Ghost, M2PickMode, M2Tool, M2ToolPorts } from "./m2ToolPortsV2";

export type ExtraSurfaceCommandName =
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
  selected: EditHit[];
  points: [number, number, number][];
  prefix: string;
  mode?: InteractiveSessionState;
  sequence: number;
  preview?: { cmd: M2Command; ghost?: M2Ghost };
  committing: boolean;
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
  flippedOnce: boolean;
};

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
    opts.Flip = s.flippedOnce ? "Reversed" : "Normal";
  }
  return opts;
}

function isReady(s: Draft): boolean {
  if (POINT_COMMANDS.has(s.name)) return true;
  if (s.name === "BlendSrf" || s.name === "FilletSrf" || s.name === "CreateSolid" || s.name === "NetworkSrf" || s.name === "ExtrudeCrvAlongCrv") {
    return s.selected.length >= 2;
  }
  return s.selected.length >= 1;
}

function promptFor(s: Draft): string {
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
  const t = raw.trim().replace(/^_+/, "");
  if (!t) return false;
  const low = t.toLowerCase();
  if (low === "g1") { s.g2 = false; return true; }
  if (low === "g2") { s.g2 = true; return true; }
  if (low === "flip") { s.flippedOnce = !s.flippedOnce; return true; }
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
    if (announce) p.report("info", `${s.name}: cancelled. No geometry changed.`);
    return true;
  }

  function buildCommand(s: Draft): M2Command | undefined {
    const op = buildOp(s);
    if (!op) return;
    const view = read();
    const layer = view?.documentGraph?.status === "ready"
      ? view.documentGraph.layers.find((l) => l.visible && !l.locked)?.id
      : undefined;
    const needIds = s.name === "Flip" || s.name === "Dir" ? 0 : Math.max(1, s.selected.length);
    const cmd: Record<string, unknown> = {
      type: "extra_surface_op",
      output_prefix: s.prefix,
      op,
    };
    if (layer && needIds > 0) {
      cmd.layer = layer;
      cmd.object_ids = makeUuidList(needIds);
    }
    return cmd;
  }

  function syncMode(s: Draft) {
    const current = (): boolean => d === s && p.session() === mode;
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
      exactCurveConstruction: {
        point: (pt) => {
          if (!current()) return;
          s.points.push(pt);
          refresh(s);
        },
        preview: () => null,
        text: (raw) => {
          if (!current()) return;
          if (raw.trim()) {
            if (applyOptionText(s, raw)) refresh(s);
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
    const seq = ++s.sequence;
    s.preview = undefined;
    syncMode(s);
    const cmd = buildCommand(s);
    if (!cmd || !live(s)) {
      p.paint(undefined);
      return;
    }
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

  async function commit(s: Draft): Promise<boolean> {
    if (s.committing || !live(s)) return false;
    if (!isReady(s)) {
      p.report("info", promptFor(s));
      return true;
    }
    const cmd = s.preview?.cmd ?? buildCommand(s);
    if (!cmd) {
      p.report("info", promptFor(s));
      return true;
    }
    s.committing = true;
    const res = await p.execute(s.lease, cmd);
    if (d === s) {
      d = undefined;
      p.paint(undefined);
      if (s.mode && p.session() === s.mode) p.setSession(null);
    }
    if (res.kind === "published" || res.kind === "committed") {
      p.clear();
      p.report("result", `${s.name}: exact surface result committed.`);
    } else if (res.kind === "unchanged") {
      p.report("info", `${s.name}: unchanged.`);
    } else {
      p.report("error", `${s.name}: ${res.message ?? res.code ?? res.kind}`);
    }
    return true;
  }

  function acceptsHit(s: Draft, hit: EditHit): boolean {
    if (!hit.owns()) return false;
    if (POINT_COMMANDS.has(s.name)) return false;
    return CURVE_COMMANDS.has(s.name) ? hit.kind === "curve" : hit.kind === "body";
  }

  return {
    start(name, raw, units, chart, authorized) {
      if (!isExtraSurfaceCommandV2(name)) return false;
      const lease = p.current();
      if (!lease) {
        p.report("error", `${name}: no active exact document.`);
        return true;
      }
      cancel(false);
      const wantKind = CURVE_COMMANDS.has(name) ? "curve" : "body";
      const preSelected = POINT_COMMANDS.has(name)
        ? []
        : p.selected().filter((h) => h.owns() && h.kind === wantKind);
      const draft: Draft = {
        name,
        lease,
        chart,
        units,
        authorized,
        selected: [...preSelected],
        points: [],
        prefix: p.mint(),
        sequence: 0,
        committing: false,
        g2: false,
        bulge: 1.0,
        radius: 0.5,
        explode: false,
        size: 4.0,
        distance: 3.0,
        draftAngleDeg: 5.0,
        uCount: 2,
        vCount: 2,
        degreeU: 1,
        degreeV: 1,
        flippedOnce: false,
      };
      if (raw.trim()) {
        for (const tok of raw.trim().split(/\s+/)) applyOptionText(draft, tok);
      }
      d = draft;
      refresh(draft);
      return true;
    },
    active: () => !!d,
    managesSelection: () => !!d,
    cancel,
    pick(hit) {
      if (!d || !acceptsHit(d, hit)) return false;
      if (!d.selected.some((h) => h.id === hit.id)) d.selected.push(hit);
      refresh(d);
      return true;
    },
    pickGroup(hits, mode: M2PickMode) {
      if (!d) return false;
      const valid = hits.filter((h) => acceptsHit(d!, h));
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
      if (!d) return false;
      if (applyOptionText(d, raw)) {
        refresh(d);
        return true;
      }
      return false;
    },
    finish: () => (d ? commit(d) : false),
  };
}
