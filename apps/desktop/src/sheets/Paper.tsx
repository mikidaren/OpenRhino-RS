import { size, type Page, type Book } from "./model";
import type { ReactNode } from "react";
export function Paper({
  book,
  p,
  north,
  zh,
  children,
}: {
  book: Book;
  p: Page;
  north: number;
  zh: boolean;
  children?: ReactNode;
}) {
  const [w, h] = size(p),
    x = w - 170,
    y = h - 42;
  const labels = zh
    ? ["项目名称", "图名", "图号", "比例", "版本", "日期", "设计者"]
    : ["PROJECT", "DRAWING", "NO.", "SCALE", "REV.", "DATE", "DESIGNER"];
  const safeScale =
    typeof p?.scale === "number" && Number.isFinite(p.scale) && p.scale > 0
      ? p.scale
      : 100;
  const values = [
    book?.project ?? "",
    p?.name ?? "",
    p?.no ?? "",
    "1:" + safeScale,
    p?.revision ?? "",
    p?.date ?? "",
    p?.designer ?? "",
  ];
  const step =
    (1000 *
      (safeScale === 500
        ? 5
        : safeScale === 200
          ? 2
          : safeScale === 50
            ? 0.5
            : 1)) /
    safeScale;
  return (
    <>
      <rect width={w} height={h} fill="white" />
      <g fill="none" stroke="#202327" strokeWidth=".32">
        <rect x="10" y="10" width={w - 20} height={h - 20} strokeWidth=".6" />
        <path
          d={`M10 ${y}H${w - 10} M${x} ${y}v32 m0 -21h160 m-160 11h160 M${x + 110} ${y}v22 M${x + 35} ${y + 22}v10 m35 0v-10 m43 0v10`}
        />
      </g>
      <g fill="#202327" fontFamily="Arial, Microsoft YaHei, sans-serif">
        {[
          [0, 0, 108],
          [0, 11, 108],
          [110, 0, 48],
          [0, 22, 33],
          [35, 22, 33],
          [70, 22, 41],
          [113, 22, 45],
        ].map(([dx, dy, width], i) => (
          <g key={i} transform={`translate(${x + dx + 2} ${y + dy})`}>
            <text y="3.4" fontSize="2.3" fill="#595959">
              {labels[i]}
            </text>
            <text
              y={i === 2 ? 15 : 8.4}
              fontSize={i === 2 ? 6 : 3.8}
              fontWeight={i < 3 ? 600 : 400}
              {...(((values[i] ?? "").length) * (i === 2 ? 6 : 4) > width
                ? { textLength: width - 2, lengthAdjust: "spacingAndGlyphs" }
                : {})}
            >
              {values[i]}
            </text>
          </g>
        ))}
        <g transform={`translate(14 ${h - 24})`} fontSize="3">
          {[0, 1, 2].map((i) => (
            <rect
              key={i}
              x={(i * step) / 2}
              width={step / 2}
              height="2"
              fill={i % 2 ? "white" : "#202327"}
              stroke="#202327"
              strokeWidth=".25"
            />
          ))}
          <text y="6">0</text>
          <text y="6" x={step * 1.5} textAnchor="end">
            {(1.5 * step * safeScale) / 1000} m
          </text>
        </g>
        <g transform={`translate(${w - 28} 28) rotate(${Number.isFinite(north) ? north : 0})`}>
          <circle r="9" fill="none" stroke="#202327" strokeWidth=".3" />
          <path d="M0 -9L3 6L0 3L-3 6Z" />
          <text textAnchor="middle" y="-11" fontSize="4">
            N
          </text>
        </g>
      </g>
      {children}
    </>
  );
}
