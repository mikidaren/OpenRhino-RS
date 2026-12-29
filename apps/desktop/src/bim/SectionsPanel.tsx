import { useMemo, useState } from "react";
import { categories, chinese, type Level } from "./index";
import { csv, download } from "./compare";
import { schedule } from "./schedule";
import { palette, type useSections } from "./useSections";
export function SectionsPanel({
  levels,
  tool,
  zh,
  show,
  switchTab,
  lint,
  openLint,
}: {
  levels: Level[];
  tool: ReturnType<typeof useSections>;
  zh: boolean;
  show: boolean;
  switchTab: (s: boolean) => void;
  lint: boolean;
  openLint: () => void;
}) {
  const t = (en: string, cn: string) => (zh ? cn : en);
  const rows = useMemo(() => (show ? schedule(levels) : []), [show, levels]);
  const [selected, set] = useState(-1);
  const [empty, warn] = useState(false);
  return (
    <div className="bim-tools">
      <div className="bim-row">
        <button
          type="button"
          aria-pressed={!show && !lint}
          onClick={() => switchTab(false)}
        >
          {t("Tree", "构件")}
        </button>
        <button
          type="button"
          aria-pressed={show}
          onClick={() => switchTab(true)}
        >
          {t("Schedule", "工程量")}
        </button>
        <button type="button" aria-pressed={lint} onClick={openLint}>
          {t("Lint", "体检")}
        </button>
        <button
          type="button"
          aria-pressed={tool.colors}
          onClick={() => tool.paint(!tool.colors)}
        >
          {tool.colors ? t("Restore", "原材质") : t("By class", "分类着色")}
        </button>
      </div>
      {tool.enabled && (
        <>
          <div className="bim-row bim-poche">
            <button
              type="button"
              aria-pressed={tool.filled}
              onClick={() => tool.toggle(!tool.filled)}
            >
              {t("Cap", "封口")}
            </button>
            <button
              type="button"
              disabled={!tool.filled}
              onClick={() => tool.style(!tool.light)}
            >
              {tool.light ? t("Light", "浅色") : t("Dark", "深色")}
            </button>
            {(["svg", "dxf"] as const).map((f) => (
              <button type="button" key={f} onClick={() => warn(!tool.save(f))}>
                {f.toUpperCase()}
              </button>
            ))}
          </div>
          {empty && <small>{t("No visible edges", "无可见轮廓")}</small>}
        </>
      )}
      {tool.height != null && (
        <button type="button" className="bim-reset" onClick={() => tool.cut()}>
          {t("Close cut", "关闭剖切")} · {tool.height} m ×
        </button>
      )}
      {tool.colors && (
        <details open>
          <summary>{t("Legend", "类别图例")}</summary>
          <div className="bim-legend">
            {categories.slice(0, 8).map((c, i) => (
              <span key={c}>
                <i style={{ background: palette[c] }} />
                {zh ? chinese[i] : c}
              </span>
            ))}
          </div>
        </details>
      )}
      {show && (
        <>
          <div className="bim-row">
            <small>
              {t("Estimated · m² / m³ / Z m", "估算 · m² / m³ / 标高 m")}
            </small>
            <button
              type="button"
              onClick={() =>
                download("BIM-schedule.csv", csv(rows.map((r) => r.values)))
              }
            >
              CSV
            </button>
          </div>
          <div className="bim-schedule">
            {rows.map(({ items, values: v }, i) => (
              <button
                type="button"
                key={i}
                aria-pressed={selected === i}
                onClick={() => {
                  set(i);
                  tool.select(items);
                }}
              >
                <span>
                  {v.storey} ·{" "}
                  {zh ? chinese[categories.indexOf(v.category)] : v.category}{" "}
                  <b>× {v.count}</b>
                </span>
                <small>
                  {v.areaM2 ?? "—"} m² · {v.volumeM3 ?? "—"} m³
                </small>
                <small>
                  Z {v.minZM ?? "—"} … {v.maxZM ?? "—"} m{" "}
                  {v.missing > 0 && "⚠ " + v.missing}
                </small>
              </button>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
