import { useRef } from "react";
import { csv, download } from "./compare";
import { categories, chinese } from "./index";
import { neutral, added, removed } from "./overlay";
import type { useCompare } from "./useCompare";
export function Compare({
  tool,
  zh,
}: {
  tool: ReturnType<typeof useCompare>;
  zh: boolean;
}) {
  const input = useRef<HTMLInputElement>(null);
  const t = (en: string, cn: string) => (zh ? cn : en);
  const rows = tool.rows;
  return (
    <div className="bim-compare">
      <input
        hidden
        type="file"
        accept=".ifc"
        ref={input}
        onChange={(e) => {
          const file = e.target.files?.[0];
          if (file) void tool.open(file);
          e.target.value = "";
        }}
      />
      <div className="bim-row">
        <button type="button" onClick={() => input.current?.click()}>
          {t("Compare IFC", "对比 IFC")}
        </button>
        {rows && (
          <button
            type="button"
            aria-pressed={tool.enabled}
            onClick={() => tool.enable(!tool.enabled)}
          >
            {tool.enabled ? t("Hide", "暂停") : t("Resume", "叠加")}
          </button>
        )}
        {(rows || tool.status) && (
          <button type="button" onClick={tool.clear}>
            {t("Clear", "清除")}
          </button>
        )}
      </div>
      {tool.status && <small role="status">{tool.status}</small>}
      {rows && (
        <>
          <small>{tool.name}</small>
          <div className="bim-row">
            {[neutral, added, removed].map((color, i) => (
              <small key={color} style={{ color }}>
                {
                  (zh ? ["吻合", "当前", "参照"] : ["Match", "Current", "Ref"])[
                    i
                  ]
                }
              </small>
            ))}
            <input
              type="range"
              aria-label={t("Opacity", "不透明度")}
              min=".15"
              max="1"
              step=".01"
              value={tool.opacity}
              onChange={(e) => tool.fade(+e.target.value)}
            />
          </div>
          <div className="bim-row">
            <small>{t("Current − ref · 50 mm", "当前 − 参照 · 50 mm")}</small>
            <button
              type="button"
              onClick={() =>
                download(
                  "BIM-diff.json",
                  JSON.stringify({ toleranceMm: 50, rows }, null, 2),
                )
              }
            >
              JSON
            </button>
            <button
              type="button"
              onClick={() => download("BIM-diff.csv", csv(rows))}
            >
              CSV
            </button>
          </div>
          <div className="bim-table">
            <table>
              <thead>
                <tr>
                  {(zh
                    ? ["楼层", "类别", "Δ件", "ΔZ mm", "吻合%"]
                    : ["Level", "Class", "ΔN", "ΔZ mm", "Fit %"]
                  ).map((h) => (
                    <th key={h}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((r, i) => (
                  <tr key={i}>
                    <td>{r.storey}</td>
                    <td>
                      {zh
                        ? chinese[categories.indexOf(r.category)]
                        : r.category}
                    </td>
                    <td title={r.current + " / " + r.reference}>{r.delta}</td>
                    <td
                      style={{
                        color:
                          Math.abs(r.medianZmm ?? 0) >= 50
                            ? removed
                            : undefined,
                      }}
                    >
                      {r.medianZmm ?? "—"}
                    </td>
                    <td>{r.matchPercent}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </div>
  );
}
