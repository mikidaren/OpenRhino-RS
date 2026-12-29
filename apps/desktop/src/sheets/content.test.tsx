import { expect, it } from "vitest";
import { templates } from "./Insert";
import { Content, table } from "./Content";
import { page, validBook, type Block } from "./model";
import { renderToStaticMarkup } from "react-dom/server";
const base = { x: 10, y: 20, w: 100, h: 60, text: "A & B\nC" };
const plan: Block = {
  ...base,
  content: "section",
  plane: { axis: "z", position: 2.25, flip: false },
};
const image: Block = {
  ...base,
  content: "image",
  image: "data:image/jpeg;base64,YQ==",
};
it("keeps each template inside the A3 drawing area", () => {
  for (const i of [0, 1, 2]) {
    const blocks = templates(
      i,
      plan,
      image,
      { ...base, content: "openings" },
      { ...base, content: "structure" },
      "Notes",
    );
    for (const b of blocks) {
      expect(b.x + b.w).toBeLessThanOrEqual(410);
      expect(b.y + b.h).toBeLessThanOrEqual(255);
    }
    expect(
      validBook({ project: "A", pages: [{ ...page(1, true, ""), blocks }] }),
    ).toBe(true);
  }
});
it("rejects remote references and invalid scale data", () => {
  for (const b of [
    { ...image, image: "https://example.com/image.png" },
    { ...plan, scale: 0 },
    { ...plan, plane: { ...plan.plane, position: Infinity } },
  ])
    expect(
      validBook({
        project: "",
        pages: [{ ...page(1, true, ""), blocks: [b] }],
      }),
    ).toBe(false);
});
it("escapes multiline notes and distinguishes schedule columns", () => {
  const data = { index: undefined, map: undefined, zh: false, loading: false };
  const html = renderToStaticMarkup(
    <Content b={base} data={data} scale={100} />,
  );
  expect(html).toContain("A &amp; B");
  expect(html.match(/<text/g)).toHaveLength(2);
  expect(table([], "openings", new Map(), false)[0]).toContain("Sill mm");
  expect(table([], "structure", new Map(), false)[0]).toContain("Vol m³");
});
