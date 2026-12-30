import { useState } from "react";
import type { Motion } from "./motion";

export function MotionPanel({
  zh,
  busy,
  views,
  solar,
  body,
  run,
  quality,
}: {
  zh: boolean;
  busy: boolean;
  views: number;
  solar: boolean;
  body?: string;
  run: (m: Motion) => void;
  quality: string;
}) {
  const [kind, mode] = useState<Motion["kind"]>("turn");
  const [fps, rate] = useState(24);
  const [frames, count] = useState(120);
  const [webm, video] = useState(false);
  const t = (cn: string, en: string) => (zh ? cn : en);
  const hint =
    kind === "tour" && views < 2
      ? t("请在上方勾选至少两个机位", "Select at least two views above")
      : kind === "day" && !solar
        ? t("请在光照中开启物理日照", "Enable physical sun in Lighting")
        : "";
  return (
    <details>
      <summary>{t("动画导出", "Animation")}</summary>
      <fieldset disabled={busy} className="tr-motion">
        <select
          aria-label={t("动画类型", "Animation type")}
          value={kind}
          onChange={(e) => mode(e.target.value as Motion["kind"])}
        >
          <option value="turn">
            {body ? t("选中物体转盘", "Orbit picked object") : t("场景转盘", "Orbit scene")} · 360°
          </option>
          <option value="tour">
            {t("勾选机位漫游", "Selected camera path")} · {views}
          </option>
          <option value="day">{t("日照延时", "Sun study")} · 07:00–18:30</option>
        </select>
        <label>
          FPS{" "}
          <select value={fps} onChange={(e) => rate(+e.target.value)}>
            {[15, 24, 30].map((n) => (
              <option key={n}>{n}</option>
            ))}
          </select>
        </label>
        <label>
          {t("总帧数", "Frames")}{" "}
          <input
            type="number"
            min="2"
            step="1"
            value={frames || ""}
            onChange={(e) => {
              const next = +e.target.value;
              if (Number.isFinite(next)) count(next);
            }}
          />{" "}
          · {fps > 0 && Number.isFinite(frames / fps) ? (frames / fps).toFixed(2) : "0.00"} s
        </label>
        <select
          aria-label={t("动画格式", "Animation format")}
          value={+webm}
          onChange={(e) => video(e.target.value === "1")}
        >
          <option value="0">PNG ZIP</option>
          <option value="1">WebM</option>
        </select>
        <button
          type="button"
          disabled={!!hint || frames < 2 || !Number.isInteger(frames) || !Number.isFinite(fps) || fps <= 0}
          onClick={() => run({ kind, frames, fps, webm })}
        >
          {t("导出动画", "Export animation")} · {quality}
        </button>
        <small>{hint || t("沿用当前画幅、表现模式与边线", "Uses current framing, style and outlines")}</small>
      </fieldset>
    </details>
  );
}
