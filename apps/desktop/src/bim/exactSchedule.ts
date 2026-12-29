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
  if (Number.isFinite(m.value)) return m.value;
  if (m.lower != null && m.upper != null) return (m.lower + m.upper) / 2;
}
function exact(m: QuantityMetric) {
  return (
    m.method === "analytic_numeric" ||
    (m.method === "certified_interval" &&
      m.lower != null &&
      m.upper != null &&
      Math.abs(m.upper - m.lower) < 1e-9)
  );
}
export function aggregate(rows: QuantityRow[]) {
  const map: Measures = new Map();
  for (const row of rows) {
    if (row.kind !== "body") continue;
    const id = row.instancePath[0] ?? row.entityId ?? row.rootId;
    const { areaM2: a, volumeM3: v } = row.metrics;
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
    q.areaExact &&= exact(a);
    q.volumeExact &&= exact(v);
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
      const map = aggregate(report.rows);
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
