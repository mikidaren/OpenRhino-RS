import { describe, it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { page, drag, fit, size, validBook } from "./model";
import { Paper } from "./Paper";
import {
  serializeTomo3DProject,
  deserializeTomo3DProject,
} from "../core/projectIO";
import { defaultLayoutSheet } from "../viewport/drafting";
const p = page(1, true, "2026-12-30");
const b = { x: 20, y: 30, w: 50, h: 30, text: "总图" };
const album = {
  project: "TOMO3D",
  pages: [{ ...p, blocks: [b] }, page(2, false, p.date)],
};
describe("drawing set", () => {
  it("survives the project codec", () => {
    const layoutSheet = { ...defaultLayoutSheet(), album };
    const r = deserializeTomo3DProject(serializeTomo3DProject({ layoutSheet }));
    expect(r.ok && r.project.layoutSheet).toMatchObject({ album });
    expect(
      validBook({ ...album, pages: [{ ...p, paper: "constructor" }] }),
    ).toBe(false);
  });
  it("snaps to neighbours and keeps the title strip free on rotation", () => {
    expect(size({ ...p, paper: "A2", portrait: true })).toEqual([420, 594]);
    expect(
      drag({ ...p, blocks: [b, { ...b, x: 83 }] }, 0, b, 62, 0, false).x,
    ).toBe(83);
    expect(fit({ ...p, paper: "A4" }, { ...b, y: 300 }).y).toBe(138);
    expect(drag(p, 0, b, -90, -90, true)).toMatchObject({ w: 12, h: 10 });
  });
  it("uses project north and a metric scale", () => {
    const html = renderToStaticMarkup(
      <svg>
        <Paper p={p} book={album} zh north={32} />
      </svg>,
    );
    expect(html).toContain("rotate(32)");
    expect(html).toContain("1.5 m");
    expect(html).toContain("A-01");
  });
});
