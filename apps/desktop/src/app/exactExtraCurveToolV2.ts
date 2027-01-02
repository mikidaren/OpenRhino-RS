// Wave 4A exact Curve & Edge authoring tool (Box-grade M2Tool).
// Live native Rust peekM2 previews, pre-/post-selection, clickable option pills,
// bare numeric shortcuts in active document units, Enter defaults, single-Undo commit.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { InteractiveSessionState } from "../types/blueprint";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { ExactLayerCreationV2 } from "./exactLayerCreationV2";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { EditHit } from "./orderedExactEditV2";
import type { M2Command, M2Ghost, M2PickMode, M2Tool, M2ToolPorts } from "./m2ToolPortsV2";
import { createSplitResultPreviewV2 } from "./splitResultPreviewV2";

export type ExtraCurveCommandName =
  | "BlendCrv"
  | "ArcBlend"
  | "Match"
  | "Connect"
  | "ChangeDegree"
  | "SimplifyCrv"
  | "ProjectToCPlane"
  | "TweenCurves"
  | "OffsetMultiple"
  | "Crv2View"
  | "DupEdge"
  | "DupBorder"
  | "Reverse"
  | "FitCrv"
  | "Fair"
  | "SubCrv"
  | "CurveBoolean"
  | "CrvSeam";

const EXTRA_CURVE_NAMES = new Set<string>([
  "BlendCrv", "ArcBlend", "Match", "Connect", "ChangeDegree", "SimplifyCrv",
  "ProjectToCPlane", "TweenCurves", "OffsetMultiple", "Crv2View",
  "DupEdge", "DupBorder", "Reverse", "FitCrv", "Fair", "SubCrv", "CurveBoolean", "CrvSeam",
]);

export function isExtraCurveCommandV2(name: string): name is ExtraCurveCommandName {
  return EXTRA_CURVE_NAMES.has(name);
}

const PAIR_COMMANDS = new Set<string>([
  "BlendCrv", "ArcBlend", "Match", "Connect", "TweenCurves", "Crv2View",
]);
const BODY_COMMANDS = new Set<ExtraCurveCommandName>(["DupBorder", "DupEdge"]);
const REPLACE_OR_COPY = new Set<string>(["Match", "Connect", "ChangeDegree", "ProjectToCPlane", "FitCrv", "Fair", "SimplifyCrv"]);
export function capturesExactExtraCurveLayerV2(name: string): boolean {
  return name === "DupBorder" || name === "DupEdge" || name === "OffsetMultiple" ||
    REPLACE_OR_COPY.has(name) || PAIR_COMMANDS.has(name);
}

type Point = [number, number, number];
type Seam = { fraction: number } | { point: Point };
type Draft = {
  name: ExtraCurveCommandName;
  lease: ExactAuthoringLeaseV2;
  chart: KernelDisplayPlacementV2;
  units: MeasurementUnit;
  authorized?: () => boolean;
  selected: EditHit[];
  prefix: string;
  mode?: InteractiveSessionState;
  sequence: number;
  preview?: { cmd: M2Command; ghost?: M2Ghost };
  committing: boolean;
  // Command options
  g2: boolean;
  bulgeA: number;
  bulgeB: number;
  ratio: number;
  continuity: 0 | 1 | 2;
  average: boolean;
  degree: number;
  tolerance: number;
  count: number;
  distance: number;
  bothSides: boolean;
  iterations: number;
  startParam: number;
  endParam: number;
  combineRegions: boolean;
  booleanMode: "union" | "difference" | "intersection";
  deleteInput: boolean;
  samples: number;
  authoredObjectIds?: string[];
  creation?: ExactLayerCreationV2;
  seam?: Seam;
};

function makeUuidList(count: number): string[] {
  const out: string[] = [];
  for (let i = 0; i < count; i++) {
    out.push(
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `obj-${Date.now()}-${i}-${Math.random().toString(16).slice(2)}`,
    );
  }
  return out;
}

