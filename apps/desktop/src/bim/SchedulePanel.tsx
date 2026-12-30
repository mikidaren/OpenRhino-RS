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
  const map = useQuantities(((tool ?? {}) as unknown) as Source);
  const safeLevels = Array.isArray(levels) ? levels : [];
  const rows = useMemo(
    () => (map ? details(safeLevels, mode, map) : []),
    [safeLevels, mode, map],
  );
  const safeRows = Array.isArray(rows) ? rows : [];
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
          disabled={!safeRows.length}
          onClick={() => download("BIM-" + mode + ".csv", exportRows(safeRows))}
        >
          CSV
        </button>
      </div>
      <small>
        {!map
          ? t("Reading kernel…", "读取内核中…")
          : !safeRows.length
            ? t("No items", "无构件")
            : t("Exact / Est. · mm, m², m³", "精确 / 估算 · mm、m²、m³")}
      </small>
      <div className="bim-schedule">
        {safeRows
          .filter((r) => r && typeof r === "object")
          .map(({ items, values: v, spec: s }, i) => {
            const safeItems = Array.isArray(items) ? items : [];
            const ci =
              categories.indexOf((v as any)?.category as (typeof categories)[number]);
            const catLabel =
              (s as any)?.kind === "CurtainWall"
                ? t("Curtain wall", "幕墙")
                : zh && ci >= 0
                  ? chinese[ci]
                  : ((v as any)?.category ?? "");
            return (
              <button
                type="button"
                key={i}
                aria-pressed={selected === items}
                onClick={() => {
                  set(safeItems);
                  tool?.select?.(safeItems);
                }}
              >
                <span>
                  {(v as any)?.storey ?? ""} · {catLabel}{" "}
                  <b>× {(v as any)?.count ?? ""}</b>
                </span>
                {s && (
                  <small>
                    {(s as any).thicknessMm != null
                      ? "t " + (s as any).thicknessMm
                      : ((s as any).widthMm ?? "—") +
                        " × " +
                        ((s as any).heightMm ?? "—")}{" "}
                    mm · {source((s as any).dimensionSource ?? "")}
                  </small>
                )}
                {s && mode === "openings" && (
                  <small>
                    {t("Base", "底标高")} {(s as any).baseMm ?? "—"} ·{" "}
                    {t("Sill", "窗台高")} {(s as any).sillMm ?? "—"} mm
                  </small>
                )}
                <small>
                  {(v as any)?.areaM2 ?? "—"} m²{" "}
                  {source((v as any)?.areaSource ?? "")} ·{" "}
                  {(v as any)?.volumeM3 ?? "—"} m³{" "}
                  {source((v as any)?.volumeSource ?? "")}
                </small>
                {mode === "summary" && (
                  <small>
                    Z {(v as any)?.minZM ?? "—"} → {(v as any)?.maxZM ?? "—"} m{" "}
                    {source((v as any)?.boundsSource ?? "")}{" "}
                    {(v as any)?.missing > 0 && "? " + (v as any).missing}
                  </small>
                )}
              </button>
            );
          })}
      </div>
    </>
  );
}