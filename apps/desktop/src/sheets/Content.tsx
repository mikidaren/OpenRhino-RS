import { useMemo } from "react";
import {DimensionSheetBlock} from "./DimensionSheetBlock";
import type {DraftingAnnotation} from "../viewport/drafting";
import type {DimensionStyle} from "../viewport/dimensionStyle";
import type { Block, Page } from "./model";
import { buildIndex, categories, chinese } from "../bim";
import {
  useQuantities,
  type Source,
  type Measures,
} from "../bim/exactSchedule";
import { details, type Mode } from "../bim/details";
import { panels } from "../bim/sectionCap";
import { drawing } from "../bim/sectionExport";
import type { ClippingPlaneConfig } from "../viewport/controlPoints";

export type Inputs = Source & {
  annotations?:readonly DraftingAnnotation[];
  dimensionStyle?:DimensionStyle;
  view?: Parameters<typeof buildIndex>[0];
  labels: Parameters<typeof buildIndex>[1];
  plane: ClippingPlaneConfig;
  capture: { current: ((url: string) => void) | null };
  request: () => void;
};
export function useData(
  source: Inputs | undefined,
  pages: Page[],
  zh: boolean,
) {
  const index = useMemo(
    () => (source?.view ? buildIndex(source.view, source.labels) : undefined),
    [source?.view, source?.labels],
  );
  const need = pages.some((p) =>
    p.blocks.some(
      (b) =>
        b.content && ["structure", "summary", "openings"].includes(b.content),
    ),
  );
  const map = useQuantities(need && source ? source : {});
  return useMemo(
    () => ({
      index,
      map,...(source?.annotations?{annotations:source.annotations}:{}),...(source?.dimensionStyle?{dimensionStyle:source.dimensionStyle}:{}),
      zh,
      loading: need && !!source?.view && !!source.session && !map,
    }),
    [index,map,zh,need,source?.view,source?.session,source?.annotations,source?.dimensionStyle],
  );
}
export type Data = ReturnType<typeof useData>;
function section(index: Data["index"], plane: Block["plane"]) {
  if (!index || !plane) return;
  const xml = drawing(
    panels(index.items.values(), { enabled: true, ...plane }, new Set(), true),
    "",
    "svg",
    false,
  );
  if (!xml) return;
  const doc = new DOMParser().parseFromString(xml, "image/svg+xml");
  const [x, y, w, h] = doc.documentElement
    .getAttribute("viewBox")!
    .split(" ")
    .map(Number);
  return {
    x,
    y,
    w,
    h,
    paths: Array.from(doc.querySelectorAll("path"), (p) => ({
      d: p.getAttribute("d")!,
      fill: p.getAttribute("fill")!,
    })),
  };
}
function Section({ b, data, scale }: { b: Block; data: Data; scale: number }) {
  const line = useMemo(
    () => section(data.index, b.plane),
    [data.index, b.plane],
  );
  const s = b.scale ?? scale;
  if (!line)
    return (
      <text y="6" fontSize="3">
        {data.zh ? "无剖切几何" : "Empty section"}
      </text>
    );
  const bar = s === 500 ? 10 : s === 200 ? 5 : s === 100 ? 2 : 1;
  return (
    <>
      <g
        transform={`translate(${b.w / 2} ${(b.h - 9) / 2}) scale(${1 / s}) translate(${-line.x - line.w / 2} ${-line.y - line.h / 2})`}
        stroke="#242628"
        strokeLinejoin="round"
      >
        {line.paths.map(({ d, fill }, i) => (
          <path
            key={i}
            d={d}
            fill={fill}
            fillRule="evenodd"
            strokeWidth={s * (fill === "none" ? 0.13 : 0.42)}
          />
        ))}
      </g>
      <rect y={b.h - 9} width={b.w} height={9} fill="white" />
      <text x="2" y={b.h - 3} fontSize="3.5">
        {b.text}　1:{s}
      </text>
      <rect x={b.w - 36} y={b.h - 5} width={(1000 * bar) / s} height="1" />
      <text x={b.w - 1} y={b.h - 3} fontSize="3" textAnchor="end">
        {bar} m
      </text>
    </>
  );
}
export function table(
  levels: Parameters<typeof details>[0],
  mode: Mode,
  map: Measures,
  zh: boolean,
) {
  const head = zh
    ? ["楼层", "类型", "规格 mm", "数量", "窗台 mm", "面积 m²", "体积 m³"]
    : ["Level", "Class", "Size mm", "Qty", "Sill mm", "Area m²", "Vol m³"];
  const rows = details(levels, mode, map).map(({ values: v, spec: s }) => {
    const fmt = (n: number | null, source: string) =>
      n == null ? "—" : (source === "Exact" ? "" : "≈") + Number(n.toFixed(4));
    const name = zh ? chinese[categories.indexOf(v.category)] : v.category;
    return [
      v.storey,
      s?.kind === "CurtainWall" ? (zh ? "幕墙" : "Curtain wall") : name,
      s
        ? (s.dimensionSource === "Exact" ? "" : "≈") +
          (s.thicknessMm != null
            ? "t " + s.thicknessMm
            : [s.widthMm ?? "—", s.heightMm ?? "—"].join(" × "))
        : "—",
      String(v.count),
      s ? fmt(s.sillMm, s.dimensionSource) : "—",
      fmt(v.areaM2, v.areaSource),
      fmt(v.volumeM3, v.volumeSource),
    ];
  });
  const cols =
    mode === "openings"
      ? [0, 1, 2, 3, 4]
      : mode === "summary"
        ? [0, 1, 3, 5, 6]
        : [0, 1, 2, 3, 5, 6];
  return [head, ...rows].map((row) => cols.map((i) => row[i]));
}
function Table({ b, data, mode }: { b: Block; data: Data; mode: Mode }) {
  const rows = useMemo(
    () => table(data.index?.levels ?? [], mode, data.map ?? new Map(), data.zh),
    [data, mode],
  );
  const start = b.offset ?? 0,
    count = Math.max(0, Math.floor((b.h - 21) / 6));
  const shown = [rows[0], ...rows.slice(start + 1, start + 1 + count)];
  const cell = b.w / rows[0].length;
  return (
    <>
      <text x="1" y="5" fontSize="4" fontWeight="600">
        {b.text}
      </text>
      <rect y="8" width={b.w} height="6" fill="#e9ebed" />
      {shown.map((row, i) => (
        <g key={i} transform={`translate(0 ${8 + i * 6})`}>
          <path stroke="#555" strokeWidth=".16" d={`M0 6H${b.w}`} />
          {row.map((v, j) => (
            <text
              key={j}
              x={cell * j + 1}
              y="4.4"
              fontSize="3"
              {...(v.length * 3 > cell - 2
                ? { textLength: cell - 2, lengthAdjust: "spacingAndGlyphs" }
                : {})}
            >
              {v}
            </text>
          ))}
        </g>
      ))}
      <text x="1" y={b.h - 1} fontSize="2.7">
        {data.loading
          ? "…"
          : (shown.length > 1
              ? start + 1 + "–" + (start + shown.length - 1)
              : "0") +
            " / " +
            (rows.length - 1) +
            (data.zh ? "　≈ 估算" : "　≈ Est.")}
      </text>
    </>
  );
}
export function Content({
  b,
  data,
  scale,
}: {
  b: Block;
  data: Data;
  scale: number;
}) {
  let body;
  switch (b.content) {
    case "image":
      body = b.image ? (
        <image
          width={b.w}
          height={b.h}
          href={b.image}
          preserveAspectRatio="xMidYMid meet"
        />
      ) : null;
      break;
    case "dimension":
      body=<DimensionSheetBlock b={b} scale={scale} annotations={data.annotations} style={data.dimensionStyle} zh={data.zh}/>;break;
    case "section":
      body = <Section b={b} data={data} scale={scale} />;
      break;
    case "summary":
    case "structure":
    case "openings":
      body = <Table b={b} mode={b.content} data={data} />;
      break;
    default:
      body = b.text.split("\n").map((s, i) => (
        <text key={i} x="2" y={6 + i * 5} fontSize="3.6">
          {s}
        </text>
      ));
  }
  return (
    <svg width={b.w} height={b.h} fill="#222" overflow="hidden">
      {body}
    </svg>
  );
}
