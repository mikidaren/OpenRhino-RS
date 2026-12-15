import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import ShortcutsPanel from "./ShortcutsPanel";

vi.mock("../rhino/commands", () => ({ RHINO_COMMAND_CATALOG: [] }));
const state = vi.hoisted(() => ({ profile: "rhino" }));
vi.mock("../rhino/interactionPreference", () => ({ useViewportInteractionProfile: () => state.profile }));

it("teaches only the current mouse profile, including where to change it", () => {
  state.profile = "rhino";
  const rhino = renderToStaticMarkup(<ShortcutsPanel />);
  expect(rhino).toContain("Ctrl+RMB drag");
  expect(rhino).toContain("MMB click");
  expect(rhino).toContain("Options → Modeling Aids");
  state.profile = "sketchup";
  const su = renderToStaticMarkup(<ShortcutsPanel lang="zh-CN" />);
  expect(su).toContain("SketchUp");
  expect(su).toContain("选项 → 建模辅助");
  expect(su).toContain("Shift+中键");
  expect(su).not.toMatch(/RMB drag|MMB click|中键单击|右键拖动/);
});
