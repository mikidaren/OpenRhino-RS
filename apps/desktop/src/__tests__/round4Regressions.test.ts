import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";
import { styleExactPresentation } from "../viewport/exactDisplayModes";
import { findCommandSpec, resolveCommandInput } from "../rhino/commands";
import { bindGlobalKeyboard } from "../app/globalKeyboard";

describe("Round 4 regression guards", () => {
  it("restores original material color after switching from Arctic/Technical back to Shaded/Rendered", () => {
    const mat = new THREE.MeshStandardMaterial({ color: 0x336699 });
    const baseHex = mat.color.getHex();
    styleExactPresentation(mat, "arctic", "surface");
    expect(mat.color.getHex()).toBe(0xf4f5f7);
    styleExactPresentation(mat, "technical", "surface");
    expect(mat.color.getHex()).toBe(0xe8edf2);
    styleExactPresentation(mat, "shaded", "surface");
    expect(mat.color.getHex()).toBe(baseHex);
    styleExactPresentation(mat, "rendered", "surface");
    expect(mat.color.getHex()).toBe(baseHex);
    const template = new THREE.MeshStandardMaterial({ color: 0xbbc7da });
    styleExactPresentation(template, "arctic", "surface");
    const cloned = template.clone();
    cloned.color.setHex(0xaa2244);
    delete cloned.userData.exactBaseColorHex;
    styleExactPresentation(cloned, "shaded", "surface");
    expect(cloned.color.getHex()).toBe(0xaa2244);
  });

  it("preserves Windows backslashes inside quoted args, collapses tabs around '=', and normalizes 2-hop aliases", () => {
    const parsed = resolveCommandInput('ChangeLayer Layer\t=\t"C:\\dir\\file.3dm"');
    expect(parsed).not.toBeNull();
    expect(parsed?.options.Layer).toBe("C:\\dir\\file.3dm");

    const aliased = findCommandSpec("hop1", { hop1: "!_hop2 extra", hop2: "!_Box 10" });
    expect(aliased?.name).toBe("Box");
  });

  it("does not hijack Escape/Delete/F/Enter when Blueprint pane is focused in SketchUp profile", () => {
    const target = {
      tagName: "DIV",
      closest: (sel: string) => (sel.includes(".bp-root") ? target : null),
      contains: () => true,
      dataset: {},
    } as unknown as HTMLElement;
    const listeners: Record<string, (e: KeyboardEvent) => void> = {};
    const doc = {
      activeElement: target,
      querySelector: () => null,
      addEventListener: () => {},
      removeEventListener: () => {},
    } as unknown as Document;
    const win = {
      addEventListener: (ev: string, fn: (e: KeyboardEvent) => void) => { listeners[ev] = fn; },
      removeEventListener: () => {},
    } as unknown as Window;

    const executeRaw = vi.fn();
    const repeatLast = vi.fn();
    const handleEscape = vi.fn();
    const unbind = bindGlobalKeyboard({
      actionsRef: { current: { executeRaw, repeatLast, handleEscape, deleteSelection: vi.fn(), copy: vi.fn(), paste: vi.fn(), undo: vi.fn(), redo: vi.fn(), focusCommand: vi.fn() } as never },
      optionsOpen: false,
      blueprintPane: () => target,
      documentStore: { getSnapshot: () => ({}), hasKernelReadBindingV2: () => false, hasKernelHistoryAuthority: () => false } as never,
      layoutModeRef: { current: "split" },
      rhinoOptionsRef: { current: { modelingAids: {}, appearance: { language: "en" } } as never },
      clipboardRef: { current: null },
      viewportProfile: () => "sketchup",
      interactiveSessionRef: { current: null },
    } as never, {
      doc,
      win,
      isNode: (v: unknown): v is Node => Boolean(v),
      isCanvas: (): boolean => false,
      isInputOrTextArea: (): boolean => false,
    } as never);

    for (const key of ["Escape", "Delete", "f", "Enter"]) {
      const preventDefault = vi.fn();
      listeners.keydown?.({
        key,
        code: key === "f" ? "KeyF" : key,
        target,
        ctrlKey: false,
        metaKey: false,
        altKey: false,
        shiftKey: false,
        repeat: false,
        isComposing: false,
        getModifierState: () => false,
        preventDefault,
        stopPropagation: vi.fn(),
      } as unknown as KeyboardEvent);
      expect(preventDefault).not.toHaveBeenCalled();
    }
    expect(handleEscape).not.toHaveBeenCalled();
    expect(repeatLast).not.toHaveBeenCalled();
    expect(executeRaw).not.toHaveBeenCalled();
    unbind();
  });
});
