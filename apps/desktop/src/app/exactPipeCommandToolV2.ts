import { parseModelLength, type MeasurementUnit } from "../core/measurement";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { ExactCurvePickV2 } from "../viewport/kernelReadDisplay";

export type PipeCapModeV2 = "none" | "flat" | "round";

export interface ExactPipeCommandPortsV2 {
  current(): ExactAuthoringLeaseV2 | undefined;
  selectedCurve(): ExactCurvePickV2 | undefined;
  ownsCurve(pick: ExactCurvePickV2): boolean;
  wrapLayer(
    command: Readonly<Record<string, unknown>>,
    lease: ExactAuthoringLeaseV2,
    railEntityId: string,
  ): Readonly<Record<string, unknown>>;
  execute(
    lease: ExactAuthoringLeaseV2,
    command: Readonly<Record<string, unknown>>,
  ): Promise<{ kind: string; code?: string; message?: string }>;
  mintId(prefix: string): string;
  report(level: "info" | "result" | "error", message: string): void;
}

const DEFAULT_PIPE_RADIUS = 0.1;

function parsePipeInput(
  raw: string,
  units: MeasurementUnit,
): { radius?: number; cap?: PipeCapModeV2 } | { error: string } {
  const s = raw.trim();
  if (!s) return {};
  const result: { radius?: number; cap?: PipeCapModeV2 } = {};
  const tokens = s.match(/(?:[^\s=]+\s*=\s*[^\s]+|\S+)/g) ?? [];
  for (const token of tokens) {
    const capMatch = /^_?cap\s*=\s*_?(none|flat|round)$/i.exec(token);
    if (capMatch) {
      result.cap = capMatch[1]!.toLowerCase() as PipeCapModeV2;
      continue;
    }
    const radMatch = /^_?(?:radius|r)\s*=\s*(.+)$/i.exec(token);
    const valStr = radMatch ? radMatch[1]! : token;
    const len = parseModelLength(valStr, units);
    if (len === null || !Number.isFinite(len) || len <= 0) {
      return { error: "Pipe: enter a positive radius (e.g. 0.2 or 100mm) and optional Cap=Flat|Round|None." };
    }
    result.radius = len;
  }
  return result;
}

interface Draft {
  lease: ExactAuthoringLeaseV2;
  units: MeasurementUnit;
  cap: PipeCapModeV2;
  radius?: number;
  rail?: ExactCurvePickV2;
  busy: boolean;
}

export function createExactPipeCommandToolV2(ports: ExactPipeCommandPortsV2) {
  let draft: Draft | undefined;

  const isLive = (d: Draft) => {
    const cur = ports.current();
    return draft === d && !!cur && cur.documentId === d.lease.documentId && cur.revision === d.lease.revision;
  };

  function cancel(announce = false): boolean {
    if (!draft) return false;
    draft = undefined;
    if (announce) ports.report("info", "Pipe: cancelled.");
    return true;
  }

  async function run(d: Draft): Promise<boolean> {
    if (d.busy || !d.rail) return true;
    d.busy = true;
    const r = d.radius ?? DEFAULT_PIPE_RADIUS;
    try {
      const lease = ports.current();
      if (!lease) {
        ports.report("error", "Pipe: document unavailable.");
        return true;
      }
      const rawCmd: Record<string, unknown> = {
        type: "pipe_entity",
        id: ports.mintId("body"),
        rail: d.rail.entityId,
        radius_start: r,
        radius_end: r,
        cap: d.cap,
      };
      const cmd = ports.wrapLayer(rawCmd, lease, d.rail.entityId);
      const res = await ports.execute(lease, cmd);
      if (res.kind === "published") {
        ports.report("result", `Pipe: created (r=${r.toFixed(3)}m, cap=${d.cap}).`);
      } else {
        ports.report("error", `Pipe: ${res.message ?? res.code ?? "operation not confirmed"}.`);
      }
      return true;
    } catch {
      ports.report("error", "Pipe: could not confirm exact pipe.");
      return true;
    } finally {
      if (draft === d) draft = undefined;
    }
  }

  return {
    start(name: string, raw: string, units: MeasurementUnit): boolean {
      if (name !== "Pipe") return false;
      cancel(false);
      const lease = ports.current();
      if (!lease) {
        ports.report("info", "Pipe: open a native document and select a curve.");
        return true;
      }
      const parsed = parsePipeInput(raw, units);
      if ("error" in parsed) {
        ports.report("info", parsed.error);
        return true;
      }
      const sel = ports.selectedCurve();
      const rail = sel && ports.ownsCurve(sel) ? sel : undefined;
      const d: Draft = (draft = {
        lease,
        units,
        cap: parsed.cap ?? "flat",
        radius: parsed.radius,
        rail,
        busy: false,
      });
      if (rail && parsed.radius !== undefined) {
        void run(d);
      } else if (rail) {
        ports.report("info", `Pipe: enter radius (e.g. 0.2 or 100mm), or press Enter for ${DEFAULT_PIPE_RADIUS}m (cap=${d.cap}):`);
      } else {
        ports.report("info", "Pipe: select a curve rail, then enter radius:");
      }
      return true;
    },

    active: () => !!draft,

    pickCurve(pick: ExactCurvePickV2): boolean {
      const d = draft;
      if (!d || d.busy) return false;
      if (!isLive(d)) {
        cancel(false);
        ports.report("info", "Pipe: document changed; run Pipe again.");
        return true;
      }
      if (!ports.ownsCurve(pick)) return false;
      d.rail = pick;
      if (d.radius !== undefined) {
        void run(d);
      } else {
        ports.report("info", `Pipe: enter radius (e.g. 0.2 or 100mm), or press Enter for ${DEFAULT_PIPE_RADIUS}m (cap=${d.cap}):`);
      }
      return true;
    },

    text(raw: string): boolean {
      const d = draft;
      if (!d || d.busy) return false;
      if (!isLive(d)) {
        cancel(false);
        ports.report("info", "Pipe: document changed; run Pipe again.");
        return true;
      }
      if (!raw.trim()) {
        if (!d.rail) {
          ports.report("info", "Pipe: select a curve rail first.");
          return true;
        }
        void run(d);
        return true;
      }
      const parsed = parsePipeInput(raw, d.units);
      if ("error" in parsed) {
        ports.report("info", parsed.error);
        return true;
      }
      if (parsed.cap) d.cap = parsed.cap;
      if (parsed.radius !== undefined) d.radius = parsed.radius;
      if (d.rail) {
        void run(d);
      } else {
        ports.report("info", "Pipe: select a curve rail:");
      }
      return true;
    },

    finish(): boolean {
      const d = draft;
      if (!d || d.busy) return false;
      if (!d.rail) {
        ports.report("info", "Pipe: select a curve rail first.");
        return true;
      }
      void run(d);
      return true;
    },

    cancel,
  };
}
