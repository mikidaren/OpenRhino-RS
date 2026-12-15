import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { iconForCommand } from "./toolbarConfig";

it("distinguishes moving objects between layers from managing saved layer states", () => {
  const a = iconForCommand("ChangeLayer");
  const b = iconForCommand("LayerStateManager");
  expect(a).not.toBe(b);
  for (const Icon of [a, b]) {
    expect(renderToStaticMarkup(<Icon size={16} />)).toContain('aria-hidden="true"');
  }
});
