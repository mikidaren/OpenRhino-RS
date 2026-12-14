import type { selectionElevation } from "./selectedElevation";
import type { measureOutline, measureCourtyard } from "./selectedOutline";

type Reading =
  | NonNullable<ReturnType<typeof selectionElevation>>
  | NonNullable<ReturnType<typeof measureOutline>>
  | NonNullable<ReturnType<typeof measureCourtyard>>;

const n = (v: number) => Number(v.toPrecision(10));

export function reviewLines(r: Reading, zh: boolean): string[] {
  if ("bottom" in r) return [
    zh ? `${r.count} 个网格标高 · 本地只读` : `Mesh elevation (${r.count}) · Local read-only`,
    `${zh ? "底" : "Bottom"} Z ${r.bottom} m · ${zh ? "顶" : "Top"} Z ${r.top} m · ${r.count > 1 ? (zh ? "总高差" : "Z span") : zh ? "高度" : "Height"} ${Number(r.height.toPrecision(12))} m`,
    zh ? "仅为已提交网格的世界 Z 范围，不推算地坪或容积率。" : "Committed mesh world Z bounds only. No grade or FAR inferred.",
  ];
  // Imported arcs can arrive as ordinary polylines with no surviving arc metadata.
  const basis = zh ? "按当前折线边界计算。若导入时弧线已转为折线，结果仅近似原图。"
    : "Measured on current polylines. If imported arcs were sampled, results only approximate the original.";
  if ("net" in r) return [
    zh ? "内圈扣除试算 · 本地只读" : "Opening scenario · Local read-only",
    `${zh ? "扣后面积" : "Remaining area"} ${n(r.net)} m² · Z ${n(r.z)} m`,
    `${zh ? "外圈" : "Outer"} ${n(r.outer)} m² − ${zh ? "内圈" : "Inner"} ${n(r.hole)} m²`,
    basis,
    zh ? "仅将所选内圈视作洞口，非建筑面积。" : "Only the selected inner ring is treated as a void. Not gross floor area.",
  ];
  return [
    zh ? "轮廓核查 · 本地只读" : "Outline · Local read-only",
    `${n(r.area)} m² · Z ${n(r.z)} m`,
    `${zh ? "周长" : "Perimeter"} ${n(r.perimeter)} m`,
    `${zh ? "世界坐标跨度" : "World spans"} X ${n(r.spanX)} m · Y ${n(r.spanY)} m`,
    basis,
    zh ? "未扣洞口，非建筑面积。" : "No holes deducted. Not gross floor area.",
  ];
}

type Source = { id?: string; name?: string; layer?: string };

// Only local labels and IDs; never serialize geometry or provider configuration.
export function reviewSources(objects: readonly Source[], zh: boolean, rings = false): string[] {
  const clean = (s?: string) => s?.replace(/[\r\n\t\u2028\u2029]+/g, " ").trim();
  return objects.map((obj, i) => {
    const label = rings ? (i === 0 ? (zh ? "外圈" : "Outer") : (zh ? "内圈" : "Inner"))
      : (zh ? "来源" : "Source") + (objects.length > 1 ? " " + (i + 1) : "");
    const layer = clean(obj.layer);
    return [label, clean(obj.name), layer && (zh ? "图层 " : "Layer ") + layer,
      "ID " + (clean(obj.id) || (zh ? "未提供" : "unavailable"))].filter(Boolean).join(" · ");
  });
}