function buildOp(s: Draft, seam = s.seam): Record<string, unknown> | undefined {
  const ids = s.selected.map((h) => h.id);
  switch (s.name) {
    case "CrvSeam": {
      if (!ids.length) return;
      if (seam && "point" in seam) {
        const [x, y, z] = seam.point;
        return { op: "crv_seam_at_point", source: ids[0], point: { x, y, z } };
      }
      return { op: "crv_seam", source: ids[0], fraction: seam?.fraction ?? 0 };
    }
    case "BlendCrv":
      if (ids.length < 2) return;
      return { op: "blend_crv", a: ids[0], b: ids[1], g2: s.g2, bulge_a: s.bulgeA, bulge_b: s.bulgeB };
    case "ArcBlend":
      if (ids.length < 2) return;
      return { op: "arc_blend", a: ids[0], b: ids[1], ratio: s.ratio };
    case "Match":
      if (ids.length < 2) return;
      return { op: "match_curve", source: ids[0], target: ids[1], continuity: s.continuity, average: s.average, delete_input: s.deleteInput };
    case "Connect":
      if (ids.length < 2) return;
      return { op: "connect_curves", a: ids[0], b: ids[1], delete_input: s.deleteInput };
    case "ChangeDegree":
      if (!ids.length) return;
      return { op: "change_degree", sources: ids, degree: s.degree, delete_input: s.deleteInput };
    case "SimplifyCrv":
      if (!ids.length) return;
      return { op: "simplify_crv", sources: ids, tolerance: s.tolerance, delete_input: s.deleteInput };
    case "ProjectToCPlane":
      if (!ids.length) return;
      return {
        op: "project_to_cplane",
        sources: ids,
        plane: {
          origin: s.chart.origin,
          x_axis: s.chart.x_axis,
          y_axis: s.chart.y_axis,
          normal: s.chart.normal,
        },
        delete_input: s.deleteInput,
      };
    case "TweenCurves":
      if (ids.length < 2) return;
      return { op: "tween_curves", a: ids[0], b: ids[1], count: s.count };
    case "OffsetMultiple":
      if (!ids.length) return;
      return { op: "offset_multiple", sources: ids, distance: s.distance, count: s.count, samples: s.samples, both_sides: s.bothSides };
    case "Crv2View":
      if (ids.length < 2) return;
      return { op: "crv2_view", plan: ids[0], elevation: ids[1], samples: s.samples };
    case "DupBorder":
      if (!ids.length) return;
      return { op: "dup_border", bodies: ids };
    case "DupEdge": {
      if (!ids.length) return;
      const targets = s.selected.flatMap(({ id, component }) =>
        component?.kind === "edge" ? [{ body: id, edge: component.id }] : []);
      return targets.length ? { op: "dup_edge", targets } : { op: "dup_edge", bodies: ids };
    }
    case "Reverse":
      if (!ids.length) return;
      return { op: "reverse_curve", sources: ids };
    case "FitCrv":
      if (!ids.length) return;
      return { op: "fit_crv", sources: ids, degree: s.degree, tolerance: s.tolerance, delete_input: s.deleteInput };
    case "Fair":
      if (!ids.length) return;
      return { op: "fair_curve", sources: ids, tolerance: s.tolerance, iterations: s.iterations, delete_input: s.deleteInput };
    case "SubCrv":
      if (!ids.length) return;
      return { op: "sub_crv", source: ids[0], start_param: s.startParam, end_param: s.endParam };
    case "CurveBoolean":
      if (!ids.length) return;
      return { op: "curve_boolean", sources: ids, mode: s.booleanMode, combine_regions: s.combineRegions, delete_input: s.deleteInput };
  }
}

function estimateCreatedCount(s: Draft): number {
  switch (s.name) {
    case "BlendCrv":
    case "Crv2View":
    case "SubCrv":
    case "CurveBoolean":
      return s.combineRegions || s.name !== "CurveBoolean" ? 1 : s.selected.length;
    case "ArcBlend":
      return 2;
    case "TweenCurves":
      return s.count;
    case "OffsetMultiple":
      return s.selected.length * s.count * (s.bothSides ? 2 : 1);
    case "Reverse":
    case "CrvSeam":
      return 0;
    case "DupBorder":
    case "DupEdge":
      return s.selected[0]?.component?.kind === "edge"
        ? s.selected.length : Math.min(256, Math.max(64, s.selected.length * 24));
    case "Match":
      return s.deleteInput ? 0 : s.average ? 2 : 1;
    case "Connect":
      return s.deleteInput ? 0 : 2;
    default:
      return s.deleteInput ? 0 : s.selected.length;
  }
}

