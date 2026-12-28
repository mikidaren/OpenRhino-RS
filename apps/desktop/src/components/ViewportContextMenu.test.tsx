import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import ViewportContextMenu from "./ViewportContextMenu";
import { findCommandSpec } from "../rhino/commands";
import { OBJECT_CONTEXT_COMMANDS, VIEW_CONTEXT_COMMANDS } from "../viewport/contextTarget";

describe("ViewportContextMenu", () => {
  beforeEach(() => {
    vi.stubGlobal("window", { innerWidth: 1280, innerHeight: 800 });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });
  it("renders object commands in EN and ZH and maps to command specs", () => {
    const en = renderToStaticMarkup(
      <ViewportContextMenu
        position={{ x: 10, y: 10 }}
        selected={true}
        zh={false}
        close={() => {}}
        run={() => {}}
      />,
    );
    for (const label of ["Make Group", "Ungroup", "Hide", "Lock", "Erase", "Zoom selected", "Deselect all"]) {
      expect(en).toContain(label);
    }
    expect(en).not.toContain("Zoom extents");

    const zh = renderToStaticMarkup(
      <ViewportContextMenu
        position={{ x: 10, y: 10 }}
        selected={true}
        zh={true}
        close={() => {}}
        run={() => {}}
      />,
    );
    for (const label of ["创建群组", "解组", "隐藏", "锁定", "删除", "缩放至所选", "取消选择"]) {
      expect(zh).toContain(label);
    }
    expect(zh).not.toContain("缩放至全图");

    for (const cmd of OBJECT_CONTEXT_COMMANDS) {
      expect(findCommandSpec(cmd)?.name).toBe(cmd);
    }
  });

  it("renders view commands in EN and ZH and maps to command specs", () => {
    const en = renderToStaticMarkup(
      <ViewportContextMenu
        position={{ x: 10, y: 10 }}
        selected={false}
        zh={false}
        close={() => {}}
        run={() => {}}
      />,
    );
    for (const label of ["Unhide all", "Zoom extents", "Previous view preset"]) {
      expect(en).toContain(label);
    }
    expect(en).not.toContain("Make Group");

    const zh = renderToStaticMarkup(
      <ViewportContextMenu
        position={{ x: 10, y: 10 }}
        selected={false}
        zh={true}
        close={() => {}}
        run={() => {}}
      />,
    );
    for (const label of ["取消隐藏全部", "缩放至全图", "上一个视图预设"]) {
      expect(zh).toContain(label);
    }
    expect(zh).not.toContain("创建群组");

    for (const cmd of VIEW_CONTEXT_COMMANDS) {
      expect(findCommandSpec(cmd)?.name).toBe(cmd);
    }
  });
});
