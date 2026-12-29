import { expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Tree } from "./Tree";
import { buildIndex } from "./index";
import { mask, toggle, isolate, presets, metrics } from "./display";
import { focusBody } from "./useBim";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
const view = {
  documentId: "a",
  revision: 1,
  undoDepth: 1,
  redoDepth: 0,
  unavailable: [],
  caches: Array.from({ length: 4 }, (_, i) => ({
    bodyId: "ifc4:" + i,
    positions: [
      [0, 0, 0],
      [0, 1, 0],
      [0, 0, 1],
      [1, 0, 0],
    ],
    indices: [1, 2, 3],
    triangleFaceIds: ["face"],
  })),
} as unknown as KernelReadProjectionV2;
const labels = new Map(
  ["IFCBEAM", "IFCWINDOW", "IFCRAILING", "IFCFOOTING"].map((type, i) => [
    String(i),
    { type, tag: "", subtype: "", guid: String(i) },
  ]),
);
const items = Array.from(buildIndex(view, labels).items.values());
it("masks only native object IDs, retaining layer and scene overrides on restore", () => {
  const base = { objects: { preserved: false }, layers: { L: false } };
  for (const [preset, count] of [
    ["structure", 2],
    ["envelope", 1],
    ["circulation", 1],
  ] as const) {
    const hidden = isolate(
      items,
      items.filter((i) => presets[preset].includes(i.category)),
    );
    expect(hidden.size).toBe(4 - count);
    expect(mask(base, hidden)?.objects).toEqual({
      preserved: false,
      ...Object.fromEntries([...hidden].map((id) => [id, false])),
    });
  }
  expect(mask(base, toggle(toggle(new Set(), items), items))).toBe(base);
  expect(base.objects).toEqual({ preserved: false });
});
it("focuses with a live whole-body pick and refuses an expired lease", () => {
  let revision = 1;
  const binding = {
    ...bindKernelViewportV2(view, () => ({ documentId: "a", revision })),
    picked: vi.fn(),
  };
  const fit = vi.fn();
  focusBody(items[0], binding, fit);
  expect(binding.ownsBody(binding.picked.mock.calls[0][0])).toBe(true);
  revision++;
  focusBody(items[0], binding, fit);
  expect(fit).toHaveBeenCalledTimes(1);
  expect(metrics(items[0])?.size).toBe("1 × 1 × 1");
});
it.each([true, false])(
  "renders localized counts with collapsed categories (%s)",
  (zh) => {
    const html = renderToStaticMarkup(
      <Tree
        view={view}
        zh={zh}
        bim={{
          labels,
          ifc: true,
          hidden: new Set(),
          imported: vi.fn(),
          focus: vi.fn(),
          update: vi.fn(),
          visibility: vi.fn(),
        }}
      />,
    );
    expect(html).toContain(zh ? "BIM 构件树" : "BIM Tree");
    expect(html).toContain(zh ? "未分配" : "Unassigned");
    expect(html).not.toContain("ifc4:0");
  },
);