function buildOptions(s: Draft): Record<string, string> {
  const opts: Record<string, string> = {};
  if (s.name === "CrvSeam") {
    opts.Fraction = s.seam && "fraction" in s.seam ? String(s.seam.fraction) : "0";
  } else if (s.name === "BlendCrv") {
    opts.Continuity = s.g2 ? "G2" : "G1";
    opts.BulgeA = s.bulgeA.toFixed(2);
    opts.BulgeB = s.bulgeB.toFixed(2);
  } else if (s.name === "ArcBlend") {
    opts.Ratio = s.ratio.toFixed(2);
  } else if (s.name === "Match") {
    opts.Continuity = `G${s.continuity}`;
    opts.Average = s.average ? "Yes" : "No";
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  } else if (s.name === "ChangeDegree" || s.name === "FitCrv") {
    opts.Degree = String(s.degree);
    if (s.name === "FitCrv") {
      opts.Tolerance = formatMeasurement(s.tolerance, 1, s.units);
    }
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  } else if (s.name === "SimplifyCrv") {
    opts.Tolerance = formatMeasurement(s.tolerance, 1, s.units);
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  } else if (s.name === "TweenCurves") {
    opts.Count = String(s.count);
  } else if (s.name === "OffsetMultiple") {
    opts.Distance = formatMeasurement(s.distance, 1, s.units);
    opts.Count = String(s.count);
    opts.BothSides = s.bothSides ? "Yes" : "No";
  } else if (s.name === "Fair") {
    opts.Iterations = String(s.iterations);
    opts.Tolerance = formatMeasurement(s.tolerance, 1, s.units);
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  } else if (s.name === "SubCrv") {
    opts.Start = s.startParam.toFixed(2);
    opts.End = s.endParam.toFixed(2);
  } else if (s.name === "CurveBoolean") {
    opts.Mode = s.booleanMode === "union" ? "Union" : s.booleanMode === "difference" ? "Difference" : "Intersection";
    opts.CombineRegions = s.combineRegions ? "Yes" : "No";
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  } else if (s.name === "Connect" || s.name === "ProjectToCPlane") {
    opts.DeleteInput = s.deleteInput ? "Yes" : "No";
  }
  return opts;
}

function promptFor(s: Draft): string {
  if (s.name === "CrvSeam") return s.selected.length
    ? "CrvSeam: pick a new seam on the curve or enter a fraction (0–1), then press Enter"
    : "CrvSeam: select a closed curve";
  if (s.name === "DupEdge") {
    if (!s.selected.length) return "DupEdge: select edges";
    return s.selected[0].component
      ? "DupEdge: select more edges or press Enter"
      : "DupEdge: press Enter to duplicate the selected objects' edges, or select individual edges";
  }
  if (s.name === "DupBorder") return s.selected.length
    ? "DupBorder: select more surfaces or press Enter"
    : "DupBorder: select surfaces or open polysurfaces";
  if (PAIR_COMMANDS.has(s.name)) {
    if (s.selected.length === 0) return `${s.name}: select ${s.name === "Crv2View" ? "the plan curve" : "first curve"}`;
    if (s.selected.length === 1) return `${s.name}: select ${s.name === "Crv2View" ? "the elevation curve" : "second curve"}`;
  } else if (s.selected.length === 0) {
    return `${s.name}: select curve(s)`;
  }
  return `${s.name}: ${s.selected.length} selected — adjust options or press Enter`;
}

