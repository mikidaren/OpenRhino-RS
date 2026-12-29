import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Group, LineSegments, LineBasicMaterial } from "three";
import { Controls, initial, reference } from "./dxfCaseOverlay";
import type { NativeDwgOverlay } from "../viewport/nativeDwgReferenceOverlay";
import { newDxfCaseDraft } from "../components/NativeTomoAIDxfCase";
const data = {
  raw_origin_xy: [2000, -4000],
  display_scale: 1,
  source_bounds_xy: [0, 0, 10, 10],
  unitless_display_only: true,
  groups: [
    {
      source_layer: "grid",
      rgb: [240, 240, 240],
      segment_count: 1,
      positions_f32le_base64: btoa(
        String.fromCharCode(
          ...new Uint8Array(new Float32Array([0, 0, 0, 1000, 0, 0]).buffer),
        ),
      ),
    },
  ],
} as NativeDwgOverlay;
it("respects shared scale, updates material in place and releases both groups", () => {
  expect(() => reference(data, "architecture")).toThrow();
  const a = reference(data, "architecture", "mm"),
    b = reference(data, "structure", "mm");
  const root = new Group();
  root.add(a.group, b.group);
  const line = a.group.children[0] as LineSegments,
    mat = line.material as LineBasicMaterial;
  const buffer = line.geometry;
  const opts = { ...initial, structure: false, z: -3, opacity: 0.25 };
  for (const h of [a, b]) h.update(opts);
  expect(a.group.position.toArray()).toEqual([2, -4, -3]);
  expect(a.group.scale.x).toBe(0.001);
  expect(a.group.visible).toBe(true);
  expect(b.group.visible).toBe(false);
  expect(mat.opacity).toBe(0.25);
  expect(mat.depthWrite).toBe(false);
  expect(mat.color.getHexString()).toBe("467fa9");
  a.update({ ...opts, gray: true });
  expect(mat.color.getHexString()).toBe("80888c");
  expect(line.geometry).toBe(buffer);
  a.dispose();
  b.dispose();
  expect(root.children).toHaveLength(0);
});
it("keeps independent elevation and opacity controls outside the run lock", () => {
  const html = renderToStaticMarkup(
    <Controls draft={newDxfCaseDraft()} zh edit={() => {}} />,
  );
  expect(html).toContain("结构底图");
  expect(html).toContain("建筑底图");
  expect(html).not.toContain("disabled");
});
