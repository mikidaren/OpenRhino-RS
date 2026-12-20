import { afterEach, describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import { createQuadFrameGate } from "../viewport/quadFrameGate";
import { createViewportCameraRig } from "../viewport/useViewportCameraRig";
import { QUALITY_PRESETS } from "../viewport/graphicsQuality";
import { mountViewportGumball } from "../viewport/viewportGumballController";
import { mountViewportSceneHost, type ViewportFrameScene } from "../viewport/useViewportSceneHost";
import { createViewportSceneResources } from "../viewport/viewportSceneResources";
import { listenViewportFocusLoss } from "../viewport/viewportFocusLoss";
import type { ViewportLayout } from "../types/blueprint";

// Only the GPU/DOM boundary is simulated. The production scene, lights, grid, CAD
// owner, exact display, OrbitControls, cameras and first-composite gate run here.
vi.mock("three", async importActual => {
  const three = await importActual<typeof import("three")>();
  return { ...three, WebGLRenderer: class {
    size = new three.Vector2();
    shadowMap = {};
    domElement = Object.assign(new EventTarget(), {
      dataset: {}, style: {}, getRootNode: () => document, parentElement: null,
    });
    getContext() { return { getExtension: () => ({ UNMASKED_RENDERER_WEBGL: 1 }), getParameter: () => "SwiftShader" }; }
    setPixelRatio = vi.fn();
    setSize = vi.fn((w: number, h: number) => { this.size.set(w, h); });
    getSize(target: THREE.Vector2) { return target.copy(this.size); }
    dispose = vi.fn();
  } };
});

afterEach(() => vi.unstubAllGlobals());
describe("real viewport scene lifetime", () => {
  it("sizes every camera before the first paint, wakes on restore and retires all listeners/scene handles", () => {
    vi.stubGlobal("window", Object.assign(new EventTarget(), { devicePixelRatio: 1 }));
    vi.stubGlobal("document", new EventTarget());
    const disconnect = vi.fn();
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect = disconnect; });
    const mount = {
      clientWidth: 900, clientHeight: 450,
      appendChild(canvas: { parentElement: unknown }) { canvas.parentElement = this; },
      removeChild: vi.fn((canvas: { parentElement: unknown }) => { canvas.parentElement = null; }),
    };
    const resources = createViewportSceneResources();
    resources.canvasWrapRef.current = mount as unknown as HTMLDivElement;
    const stopped = vi.fn(), graphics = vi.fn(), onCad = vi.fn();
    const frameGate = createQuadFrameGate();
    const layout = { current: "4view" as ViewportLayout };
    let firstScene: ViewportFrameScene | undefined;
    let shaderPaints = 0;
    let busy = false;
    const activated = vi.fn();
    const camera = createViewportCameraRig(resources, {
      cameraPresetRef: { current: "perspective" }, activePaneRef: { current: "perspective" }, layoutRef: layout,
      setActivePane: activated, isControlsBusy: () => busy,
      gfxQualityRef: {current: {...QUALITY_PRESETS.high, renderScale: 0.8, dynamicResolution: true}},
      selectedRef: { current: [] }, selectedCurveRef: { current: [] }, exactBinding: { current: undefined },
      cadRenderInputs: { current: { assets: undefined, clipped: false, authored: false, importBounds: undefined } },
    });
    const unmount = mountViewportSceneHost(resources, camera, {
      displayMode: "wireframe", displayModeRef: { current: "wireframe" }, optionsRef: { current: DEFAULT_RHINO_OPTIONS },
      cplaneRef: { current: WORLD_TOP_CPLANE }, aidsRef: { current: DEFAULT_AIDS }, quadFrames: frameGate,
      setSoftwareRenderer: graphics, setCadRenderState: onCad, updateCadPilotScene: vi.fn(), isDomOnlyMarqueeMove: () => false,
      clearGrip: vi.fn(), finishInteractions: vi.fn(), clearDisplayCaches: vi.fn(), clearPushPullPreview: vi.fn(),
      mountGumball: (scene, domElement) => {
        expect(resources.panesRef.current.size).toBe(0); // native handle capture must register first
        return mountViewportGumball({scene, domElement, toNdc: () => null, getCamera: () => null,
          isCopy: () => false, centerDragging: () => false, resetCenter() {} });
      },
      startFrames(frame) {
        firstScene = frame;
        const view = frame.panes.get("perspective")!.camera as THREE.PerspectiveCamera;
        expect(view.aspect).toBeCloseTo(2);
        const top = frame.panes.get("top")!.camera as THREE.OrthographicCamera;
        expect((top.right - top.left) / (top.top - top.bottom)).toBeCloseTo(2);
        expect(resources.syncSizesRef.current).toBeTypeOf("function");
        expect(resources.keyLightRef.current?.isDirectionalLight).toBe(true);
        expect(resources.cloudDomeRef.current!.mesh.parent).toBe(frame.scene);
        expect(resources.kernelDisplayRef.current!.group.parent).toBe(frame.scene);
        // Use the same first-paint gate issued to this scene, not a standalone clone.
        function composite() {
          return frame.firstGumballPaint.draw(frame.gumball.root, "body", prepare => {
            for (const preset of ["top","front","right","perspective"] as const) {
              const pane = frame.panes.get(preset)!;
              prepare(() => { frame.gumball.update(pane.camera); frame.gumball.root.visible = true; });
              if (frame.gumball.root.visible) shaderPaints++;
            }
            return true;
          });
        }
        frame.gumball.root.visible = true;
        expect(composite()).toBe(true);
        expect(shaderPaints).toBe(0);
        expect(composite()).toBe(false);
        expect(shaderPaints).toBe(4);
        return { stop: stopped, removeFocusListeners: vi.fn() };
      },
    });
    expect(unmount).toBeTypeOf("function");
    const frame = firstScene!;
    expect(graphics).toHaveBeenCalledWith(true);
    const camera3d = frame.panes.get("perspective")!.camera as THREE.PerspectiveCamera;
    mount.clientHeight = 0;
    resources.syncSizesRef.current!();
    expect(camera3d.aspect).toBe(2); // hidden dock must not destroy the last valid pose
    layout.current = "single"; mount.clientHeight = 300; resources.syncSizesRef.current!();
    expect(camera3d.aspect).toBe(3);
    const savedControls = frame.panes.get("top")!.controls;
    savedControls.dispatchEvent({type:"start"});
    expect(resources.orbitingRef.current).toBe(true);
    savedControls.dispatchEvent({type:"end"});
    expect(resources.orbitingRef.current).toBe(false);
    camera.setActivePanePreset("top");
    expect(activated).toHaveBeenCalledOnce();
    expect(savedControls.enabled).toBe(true);
    busy = true;
    camera.setActivePanePreset("top");
    expect(activated).toHaveBeenCalledOnce();
    expect(savedControls.enabled).toBe(false);
    busy = false;
    camera.updateControlsEnabled();
    expect(savedControls.enabled).toBe(true);
    const ratio = vi.mocked(frame.renderer.setPixelRatio);
    expect(ratio.mock.lastCall?.[0]).toBeCloseTo(0.8);
    savedControls.dispatchEvent({type:"start"});
    camera.applyEffectivePixelRatio(frame.renderer);
    expect(ratio.mock.lastCall?.[0]).toBeCloseTo(0.6);
    savedControls.dispatchEvent({type:"end"});
    camera.applyEffectivePixelRatio(frame.renderer);
    expect(ratio.mock.lastCall?.[0]).toBeCloseTo(0.8);
    const canvas = frame.renderer.domElement;
    canvas.dispatchEvent(new Event("webglcontextlost"));
    canvas.dispatchEvent(new Event("webglcontextrestored"));
    expect(graphics).toHaveBeenCalledTimes(2);
    frame.gumball.root.visible = true;
    expect(frame.firstGumballPaint.draw(frame.gumball.root, "body", prep => { prep(() => {}); return true; })).toBe(true);
    const dome = resources.cloudDomeRef.current!;
    const disposedGeometry = vi.fn(), disposedMaterial = vi.fn();
    dome.mesh.geometry.addEventListener("dispose", disposedGeometry);
    for (const material of [dome.mesh.material].flat()) material.addEventListener("dispose", disposedMaterial);
    unmount!();
    expect(stopped).toHaveBeenCalledOnce();
    expect(disconnect).toHaveBeenCalledOnce();
    expect(disposedGeometry).toHaveBeenCalledOnce();
    expect(disposedMaterial).toHaveBeenCalledOnce();
    expect(frame.renderer.dispose).toHaveBeenCalledOnce();
    expect(mount.removeChild).toHaveBeenCalledWith(canvas);
    expect([resources.sceneRef.current, resources.syncSizesRef.current, resources.kernelDisplayRef.current,
      resources.referencePlanesRef.current, resources.cloudDomeRef.current]).toEqual([null, null, null, null, null]);
    expect(resources.panesRef.current.size).toBe(0);
    canvas.dispatchEvent(new Event("webglcontextrestored"));
    savedControls.dispatchEvent({type:"start"});
    expect(graphics).toHaveBeenCalledTimes(2);
    expect(resources.orbitingRef.current).toBe(false);
  });

  it("finishes a stranded orbit once on focus loss, never on a single finger cancel", () => {
    const win = new EventTarget();
    const doc = Object.assign(new EventTarget(), {visibilityState: "visible" as DocumentVisibilityState});
    const orbit = { current: true };
    const settle = vi.fn(), invalidate = vi.fn(), cancel = vi.fn();
    const remove = listenViewportFocusLoss(win, doc, cancel, orbit, settle, invalidate);
    win.dispatchEvent(new Event("pointercancel"));
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(orbit.current).toBe(true);
    expect(settle).not.toHaveBeenCalled();
    win.dispatchEvent(new Event("blur"));
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(orbit.current).toBe(false);
    expect(settle).toHaveBeenCalledOnce();
    expect(cancel).toHaveBeenCalledTimes(2);
    expect(invalidate).toHaveBeenCalledTimes(2);
    remove();
    orbit.current = true;
    win.dispatchEvent(new Event("blur")); doc.dispatchEvent(new Event("visibilitychange"));
    expect(orbit.current).toBe(true);
    expect(invalidate).toHaveBeenCalledTimes(2);
  });
});
