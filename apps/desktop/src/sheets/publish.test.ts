import { it, expect } from "vitest";
import { unzipSync, strFromU8 } from "three/examples/jsm/libs/fflate.module.js";
import { archive, Pdf } from "./archive";
import { lines, outline, num } from "./vector";
it("preserves mm coordinates and relative title rules", () => {
  expect(lines("M10 20h20v-5m0 1H0Z")).toBe(
    "10 20 m\n30 20 l\n30 15 l\n30 16 m\n0 16 l\nh",
  );
  expect(num(100)).toBe("100");
  expect(num(0.000001)).toBe("0.000001");
  expect(() => lines("M1 2Q1 2")).toThrow();
});
it("retains holes in local text outlines", () => {
  const a = new Uint8ClampedArray(36).fill(255);
  a[19] = 0;
  expect(outline(a, 3, 3).match(/h\n/g)).toHaveLength(2);
});
it("keeps duplicate sheet numbers and deterministic archive order", () => {
  const input = [
    { no: "../门窗", svg: "<svg/>" },
    { no: "../门窗", svg: "<svg>层</svg>" },
  ];
  const zip = archive(input);
  expect(archive(input)).toEqual(zip);
  const files = unzipSync(zip);
  expect(Object.keys(files)).toEqual(["001-_门窗.svg", "002-_门窗.svg"]);
  expect(strFromU8(files["002-_门窗.svg"])).toBe(input[1].svg);
});
it("indexes binary streams by bytes, including the high-bit PDF header", async () => {
  const pdf = new Pdf();
  pdf.stream("", new Uint8Array([0, 255]));
  const blob = pdf.finish([pdf.add("<< /Type /Page /Parent 2 0 R >>")]);
  const bytes = new Uint8Array(await blob.arrayBuffer()),
    s = String.fromCharCode(...bytes);
  const start = Number(/startxref\n(\d+)/.exec(s)?.[1]);
  expect(s.slice(start, start + 4)).toBe("xref");
  const rows = s.slice(start).split("\n").slice(3, 7);
  rows.forEach((row, i) =>
    expect(s.slice(Number(row.slice(0, 10))).startsWith(i + 1 + " 0 obj")).toBe(
      true,
    ),
  );
});
