import { useEffect, useMemo, useRef, useState } from "react";
import type { Group, LineSegments, LineBasicMaterial, Plane } from "three";
import {
  buildNativeDwgOverlay,
  type NativeDwgOverlay,
} from "../viewport/nativeDwgReferenceOverlay";
import type { NativeTomoAIConversation } from "../components/NativeTomoAIPanel";
import type { DxfCaseDraft } from "../components/NativeTomoAIDxfCase";
import type { Semantic } from "./index";
import type { mountOverlay } from "./overlay";

import "./dxfCaseOverlay.css";
import { stageGhost } from "../app/nativeTomoAiStageProjectionV2";
import type { NativeBatchGhostV2 } from "../viewport/nativeBatchGhostV2";
export function previewCount(ghost?: NativeBatchGhostV2) {
  if (!ghost) return;
  const count = (part: Pick<NativeBatchGhostV2, "bodies" | "graph">) =>
    part.bodies.length +
    (part.graph?.instances.filter((row) => row.owner.kind === "model").length ??
      0);
  const stage = stageGhost(ghost);
  if (!stage) return count(ghost);
  let n = 0;
  for (const part of stage.nativeStage.fragments.values())
    if (part.tint !== "before") n += count(part);
  return n;
}
export type Display = {
  architecture: boolean;
  structure: boolean;
  z: number;
  opacity: number;
  gray: boolean;
};
export const initial: Display = {
  architecture: true,
  structure: true,
  z: 0,
  opacity: 0.65,
  gray: false,
};
export function reference(
  source: NativeDwgOverlay,
  role: "architecture" | "structure",
  unit?: DxfCaseDraft["sharedUnits"],
) {
  const scale = unit
    ? { mm: 0.001, cm: 0.01, m: 1 }[unit]
    : source.display_scale;
  if (source.unitless_display_only && !unit) throw Error("units");
  const handle = buildNativeDwgOverlay(source);
  const g = handle.group;
  g.scale.setScalar(scale / source.display_scale);
  g.position.set(
    source.raw_origin_xy[0] * scale,
    source.raw_origin_xy[1] * scale,
    0,
  );
  const materials = g.children.map((child) => {
    const line = child as LineSegments;
    line.onBeforeRender = () => {};
    const m = line.material as LineBasicMaterial;
    m.transparent = true;
    m.depthWrite = false;
    return m;
  });
  return {
    ...handle,
    update(s: Display) {
      g.visible = s[role] && s.opacity > 0;
      g.position.z = s.z;
      for (const m of materials) {
        m.opacity = s.opacity;
        m.color.set(
          s.gray ? "#80888c" : role === "architecture" ? "#467fa9" : "#d68927",
        );
      }
    },
  };
}
export function Controls({
  draft,
  edit,
  zh,
  floors,
}: {
  floors?: Map<number, string>;
  draft: DxfCaseDraft;
  edit: (p: Partial<DxfCaseDraft>) => void;
  zh: boolean;
}) {
  const s = draft.display ?? initial;
  const change = (p: Partial<Display>) => edit({ display: { ...s, ...p } });
  const t = (en: string, cn: string) => (zh ? cn : en);
  return (
    <div
      className="dxf-case-controls"
      role="group"
      aria-label={t("DXF underlays", "DXF 底图")}
      style={{
        display: "flex",
        alignItems: "center",
        flexWrap: "wrap",
        gap: 4,
        fontSize: 11,
      }}
      onKeyDown={(e) => e.stopPropagation()}
    >
      {(["architecture", "structure"] as const).map((k, i) => (
        <button
          type="button"
          key={k}
          aria-pressed={s[k]}
          style={{
            opacity: s[k] ? 1 : 0.55,
            borderBottom:
              "2px solid " + (s.gray ? "#888" : i ? "#d68927" : "#467fa9"),
          }}
          onClick={() => change({ [k]: !s[k] })}
        >
          {i ? t("Structure", "结构底图") : t("Architecture", "建筑底图")}
        </button>
      ))}
      {!!floors?.size && (
        <select
          aria-label={t("Storey", "楼层")}
          value={floors.has(s.z) ? s.z : ""}
          onChange={(e) => {
            if (e.target.value) change({ z: Number(e.target.value) });
          }}
        >
          <option value="">{t("Custom", "自定")}</option>
          {Array.from(floors)
            .sort(([a], [b]) => a - b)
            .map(([z, name]) => (
              <option key={z} value={z}>
                {name}
              </option>
            ))}
        </select>
      )}
      <label>
        Z{" "}
        <input
          aria-label={t("Floor elevation (m)", "楼层标高 (m)")}
          type="number"
          step="0.1"
          style={{ width: 64 }}
          value={s.z}
          onChange={(e) => {
            const z = e.target.valueAsNumber;
            if (Number.isFinite(z) && Math.abs(z) < 1e6) change({ z });
          }}
        />{" "}
        m
      </label>
      <input
        aria-label={t("Line opacity", "线透明度")}
        style={{ width: 74 }}
        type="range"
        min={0}
        max={100}
        value={Math.round(s.opacity * 100)}
        onChange={(e) => change({ opacity: +e.target.value / 100 })}
      />
      <span>{Math.round(s.opacity * 100)}%</span>
      <button
        type="button"
        aria-pressed={s.gray}
        onClick={() => change({ gray: !s.gray })}
      >
        {s.gray ? t("Color", "区分色") : t("Gray", "灰显")}
      </button>
    </div>
  );
}
type Mount = ReturnType<typeof mountOverlay>;
export function useDxfCaseOverlay(
  c: NativeTomoAIConversation,
  ready: boolean,
  ensure: () => Promise<void>,
  base: Mount | undefined,
  zh: boolean,
  labels?: Map<string, Semantic>,
) {
  const { state, host } = c,
    draft = state.dxfCase;
  const roles = ["architecture", "structure"] as const;
  const [a, b] = roles.map((k) =>
    state.attachments.find(
      (f) =>
        f.id === draft[k === "architecture" ? "architectureId" : "structureId"],
    ),
  );
  const active = c.paired && a && b && a.id !== b.id && !draft.dismissed;
  const key = active
    ? JSON.stringify([a?.id, a?.sha256, b?.id, b?.sha256, draft.sharedUnits])
    : "";
  const port = useRef({ host, ensure, ready, a, b });
  port.current = { host, ensure, ready, a, b };
  const [result, set] = useState<{
    key: string;
    owner: object;
    layers: (NativeDwgOverlay | undefined)[];
  }>();
  useEffect(() => {
    if (!key) {
      set(undefined);
      return;
    }
    let live = true;
    const { host, ensure, ready, a, b } = port.current;
    async function load() {
      if (!ready) await ensure();
      if (!live) return;
      const layers = await Promise.all(
        [a, b].map(
          (f) => f && host?.readDwgOverlay?.(f).catch(() => undefined),
        ),
      );
      if (live) set({ key, owner: state, layers });
    }
    void load().catch(() => {
      if (live) set({ key, owner: state, layers: [] });
    });
    return () => {
      live = false;
    };
  }, [key, state]);
  const current =
    result?.key === key && result.owner === state ? result : undefined;
  const display = draft.display ?? initial;
  const options = useRef(display);
  options.current = display;
  const handles = useMemo(() => new Set<ReturnType<typeof reference>>(), []);
  const [bad, warn] = useState(false);
  const mount = useMemo(() => {
    if (!current || !key) return base;
    return (root: Group) => {
      const other = base?.(root);
      const local: ReturnType<typeof reference>[] = [];
      let failed = false;
      current.layers.forEach((source, i) => {
        if (!source || (source.unitless_display_only && !draft.sharedUnits))
          return;
        try {
          const h = reference(source, roles[i], draft.sharedUnits);
          h.update(options.current);
          root.add(h.group);
          local.push(h);
          handles.add(h);
        } catch {
          failed = true;
        }
      });
      warn(failed);
      return {
        surface: (id: string) => other?.surface(id),
        clip: (planes: Plane[]) => other?.clip(planes),
        dispose() {
          for (const h of local) {
            handles.delete(h);
            h.dispose();
          }
          other?.dispose();
        },
      };
    };
  }, [current, key, base, handles, draft.sharedUnits]);
  useEffect(() => {
    handles.forEach((h) => h.update(display));
  }, [handles, display]);
  const missing =
    current &&
    (!ready ||
      bad ||
      current.layers.length !== 2 ||
      current.layers.some((l) => !l));
  const units = current?.layers.some(
    (l) => l?.unitless_display_only && !draft.sharedUnits,
  );
  const message = !current
    ? zh
      ? "读取底图…"
      : "Loading…"
    : missing
      ? zh
        ? "底图读取不完整"
        : "Missing underlay"
      : units
        ? zh
          ? "请指定共同单位"
          : "Choose units"
        : "";
  const floors = useMemo(() => {
    const m = new Map<number, string>();
    if (key)
      labels?.forEach(({ floor }) => {
        if (floor?.elevation != null) m.set(floor.elevation, floor.name);
      });
    return m;
  }, [key, labels]);
  // One camera fit per pair. Sliders and incoming preview frames never reset it.
  const bounds = useMemo(() => {
    const min: [number, number, number] = [
        Infinity,
        Infinity,
        options.current.z,
      ],
      max: [number, number, number] = [-Infinity, -Infinity, options.current.z];
    for (const l of current?.layers ?? []) {
      if (!l || (l.unitless_display_only && !draft.sharedUnits)) continue;
      const scale = draft.sharedUnits
        ? { mm: 0.001, cm: 0.01, m: 1 }[draft.sharedUnits]
        : l.display_scale;
      for (const i of [0, 1]) {
        min[i] = Math.min(min[i], l.source_bounds_xy[i] * scale);
        max[i] = Math.max(max[i], l.source_bounds_xy[i + 2] * scale);
      }
    }
    if (min.every(Number.isFinite) && max.every(Number.isFinite))
      return { min, max };
  }, [current, draft.sharedUnits]);
  const bar = active ? (
    <div
      className="dxf-case-bar"
      data-drawing={bounds ? "yes" : undefined}
      style={{
        display: "flex",
        gap: 6,
        alignItems: "center",
        padding: "3px 8px",
        background: "var(--panel)",
        flexWrap: "wrap",
      }}
    >
      <Controls floors={floors} draft={draft} edit={c.editDxfCase} zh={zh} />
      <small role="status">{message}</small>
    </div>
  ) : null;
  return { mount, bar, bounds };
}
