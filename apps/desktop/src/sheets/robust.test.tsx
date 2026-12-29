import { describe, it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { page, drag, fit, size, validBook } from "./model";
import { Paper } from "./Paper";
import { Studio } from "./Studio";

const p = page(1, true, "2026-12-30");
const b = { x: 20, y: 30, w: 50, h: 30, text: "总图" };

describe("sheets robustness", () => {
  it("size returns finite dims for invalid paper", () => {
    const s = size({ ...p, paper: "ZZZ" as any });
    expect(s).toEqual([0, 0]);
    expect(s.every(Number.isFinite)).toBe(true);
  });
  it("fit clamps NaN inputs to finite values", () => {
    const r = fit(p, { ...b, x: NaN, y: NaN, w: NaN, h: NaN } as any);
    expect(Number.isFinite(r.x)).toBe(true);
    expect(Number.isFinite(r.y)).toBe(true);
    expect(Number.isFinite(r.w)).toBe(true);
    expect(Number.isFinite(r.h)).toBe(true);
    expect(r.w).toBeGreaterThanOrEqual(12);
    expect(r.h).toBeGreaterThanOrEqual(10);
  });
  it("drag handles NaN deltas without producing NaN", () => {
    const r = drag(p, 0, b, NaN, NaN, true);
    expect(Object.values(r).every((v) => (typeof v === "number" ? Number.isFinite(v) : true))).toBe(true);
  });
  it("validBook rejects malformed pages", () => {
    expect(validBook({ project: "x", pages: [] })).toBe(false);
    expect(validBook({ project: "x", pages: [{ ...p, paper: "constructor" as any }] })).toBe(false);
    expect(validBook({ project: 5, pages: [p] } as any)).toBe(false);
    expect(validBook(null)).toBe(false);
  });
  it("Paper renders finite output for zero scale", () => {
    const html = renderToStaticMarkup(<svg><Paper p={{ ...p, scale: 0 }} book={{ project: "P", pages: [p] }} zh north={0} /></svg>);
    expect(html).not.toContain("NaN");
    expect(html).toContain("rotate(0)");
  });
  it("Studio renders without crashing for invalid album", () => {
    const html = renderToStaticMarkup(
      <Studio sheet={{ paperSize: "A4", project: "P", scale: "1:100", date: "2026-01-01", drawingNo: "A-1", details: [] } as any} write={() => {}} zh={false} north={0} close={() => {}} legacy={() => {}} />,
    );
    expect(typeof html).toBe("string");
  });
  it("Studio renders without crashing for empty pages album", () => {
    const html = renderToStaticMarkup(
      <Studio sheet={{ paperSize: "A4", project: "P", scale: "1:100", date: "2026-01-01", drawingNo: "A-1", details: [], album: { project: "P", pages: [] } } as any} write={() => {}} zh={false} north={0} close={() => {}} legacy={() => {}} />,
    );
    expect(html).toContain('role="dialog"');
    expect(html).not.toContain("NaN");
  });
});