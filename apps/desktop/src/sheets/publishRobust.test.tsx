import { it, expect } from "vitest";
import { unzipSync } from "three/examples/jsm/libs/fflate.module.js";
import { archive, Pdf } from "./archive";
import { lines, num } from "./vector";
import { renderToStaticMarkup } from "react-dom/server";
import { Publish } from "./Publish";
import { page } from "./model";

it("archive tolerates non-array input", () => {
  expect(unzipSync(archive(null as any))).toEqual({});
});

it("Pdf rejects empty or out-of-range page lists", () => {
  const pdf = new Pdf();
  pdf.add("x");
  expect(() => pdf.finish([])).toThrow();
  expect(() => pdf.finish([0])).toThrow();
  expect(() => pdf.finish([9])).toThrow();
});

it("num normalizes negative zero", () => {
  expect(num(-0)).toBe("0");
});

it("lines supports implicit moveto lineto", () => {
  expect(lines("M0 0 10 10")).toBe("0 0 m\n10 10 l");
});

it("Publish renders zh labels without crashing", () => {
  const p = page(1, true, "2026");
  const book = { project: "P", pages: [p] };
  const data = { zh: true, loading: false };
  const html = renderToStaticMarkup(
    <Publish book={book as any} north={0} data={data as any} />,
  );
  expect(html).toContain("PDF");
  expect(html).toContain("打印预览");
});