function applyOptionText(s: Draft, raw: string): boolean {
  const t = raw.trim().replace(/^_+/, "");
  if (!t) return false;
  if (s.name === "CrvSeam") {
    const rawFraction = /^(?:Fraction\s*=\s*)?((?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)$/i.exec(t)?.[1];
    const fraction = Number(rawFraction);
    if (!(fraction >= 0 && fraction <= 1)) return false;
    s.seam = { fraction };
    return true;
  }
  const low = t.toLowerCase();
  if (low === "g1") { s.g2 = false; s.continuity = 1; return true; }
  if (low === "g2") { s.g2 = true; s.continuity = 2; return true; }
  if (low === "g0") { s.continuity = 0; return true; }
  if (low === "union" || low === "difference" || low === "intersection") { s.booleanMode = low; return true; }
  const kv = /^([a-z]+)\s*=\s*(.+)$/i.exec(t);
  if (kv) {
    const key = kv[1].toLowerCase();
    const val = kv[2].trim();
    const isBoolYes = /^(yes|true|1|on)$/i.test(val);
    const isBoolNo = /^(no|false|0|off)$/i.test(val);
    const boolValid = isBoolYes || isBoolNo;
    const numVal = Number(val);
    if (key === "mode") {
      const m = val.toLowerCase();
      if (m === "union" || m === "difference" || m === "intersection") { s.booleanMode = m; return true; }
    }
    if (key === "deleteinput" && boolValid) { s.deleteInput = isBoolYes; return true; }
    if (key === "average" && boolValid) { s.average = isBoolYes; return true; }
    if (key === "bothsides" && boolValid) { s.bothSides = isBoolYes; return true; }
    if (key === "combineregions" && boolValid) { s.combineRegions = isBoolYes; return true; }
    if (key === "continuity") {
      if (val.toLowerCase() === "g0" || numVal === 0) { s.continuity = 0; return true; }
      if (val.toLowerCase() === "g1" || numVal === 1) { s.continuity = 1; s.g2 = false; return true; }
      if (val.toLowerCase() === "g2" || numVal === 2) { s.continuity = 2; s.g2 = true; return true; }
    }
    if (key === "bulgea" && Number.isFinite(numVal) && numVal > 0) { s.bulgeA = numVal; return true; }
    if (key === "bulgeb" && Number.isFinite(numVal) && numVal > 0) { s.bulgeB = numVal; return true; }
    if (key === "ratio" && Number.isFinite(numVal) && numVal > 0 && numVal < 1) { s.ratio = numVal; return true; }
    if (key === "degree" && Number.isInteger(numVal) && numVal >= 1 && numVal <= 11) { s.degree = numVal; return true; }
    if (key === "count" && Number.isInteger(numVal) && numVal >= 1 && numVal <= 64) { s.count = numVal; return true; }
    if (key === "iterations" && Number.isInteger(numVal) && numVal >= 1 && numVal <= 20) { s.iterations = numVal; return true; }
    if (key === "start" && Number.isFinite(numVal) && numVal >= 0 && numVal <= 1) { s.startParam = numVal; return true; }
    if (key === "end" && Number.isFinite(numVal) && numVal >= 0 && numVal <= 1) { s.endParam = numVal; return true; }
    if (key === "distance") {
      const d = parseModelLength(val, s.units);
      if (d !== null && d !== 0) { s.distance = d; return true; }
    }
    if (key === "tolerance") {
      const tol = parseModelLength(val, s.units);
      if (tol !== null && tol > 0) { s.tolerance = tol; return true; }
    }
    return false;
  }
  if (s.name === "ChangeDegree") {
    const degree = Number(t);
    if (!Number.isInteger(degree) || degree < 1 || degree > 11) return false;
    s.degree = degree;
    return true;
  }
  // Dimensionless bare numbers (counts, iterations, ratios, bulge factors).
  const rawNum = Number(t);
  if (Number.isFinite(rawNum)) {
    if (s.name === "TweenCurves" && Number.isInteger(rawNum) && rawNum >= 1 && rawNum <= 64) { s.count = rawNum; return true; }
    if (s.name === "Fair" && Number.isInteger(rawNum) && rawNum >= 1 && rawNum <= 20) { s.iterations = rawNum; return true; }
    if (s.name === "ArcBlend" && rawNum > 0 && rawNum < 1) { s.ratio = rawNum; return true; }
    if (s.name === "BlendCrv" && rawNum > 0) { s.bulgeA = rawNum; s.bulgeB = rawNum; return true; }
  }
  // Bare numeric shortcut in active document units.
  const len = parseModelLength(t, s.units);
  if (len !== null && Number.isFinite(len)) {
    if (s.name === "OffsetMultiple" && len !== 0) { s.distance = len; return true; }
    if (s.name === "FitCrv" && len > 0) { s.tolerance = len; return true; }
    if (s.name === "SimplifyCrv" && len > 0) { s.tolerance = len; return true; }
  }
  return false;
}

const selectsResultInputs = (name: ExtraCurveCommandName) =>
  name === "CurveBoolean" || name === "Reverse" || capturesExactExtraCurveLayerV2(name);
const observesResultFrame = ({ name }: Draft) => name === "CrvSeam" || selectsResultInputs(name);
const usesActiveOutputLayer = ({ name, deleteInput }: Draft) =>
  name === "CurveBoolean" || capturesExactExtraCurveLayerV2(name) && (!REPLACE_OR_COPY.has(name) || !deleteInput);

export function createExactExtraCurveToolV2(
  p: M2ToolPorts,
  read: () => KernelReadProjectionV2 | undefined,
): M2Tool {
  let d: Draft | undefined;
  let queue: Promise<void> = Promise.resolve();

  const live = (s: Draft) => {
    const l = p.current();
    const mode = p.session();
    return d === s && !!l && l.documentId === s.lease.documentId && l.revision === s.lease.revision &&
      s.authorized?.() !== false && (!usesActiveOutputLayer(s) || s.creation?.current() !== false) && (s.mode ? mode === s.mode : !mode) && s.selected.every((h) => h.owns());
  };

  function originalSeamGhost(s: Draft): M2Ghost | undefined {
    const id = s.selected[0]?.id;
    if (!id) return;
    // The original seam is visible before a new station is acquired.
    // This is read-only presentation, never an authoring point.
    const curve = read()?.curveCaches?.find(curve => curve.entityId === id);
    const first = curve?.positions[0], last = curve?.positions[curve.positions.length - 1];
    if (curve && first && last && Math.hypot(first[0]-last[0], first[1]-last[1], first[2]-last[2]) < 1e-9) {
      return { lease: s.lease, bodies: [], curves: [curve], points: [], curveSeam: id };
    }
  }

  const resultPreview = createSplitResultPreviewV2({
    observeFrame: true,
    async peek(lease, cmd) {
      const s = d, source = s?.selected[0]?.id;
      if (!s || !observesResultFrame(s)) return;
      // Other extra curve tools use the same native scratch lease.
      const work = queue.then(() => live(s) ? p.peek(lease, cmd) : undefined);
      queue = work.then(() => {}, () => {});
      const ghost = await work;
      if (ghost?.lease.documentId !== lease.documentId || ghost.lease.revision !== lease.revision) return;
      if (s.name !== "CrvSeam") return ghost;
      if (ghost.curves.some(curve => curve.entityId === source)) return { ...ghost, curveSeam: source };
    },
    paint(ghost) {
      p.paint(ghost ?? (d?.name === "CrvSeam" ? originalSeamGhost(d) : undefined));
    },
  });

  function syncMode(s: Draft) {
    const current = (): boolean => d === s && p.session() === mode;
    const source = s.name === "CrvSeam" ? s.selected[0] : undefined;
    const edgePicking = s.name === "DupEdge";
    const mode: InteractiveSessionState = {
      commandName: s.name,
      stepIndex: s.selected.length,
      prompt: promptFor(s),
      options: edgePicking ? { __selecting: "Yes" } : buildOptions(s),
      pickedPoints: [],
      pickConstraint: { kind: "cplane" },
      canFinishWithEnter: PAIR_COMMANDS.has(s.name) ? s.selected.length >= 2 : s.selected.length >= 1,
      selectedTargetIds: s.selected.map((h) => h.id),
      exactComponentPostSelect: edgePicking ? current : undefined,
      exactTransformPostSelect: !edgePicking && (selectsResultInputs(s.name) ||
        s.name === "CrvSeam" && !source) ? current : undefined,
      exactDocumentCancel: () => { if (current()) cancel(false); },
      exactCurveConstruction: {
        curveTarget: source ? { ...s.lease, entityId: source.id } : undefined,
        point: (point) => {
          if (!source || !current() || s.committing) return;
          s.seam = { point };
          refresh(s, true);
        },
        hover: source ? (point) => {
          if (current() && !s.committing && !s.seam) queuePreview(s, buildCommand(s, { point }));
        } : undefined,
        hoverInvalid: source ? () => {
          if (current() && !s.committing && !s.seam) queuePreview(s, buildCommand(s));
        } : undefined,
        preview: () => null,
        text: (raw) => {
          if (!current() || s.committing) return;
          const trimmed = raw.trim();
          if (!trimmed) { void commit(s); return; }
          if (/^(?:u|undo)$/i.test(trimmed.replace(/^_+/, ""))) {
            if (s.selected.length > 0) {
              s.selected.pop();
              refresh(s);
              p.report("info", `${s.name}: removed last selection (${s.selected.length} remaining).`);
            } else {
              p.report("info", `${s.name}: nothing to undo.`);
            }
            return;
          }
          if (applyOptionText(s, raw)) refresh(s);
          else p.report("info", `${s.name}: unrecognized option "${trimmed}". Enter an option value or press Enter.`);
        },
        finish: () => { if (current()) void commit(s); },
      },
    };
    s.mode = mode;
    p.setSession(mode);
  }

  function cancel(announce = true): boolean {
    if (!d) return false;
    const s = d;
    d = undefined;
    s.sequence++;
    if (observesResultFrame(s)) resultPreview.clear();
    else p.paint(undefined);
    if (s.mode && p.session() === s.mode) p.setSession(null);
    if (announce) p.report("info", `${s.name}: cancelled. No geometry changed.`);
    return true;
  }

  function buildCommand(s: Draft, seam = s.seam): M2Command | undefined {
    const view = read();
    const op = buildOp(s, seam);
    if (!op) return;
    const needIds = estimateCreatedCount(s);
    const output = s.creation?.surfaceOutput;
    const activeOutput = usesActiveOutputLayer(s);
    const layer = activeOutput ? output?.layer : view?.documentGraph?.status === "ready"
      ? view.documentGraph.layers.find((l) => l.visible && !l.locked)?.id
      : undefined;
    const cmd: Record<string, unknown> = {
      type: "extra_curve_op",
      output_prefix: s.prefix,
      op,
    };
    if (layer && needIds > 0) {
      cmd.layer = layer;
      const alloc = s.name === "CurveBoolean" ? Math.max(needIds, 64) : needIds;
      if (activeOutput) {
        const ids = s.authoredObjectIds ??= output ? [output.objectId] : [];
        if (ids.length < alloc) ids.push(...makeUuidList(alloc - ids.length));
        cmd.object_ids = ids.slice(0, alloc);
      } else cmd.object_ids = makeUuidList(alloc);
    }
    return cmd;
  }

  function refresh(s: Draft, reuseSeam = false) {
    syncMode(s);
    queuePreview(s, buildCommand(s), reuseSeam);
  }

  function queuePreview(s: Draft, cmd: M2Command | undefined, reuseSeam = false) {
    if (observesResultFrame(s)) {
      if (!cmd || !live(s)) resultPreview.clear();
      else if (reuseSeam) resultPreview.confirm(s.lease, cmd, ["curve"], () => live(s));
      else resultPreview.show(s.lease, cmd, ["curve"], () => live(s), true);
      return;
    }
    const seq = ++s.sequence;
    s.preview = undefined;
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
    const cmd = observesResultFrame(s) ? buildCommand(s) : s.preview?.cmd ?? buildCommand(s);
    if (!cmd) {
      p.report("info", promptFor(s));
      return true;
    }
    s.committing = true;
    if (observesResultFrame(s)) {
      // Enter confirms the current option/selection result, not a previous
      // hover or in-flight scratch result. Let its viewport frame finish first.
      resultPreview.confirm(s.lease, cmd, ["curve"], () => live(s));
      await resultPreview.settled();
      if (!live(s)) return false;
      const frame = resultPreview.frame();
      if (frame?.status === "pending") await frame.done;
      // Respect a completed paint opportunity without requiring users to pan
      // back to a result that is currently offscreen.
      if (frame?.status === "retired" || !live(s)) return false;
    }
    let res: Awaited<ReturnType<typeof p.execute>>;
    try {
      res = await p.execute(s.lease, cmd);
    } catch (err) {
      if (d === s) s.committing = false;
      p.report("error", `${s.name}: ${err instanceof Error ? err.message : String(err)}`);
      return true;
    }
    const done = res.kind === "published" || res.kind === "committed" || res.kind === "unchanged";
    if (done && d === s) {
      d = undefined;
      if (observesResultFrame(s)) resultPreview.clear();
      else p.paint(undefined);
      if (s.mode && p.session() === s.mode) p.setSession(null);
    } else if (d === s) {
      s.committing = false;
    }
    if (res.kind === "published" || res.kind === "committed") {
      p.clear();
      p.report("result", s.name === "ChangeDegree"
        ? `ChangeDegree: degree ${s.degree} committed.` : `${s.name}: exact result committed.`);
    } else if (res.kind === "unchanged") {
      p.report("info", `${s.name}: unchanged.`);
    } else {
      p.report("error", `${s.name}: ${res.message ?? res.code ?? res.kind}`);
    }
    return true;
  }

  function acceptsHit(s: Draft, hit: EditHit): boolean {
    if (!hit.owns()) return false;
    if (s.name === "DupEdge") return hit.kind === "body" && hit.component?.kind === "edge";
    return BODY_COMMANDS.has(s.name) ? hit.kind === "body" : hit.kind === "curve";
  }

  const hitKey = (h: EditHit) => h.component ? JSON.stringify([h.id, h.component.kind, h.component.id]) : h.id;
  const sameHit = (a: EditHit, b: EditHit) => hitKey(a) === hitKey(b);
  function preferPickedEdges(s: Draft, hits: readonly EditHit[], mode: M2PickMode) {
    if (s.name === "DupEdge" && mode !== "remove" && hits.length) {
      s.selected = s.selected.filter(h => h.component?.kind === "edge");
    }
  }

  return {
    start(name, raw, units, chart, authorized, creation) {
      if (!isExtraCurveCommandV2(name)) return false;
      const lease = p.current();
      if (!lease) {
        p.report("error", `${name}: no active exact document.`);
        return true;
      }
      cancel(false);
      const wantKind = BODY_COMMANDS.has(name) ? "body" : "curve";
      const edges = name === "DupEdge" ? p.selectedComponents?.().filter(h =>
        h.owns() && h.kind === "body" && h.component?.kind === "edge") : undefined;
      const preSelected = edges?.length ? edges : p.selected().filter((h) => h.owns() && h.kind === wantKind);
      const draft: Draft = {
        name,
        lease,
        chart,
        units,
        authorized,
        creation: name === "CurveBoolean" || capturesExactExtraCurveLayerV2(name) ? creation : undefined,
        selected: name === "CrvSeam" ? preSelected.slice(0, 1) : [...preSelected],
        prefix: p.mint(),
        sequence: 0,
        committing: false,
        g2: false,
        bulgeA: 1.0,
        bulgeB: 1.0,
        ratio: 0.5,
        continuity: 1,
        average: false,
        degree: 3,
        tolerance: 0.01,
        count: 3,
        distance: 1.0,
        bothSides: false,
        iterations: 3,
        startParam: 0.25,
        endParam: 0.75,
        combineRegions: true,
        booleanMode: "union",
        deleteInput: name === "Match" || name === "Connect" || name === "ChangeDegree" || name === "SimplifyCrv" || name === "FitCrv" || name === "Fair",
        samples: 32,
      };
      if (raw.trim()) {
        for (const tok of raw.trim().split(/\s+/)) applyOptionText(draft, tok);
      }
      d = draft;
      refresh(draft);
      return true;
    },
    active: () => !!d,
    componentPicking: () => d?.name === "DupEdge" ? "edge" : undefined,
    managesSelection: () => !!d,
    cancel,
    pick(hit) {
      if (!d || !acceptsHit(d, hit)) return false;
      if (observesResultFrame(d) && d.committing) return true;
      preferPickedEdges(d, [hit], "add");
      if (d.name === "CrvSeam") {
        d.selected = [hit];
      } else if (!d.selected.some((h) => sameHit(h, hit))) {
        d.selected.push(hit);
      }
      refresh(d);
      return true;
    },
    pickGroup(hits, mode: M2PickMode) {
      if (!d) return false;
      if (observesResultFrame(d) && d.committing) return true;
      const valid = hits.filter((h) => acceptsHit(d!, h));
      preferPickedEdges(d, valid, mode);
      // Ordinary clicks gather operands in order; explicit modifier modes
      // and empty clicks still carry the viewport's selection intent.
      const collect = selectsResultInputs(d.name) && mode === "replace" && valid.length > 0;
      if (mode === "replace" && !collect) d.selected = valid;
      else if (mode === "add" || collect) {
        for (const h of valid) if (!d.selected.some((x) => sameHit(x, h))) d.selected.push(h);
      } else if (mode === "remove") {
        const drop = new Set(valid.map(hitKey));
        d.selected = d.selected.filter(x => !drop.has(hitKey(x)));
      } else {
        for (const h of valid) {
          const i = d.selected.findIndex((x) => sameHit(x, h));
          if (i >= 0) d.selected.splice(i, 1);
          else d.selected.push(h);
        }
      }
      if (d.name === "CrvSeam") d.selected = d.selected.slice(0, 1);
      refresh(d);
      return true;
    },
    text(raw) {
      if (!d) return false;
      if (observesResultFrame(d) && d.committing) return true;
      if (applyOptionText(d, raw)) {
        refresh(d);
        return true;
      }
      return false;
    },
    finish: () => (d ? commit(d) : false),
  };
}
