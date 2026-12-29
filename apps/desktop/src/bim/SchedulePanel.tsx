import { useState, useMemo } from "react";
import { categories, chinese, type Item, type Level } from "./index";
import { useQuantities, type Source } from "./exactSchedule";
import { details, exportRows, type Mode } from "./details";
import { download } from "./compare";
export function SchedulePanel({
  tool,
  zh,
  levels,
}: {
  tool: Source & { select: (items: Item[]) => void };
  zh: boolean;
  levels: Level[];
}) {
  const t = (en: string, cn: string) => (zh ? cn : en);
  const [mode, change] = useState<Mode>("summary"),
    [selected, set] = useState<Item[]>();
  const map = useQuantities(tool);
  const rows = useMemo(
    () => (map ? details(levels, mode, map) : []),
    [levels, mode, map],
  );
  const source = (s: string) =>
    s === "Exact" ? t("Exact", "精确") : t("Est.", "估算");
  return (
    <>
      <div className="bim-row bim-detail">
        {(["summary", "openings", "structure"] as const).map((m, j) => (
          <button
            type="button"
            aria-pressed={m === mode}
            key={m}
            onClick={() => change(m)}
          >
            {
              [
                t("All", "汇总"),
                t("Doors + windows", "门窗表"),
                t("Structure", "结构表"),
              ][j]
            }
          </button>
        ))}
        <button
          type="button"
          disabled={!rows.length}
          onClick={() => download("BIM-" + mode + ".csv", exportRows(rows))}
        >
          CSV
        </button>
      </div>
      <small>
        {!map
          ? t("Reading kernel…", "读取内核中…")
          : !rows.length
            ? t("No items", "无构件")
            : t("Exact / Est. · mm, m², m³", "精确 / 估算 · mm、m²、m³")}
      </small>
      <div className="bim-schedule">
        {rows.map(({ items, values: v, spec: s }, i) => (
          <button
            type="button"
            key={i}
            aria-pressed={selected === items}
            onClick={() => {
              set(items);
              tool.select(items);
            }}
          >
            <span>
              {v.storey} ·{" "}
              {s?.kind === "CurtainWall"
                ? t("Curtain wall", "幕墙")
                : zh
                  ? chinese[categories.indexOf(v.category)]
                  : v.category}{" "}
              <b>× {v.count}</b>
            </span>
            {s && (
              <small>
                {s.thicknessMm != null
                  ? "t " + s.thicknessMm
                  : (s.widthMm ?? "—") + " × " + (s.heightMm ?? "—")}{" "}
                mm · {source(s.dimensionSource)}
              </small>
            )}
            {s && mode === "openings" && (
              <small>
                {t("Base", "底标高")} {s.baseMm ?? "—"} · {t("Sill", "窗台高")}{" "}
                {s.sillMm ?? "—"} mm
              </small>
            )}
            <small>
              {v.areaM2 ?? "—"} m² {source(v.areaSource)} · {v.volumeM3 ?? "—"}{" "}
              m³ {source(v.volumeSource)}
            </small>
            {mode === "summary" && (
              <small>
                Z {v.minZM ?? "—"} → {v.maxZM ?? "—"} m {source(v.boundsSource)}{" "}
                {v.missing > 0 && "? " + v.missing}
              </small>
            )}
          </button>
        ))}
      </div>
    </>
  );
}
