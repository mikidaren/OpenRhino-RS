import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import ShortcutsPanel from "./ShortcutsPanel";

vi.mock("../rhino/commands", async importOriginal => ({
  ...await importOriginal<typeof import("../rhino/commands")>(),
  RHINO_COMMAND_CATALOG: [],
}));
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

it("distinguishes focused SketchUp tools from command-line aliases in both languages", () => {
  state.profile = "sketchup";
  const en = renderToStaticMarkup(<ShortcutsPanel />);
  const zh = renderToStaticMarkup(<ShortcutsPanel lang="zh-CN" />);
  for (const view of [en, zh]) {
    expect(view).toContain("L / R / C");
    expect(view).toContain("M / Q / S");
    expect(view).toContain("Space");
    expect(view).not.toContain("Duplicate selection in place");
  }
  expect(en).toContain("Click the model viewport");
  expect(en).toContain("Push/Pull");
  expect(en).toContain("unclipped single Perspective");
  expect(en).toContain("parallel views");
  expect(en).toContain("repeat the last command when idle");
  expect(zh).toContain("命令行");
  expect(zh).toContain("推拉");
  expect(zh).toContain("未裁切");
  expect(zh).toContain("平行视图");
  expect(zh).toContain("右击空白处显示视图操作");
  state.profile = "rhino";
  expect(renderToStaticMarkup(<ShortcutsPanel />)).not.toContain("L / R / C");
});

it("describes actual Rhino P1 gestures and leaves browser tab shortcuts with the host",()=>{
  state.profile="rhino";
  const en=renderToStaticMarkup(<ShortcutsPanel lang="en" />);
  const zh=renderToStaticMarkup(<ShortcutsPanel lang="zh-CN" />);
  expect(en).toContain("Ctrl+Alt+E");
  expect(en).toContain("Ctrl+Shift+Alt+RMB drag");
  expect(en).toContain("pan parallel views");
  expect(en).toContain("The web keeps browser tab switching");
  expect(zh).toContain("状态栏图层块");
  expect(zh).toContain("毫米读数");
  expect(en).not.toContain("Ctrl+Shift+E / Ctrl+Shift+S");
});
