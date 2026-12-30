import { useState } from "react";
import { categories, chinese, type Level } from "./index";
import { SchedulePanel } from "./SchedulePanel";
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
  tool: ReturnType<typeof useSections> & import("./exactSchedule").Source;
  zh: boolean;
  show: boolean;
  switchTab: (s: boolean) => void;
  lint: boolean;
  openLint: () => void;
}) {
  const t = (en: string, cn: string) => (zh ? cn : en);
  const [empty, warn] = useState(false);
  const safeTool = (tool ?? {}) as ReturnType<typeof useSections>;
  const safeLevels = Array.isArray(levels) ? levels : [];
  return (
    <div className="bim-tools">
      <div className="bim-row">
        <button
          type="button"
          aria-pressed={!show && !lint}
          onClick={() => switchTab?.(false)}
        >
          {t("Tree", "构件")}
        </button>
        <button
          type="button"
          aria-pressed={!!show}
          onClick={() => switchTab?.(true)}
        >
          {t("Schedule", "工程量")}
        </button>
        <button type="button" aria-pressed={!!lint} onClick={() => openLint?.()}>
          {t("Lint", "体检")}
        </button>
        <button
          type="button"
          aria-pressed={!!safeTool.colors}
          onClick={() => safeTool.paint?.(!safeTool.colors)}
        >
          {safeTool.colors ? t("Restore", "原材质") : t("By class", "分类着色")}
        </button>
      </div>
      {safeTool.enabled && (
        <>
          <div className="bim-row bim-poche">
            <button
              type="button"
              aria-pressed={!!safeTool.filled}
              onClick={() => safeTool.toggle?.(!safeTool.filled)}
            >
              {t("Cap", "封口")}
            </button>
            <button
              type="button"
              disabled={!safeTool.filled}
              onClick={() => safeTool.style?.(!safeTool.light)}
            >
              {safeTool.light ? t("Light", "浅色") : t("Dark", "深色")}
            </button>
            {(["svg", "dxf"] as const).map((f) => (
              <button
                type="button"
                key={f}
                onClick={() => warn(!safeTool.save?.(f))}
              >
                {f.toUpperCase()}
              </button>
            ))}
          </div>
          {empty && <small>{t("No visible edges", "无可见轮廓")}</small>}
        </>
      )}
      {Number.isFinite(safeTool.height as number) && (
        <button
          type="button"
          className="bim-reset"
          onClick={() => safeTool.cut?.()}
        >
          {t("Close cut", "关闭剖切")} · {safeTool.height} m ×
        </button>
      )}
      {safeTool.colors && (
        <details open>
          <summary>{t("Legend", "类别图例")}</summary>
          <div className="bim-legend">
            {categories.slice(0, 8).map((c, i) => (
              <span key={c}>
                <i style={{ background: (palette as Record<string, string>)[c] }} />
                {zh ? chinese[i] : c}
              </span>
            ))}
          </div>
        </details>
      )}
      {show && (
        <SchedulePanel levels={safeLevels} tool={tool as any} zh={zh} />
      )}
    </div>
  );
}