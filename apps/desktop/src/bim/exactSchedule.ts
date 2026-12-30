import { useEffect, useState } from "react";
import {
  readQuantities,
  queryQuantity,
  type QuantityMetric,
  type QuantityRow,
} from "../app/exactQuantitiesV2";
import type { ExactExchangeScope } from "../app/exactExchangeV2";
import type { KernelReadLeaseV2 } from "../app/kernelReadProjectionV2";
import type { Bounds } from "./compare";
export type Quantity = {
  area?: number;
  volume?: number;
  areaExact: boolean;
  volumeExact: boolean;
  box?: Bounds;
  boxExact?: boolean;
};
export type Measures = Map<string, Quantity>;
function value(m: QuantityMetric) {
  if (!m || typeof m !== "object") return;
  if (Number.isFinite(m.value)) return m.value;
  if (typeof m.lower === "number" && typeof m.upper === "number" && Number.isFinite(m.lower) && Number.isFinite(m.upper))
    return (m.lower + m.upper) / 2;
}
function exact(m: QuantityMetric) {
  if (!m || typeof m !== "object") return false;
  return (
    m.method === "analytic_numeric" ||
    (m.method === "certified_interval" &&
      typeof m.lower === "number" &&
      typeof m.upper === "number" &&
      Number.isFinite(m.lower) &&
      Number.isFinite(m.upper) &&
      Math.abs(m.upper - m.lower) < 1e-9)
  );
}
export function aggregate(rows: QuantityRow[]) {
  const map: Measures = new Map();
  const list = Array.isArray(rows) ? rows : [];
  for (const row of list) {
    if (!row || row.kind !== "body") continue;
    const instancePath = Array.isArray(row.instancePath) ? row.instancePath : [];
    const id = instancePath[0] ?? row.entityId ?? row.rootId;
    if (id == null) continue;
    const metrics = row.metrics ?? {};
    const a = metrics.areaM2;
    const v = metrics.volumeM3;
    const q = map.get(id) ?? {
      area: 0,
      volume: 0,
      areaExact: true,
      volumeExact: true,
    };
    const area = value(a),
      volume = value(v);
    q.area = q.area != null && area != null ? q.area + area : undefined;
    q.volume =
      q.volume != null && volume != null ? q.volume + volume : undefined;
    if (a) q.areaExact &&= exact(a);
    if (v) q.volumeExact &&= exact(v);
    map.set(id, q);
  }
  return map;
}
export type Source = { session?: ExactExchangeScope; view?: KernelReadLeaseV2 };
export function useQuantities({ session, view }: Source) {
  const [data, set] = useState<{ view: KernelReadLeaseV2; map: Measures }>();
  useEffect(() => {
    if (!session || !view) return;
    let live = true;
    async function load(session: ExactExchangeScope, view: KernelReadLeaseV2) {
      const report = await readQuantities(session, view);
      if (!report || !live) return new Map();
      const map = aggregate(Array.isArray(report.rows) ? report.rows : []);
      // Limit outstanding worker messages. Abandon a stale tab or revision.
      const ids = Array.from(
        new Set(
          report.rows.flatMap((r) =>
            !r.instancePath.length && r.kind === "body" && r.entityId
              ? [r.entityId]
              : [],
          ),
        ),
      );
      for (let i = 0; i < ids.length && live; i += 4) {
        await Promise.all(
          ids.slice(i, i + 4).map(async (id) => {
            const q = map.get(id);
            const b = (
              await queryQuantity(session, view, { entityId: id }).catch(
                () => undefined,
              )
            )?.boundsM;
            if (
              !q ||
              !b ||
              ![b.minLo, b.maxHi].every(
                (a) =>
                  Array.isArray(a) &&
                  a.length === 3 &&
                  a.every(Number.isFinite),
              )
            )
              return;
            q.box = { lo: b.minLo, hi: b.maxHi };
            q.boxExact =
              b.method === "analytic_numeric" ||
              (b.method === "certified_interval" &&
                b.minHi?.every(
                  (x: number, j: number) =>
                    x - b.minLo[j] < 1e-9 && b.maxHi[j] - b.maxLo[j] < 1e-9,
                ));
          }),
        );
      }
      return map;
    }
    void load(session, view)
      .catch(() => new Map())
      .then((map) => {
        if (live) set({ view, map });
      });
    return () => {
      live = false;
    };
  }, [session, view]);
  return data?.view === view ? data?.map : undefined;
}
