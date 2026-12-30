import { localized } from "./labels";
import { useState } from "react";
import { ARCH_MATERIALS } from "../rhino/arch";
import { textures, textureById } from "../materials/textures";
import { useWorkspace, type Workspace } from "./workspace";

export function FinishEditor({
  w,
  instance,
  initial = -1,
  zh = true,
}: {
  w: Workspace;
  instance: string;
  initial?: number;
  zh?: boolean;
}) {
  useWorkspace(w);
  const [zone, choose] = useState(initial);
  const [all, share] = useState(false);
  const i = w.instances.find((m) => m.key === instance);
  if (!i) return null;
  const zones = w.models.get(i.id)?.zones ?? [];
  const value = zone === -1 ? (i.finish ?? i.color) : i.zones?.[zone];
  const paint = (v: string) => w.paint(instance, zone, v, all);
  const color = (v?: string) =>
    v?.startsWith("#") ? v : (ARCH_MATERIALS.find((m) => m.id === v)?.color ?? textureById(v)?.color);
  const count = w.instances.filter((m) => m.family === i.family && m.id === i.id).length;
  return (
    <div style={{ display: "grid", gap: 6, minWidth: 0 }}>
      <select
        style={{ width: "100%" }}
        aria-label={zh ? "材质分区" : "Material zone"}
        value={zone}
        onChange={(e) => {
          const next = Number(e.target.value);
          if (Number.isFinite(next)) choose(next);
        }}
      >
        <option value={-1}>{zh ? "整件 · 保留分区覆盖" : "Whole · retain overrides"}</option>
        {zones.map((z, j) => (
          <option key={j} value={j}>
            {j + 1} · {localized(z.label, zh)} {i.zones?.[j] ? "●" : ""}
          </option>
        ))}
      </select>
      <div style={{ display: "flex", gap: 6 }}>
        <input
          type="color"
          style={{ width: 34 }}
          aria-label={zh ? "分区颜色" : "Zone color"}
          value={(() => {
            const candidate = color(value) ?? color(i.finish) ?? i.color ?? zones[zone]?.color ?? "#cccccc";
            return /^#[0-9a-f]{6}$/i.test(candidate) ? candidate : "#cccccc";
          })()}
          onChange={(e) => paint(e.target.value)}
        />
        <select
          style={{ minWidth: 0, flex: 1 }}
          aria-label={zh ? "单件材质" : "Instance finish"}
          value={value ?? ""}
          onChange={(e) => paint(e.target.value)}
        >
          <option value="">{zone === -1 ? (zh ? "原材质" : "Original") : zh ? "继承整件" : "Inherit"}</option>
          {value?.startsWith("#") && <option value={value}>{value}</option>}
          <optgroup label={zh ? "建筑材质" : "Architectural"}>
            {ARCH_MATERIALS.map((m) => (
              <option key={m.id} value={m.id}>
                {zh ? m.nameZh : m.name}
              </option>
            ))}
          </optgroup>
          <optgroup label="Poly Haven">
            {textures.map((m) => (
              <option key={m.id} value={m.id}>
                {zh ? m.zh : m.name}
              </option>
            ))}
          </optgroup>
        </select>
      </div>
      {count > 1 && (
        <label style={{ display: "flex", alignItems: "center", gap: 5, margin: 0 }}>
          <input
            style={{ flex: "0 0 14px" }}
            type="checkbox"
            checked={all}
            onChange={(e) => share(e.target.checked)}
          />
          {zh ? "同步修改同款" : "Apply to family"} ({count})
        </label>
      )}
    </div>
  );
}
