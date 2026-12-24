import { describe, expect, it, vi } from "vitest";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { mountViewportSceneHost } from "../viewport/useViewportSceneHost";
import { createViewportSceneResources } from "../viewport/viewportSceneResources";

const failedInit = vi.hoisted(() => vi.fn());
vi.mock("three", async importActual => ({
  ...await importActual<typeof import("three")>(),
  WebGLRenderer: class { constructor() { failedInit(); throw new Error("WebGL context denied"); } },
}));

describe("viewport without a WebGL 2 context", () => {
  it.each(["en", "zh-CN"] as const)("keeps a single localized alert across cleanup and remount: %s", language => {
    const resources = createViewportSceneResources();
    const nodes = new Set<unknown>();
    const role = vi.fn();
    const mount = {
      ownerDocument: { createElement: () => {
        const el = { style: {}, setAttribute: role, textContent: "", remove: () => nodes.delete(el) };
        return el;
      } },
      appendChild: (e: unknown) => nodes.add(e),
    };
    resources.canvasWrapRef.current = mount as unknown as HTMLDivElement;
    const startFrames = vi.fn(), setSoftwareRenderer = vi.fn();
    const bindings = { startFrames, setSoftwareRenderer, optionsRef: { current: {
      ...DEFAULT_RHINO_OPTIONS, appearance: { ...DEFAULT_RHINO_OPTIONS.appearance, language },
    } } } as unknown as Parameters<typeof mountViewportSceneHost>[2];
    const camera = {} as Parameters<typeof mountViewportSceneHost>[1];
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      for (let i = 0; i < 2; i++) {
        const cleanup = mountViewportSceneHost(resources, camera, bindings);
        expect(nodes.size).toBe(1);
        expect(role).toHaveBeenCalledWith("role", "alert");
        expect([...nodes][0]).toHaveProperty("textContent", expect.stringContaining(language === "en" ? "picking" : "拾取"));
        expect([resources.rendererRef.current, resources.sceneRef.current, resources.kernelDisplayRef.current]).toEqual([null, null, null]);
        expect(resources.panesRef.current.size).toBe(0);
        expect(startFrames).not.toHaveBeenCalled();
        expect(setSoftwareRenderer).not.toHaveBeenCalled();
        cleanup!(); expect(nodes.size).toBe(0);
      }
    } finally { error.mockRestore(); }
  });

  it("does not attempt initialization before the host mounts", () => {
    failedInit.mockClear();
    expect(mountViewportSceneHost(createViewportSceneResources(),
      {} as Parameters<typeof mountViewportSceneHost>[1], {} as Parameters<typeof mountViewportSceneHost>[2])).toBeUndefined();
    expect(failedInit).not.toHaveBeenCalled();
  });
});
