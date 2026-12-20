import { describe, expect, it } from "vitest";
import { createGumballFirstPaintGate } from "../viewport/gumballFirstPaint";

// @ts-expect-error -- Vite ?raw import
import rawViewport from "../components/Viewport3D.tsx?raw";

/**
 * Orbit-perf wiring for the Viewport3D render loop + pointer handlers.
 *
 * Kept optimizations: the full-model LOD/culling walk is deferred while
 * orbiting (and runs on the first post-orbit frame at the settled
 * camera — including after a focus-loss recovery that resets a stranded
 * orbiting flag), dynamic resolution still dips the pixel ratio while orbiting,
 * and RMB/MMB drags bail out of onMove early. Everything else runs
 * unconditionally, exactly as before: the gumball updates for every
 * rendered pane, shadow-map behavior is never frozen, the LOD pass builds
 * a fresh selection set from the live selection ref, and pointerup
 * always clears marquee state. These tests pin that wiring in the raw
 * source.
 */

function sliceBetween(src: string, startMarker: string, endMarker: string): string {
  const start = src.indexOf(startMarker);
  expect(start, `marker not found: ${startMarker}`).toBeGreaterThanOrEqual(0);
  const end = src.indexOf(endMarker, start);
  expect(end, `end marker not found: ${endMarker}`).toBeGreaterThan(start);
  return src.slice(start, end);
}

/** Render-loop body only (excludes the gumball helper defined above it). */
const loopBody = sliceBetween(rawViewport, "const loop = () => {", "\n    loop();");
/** The gumball helper defined just above the loop. */
const gumballHelperSrc = sliceBetween(rawViewport, "const updateGumballForCamera", "const loop = () => {");
/** The LOD block inside the loop. */
const lodBlock = sliceBetween(loopBody, "lodFrame += 1;", 'if (layoutRef.current !== "4view")');
const onMoveSrc = sliceBetween(rawViewport, "const onMove = (e: PointerEvent) => {", "const endPointer");
const endPointerSrc = sliceBetween(rawViewport, "const endPointer", "const onUp");
/** Focus-loss orbit recovery (mount effect, before the render loop). */
const focusLossRecoverySrc = sliceBetween(rawViewport, "const endOrbitOnFocusLoss", "const loop = () => {");
/** Mount-effect cleanup, from RAF cancel up to the pane teardown. */
const mountCleanupSrc = sliceBetween(rawViewport, "cancelAnimationFrame(raf);", "panes.clear();");

describe("viewport orbit perf: LOD walk deferred while orbiting", () => {
  it("defers applySceneLodAndCulling behind the orbiting check", () => {
    const orbitGuard = lodBlock.indexOf("if (orbitingRef.current)");
    const lodCall = lodBlock.indexOf("applySceneLodAndCulling(");
    expect(orbitGuard).toBeGreaterThanOrEqual(0);
    expect(lodCall).toBeGreaterThan(orbitGuard);
    /* The deferred pass stays pending and is cleared only on the run. */
    expect(lodBlock).toContain("lodPendingAfterOrbit = true");
    expect(lodBlock.indexOf("lodPendingAfterOrbit = false")).toBeLessThan(lodCall);
    expect(lodBlock.indexOf("lodPendingAfterOrbit = false")).toBeGreaterThanOrEqual(0);
    /* A pending pass bypasses the 8-frame/120ms throttle on the first
       post-orbit frame so the settled view is computed immediately. */
    expect(lodBlock).toContain("lodPendingAfterOrbit || lodFrame % 8 === 0 || now - lodLastMs > 120");
  });

  it("runs the exact same final LOD pass after the orbit (final quality preserved)", () => {
    expect(lodBlock).toContain("modelRef.current");
    expect(lodBlock).toContain("active.camera");
    expect(lodBlock).toContain("gfxQualityRef.current");
    /* Orbit start arms the pending pass in the orbiting transition. */
    const transition = sliceBetween(loopBody, "if (orbitingRef.current !== lastOrbiting)", "/* Turntable:");
    expect(transition).toContain("lodPendingAfterOrbit = true");
  });

  it("builds a fresh selection Set from the live ref at each LOD pass", () => {
    /* No cached Set: an in-place-mutated selection array (same identity)
       must be reflected by the next pass. */
    expect(rawViewport).not.toContain("selectedSetRef");
    expect(lodBlock).toContain("new Set(selectedRef.current)");
    expect(lodBlock).not.toContain("selectedSetRef.current");
  });
});

describe("viewport orbit perf: lost orbit-end on focus loss recovers", () => {
  it("resets orbitingRef and arms the post-orbit LOD pass on blur / hidden tab", () => {
    expect(focusLossRecoverySrc).toContain('window.addEventListener("blur", endOrbitOnFocusLoss);');
    expect(focusLossRecoverySrc).toContain('document.addEventListener("visibilitychange", onVisibilityChange);');
    /* Recover only once the tab is actually hidden, not on return to visible. */
    expect(focusLossRecoverySrc).toContain('document.visibilityState === "hidden"');
    /* Guard first (idle blur is a no-op and blur+hidden stay idempotent),
       then clear the flag, then explicitly request the deferred LOD pass
       so it runs on the first frame back even if the loop never saw the
       orbit-start transition. */
    const guard = focusLossRecoverySrc.indexOf("if (!orbitingRef.current) return;");
    const reset = focusLossRecoverySrc.indexOf("orbitingRef.current = false;");
    const arm = focusLossRecoverySrc.indexOf("lodPendingAfterOrbit = true;");
    expect(guard).toBeGreaterThanOrEqual(0);
    expect(reset).toBeGreaterThan(guard);
    expect(arm).toBeGreaterThan(reset);
    /* Registered before the loop starts, so no orbit can slip past it. */
    const registered = rawViewport.indexOf('window.addEventListener("blur", endOrbitOnFocusLoss);');
    const loopStart = rawViewport.indexOf("\n    loop();");
    expect(registered).toBeGreaterThanOrEqual(0);
    expect(loopStart).toBeGreaterThan(registered);
  });

  it("does not end the orbit on a per-pointer cancel (multi-touch safe)", () => {
    /* OrbitControls fires "end" only when its last tracked pointer goes,
       so resetting on any single pointercancel would race a continuing
       pinch; recovery is keyed to window-level blur/hidden instead. */
    expect(focusLossRecoverySrc).not.toContain("pointercancel");
    expect(focusLossRecoverySrc).not.toContain("pointerup");
  });

  it("removes both focus-loss listeners in the mount cleanup", () => {
    expect(mountCleanupSrc).toContain('window.removeEventListener("blur", endOrbitOnFocusLoss);');
    expect(mountCleanupSrc).toContain('document.removeEventListener("visibilitychange", onVisibilityChange);');
  });
});

describe("viewport orbit perf: no persistent renderer-wide shadow changes", () => {
  it("never freezes or restores shadow-map updates on orbit transitions", () => {
    const transition = sliceBetween(loopBody, "if (orbitingRef.current !== lastOrbiting)", "/* Turntable:");
    /* No freeze/restore: a missed orbit-end event could otherwise leave
       shadows stuck frozen. Scoped sun reuse may read, never write, the global flags. */
    expect(transition).not.toContain("shadowMap.autoUpdate");
    expect(transition).not.toContain("shadowMap.needsUpdate");
    expect(rawViewport).not.toMatch(/shadowMap\.(?:autoUpdate|needsUpdate)\s*=(?!=)/);
    /* Dynamic-resolution + LOD-deferral handling on the same transition
       are unchanged. */
    expect(transition).toContain("applyEffectivePixelRatio(renderer)");
    expect(transition).toContain("lodPendingAfterOrbit = true");
  });
});

describe("viewport orbit perf: gumball updates unconditional per pane", () => {
  it("still updates each camera before a single- or four-pane cold composite", () => {
    for (const views of [["perspective"],["top","front","right","perspective"]]) {
      const gate=createGumballFirstPaintGate(), root={visible:true};
      const order:string[]=[];
      expect(gate.draw(root,"exact-body",prepare=>{
        for(const view of views){
          prepare(()=>{order.push("update "+view);root.visible=true;});
          order.push((root.visible?"gizmo ":"draw ")+view);
        }
        return true;
      })).toBe(true);
      expect(order).toEqual(views.flatMap(view=>["update "+view,"draw "+view]));
      expect(root.visible).toBe(true);
    }
  });

  it("always calls gumball.update(camera) with no gating of any kind", () => {
    /* The singleton gumball rebases scale/billboards per camera, so every
       rendered pane must refresh it — no signature/hidden/orbit bail. */
    expect(gumballHelperSrc).toContain("gumball.update(camera);");
    expect(gumballHelperSrc.split("gumball.update(camera);")).toHaveLength(2); // exactly 1 call
    expect(gumballHelperSrc).not.toContain("gumballSigs");
    expect(gumballHelperSrc).not.toContain("sig.");
    expect(gumballHelperSrc).not.toContain(".equals(");
    expect(gumballHelperSrc).not.toContain("root.visible");
    expect(gumballHelperSrc).not.toContain("orbitingRef");
    expect(rawViewport).not.toContain("gumballSigs");
  });
});

describe("viewport orbit perf: no per-frame allocations in the loop body", () => {
  it("reuses scratch vectors/spherical for turntable and cloud-dome math", () => {
    expect(loopBody).not.toContain(".clone()");
    expect(loopBody).not.toContain("new THREE.Vector3()");
    expect(loopBody).not.toContain("new THREE.Spherical()");
    expect(loopBody).toContain("turntableOffset.copy(persp.camera.position).sub(persp.target)");
    expect(loopBody).toContain("turntableSpherical.setFromVector3(offset)");
    expect(loopBody).toContain("cloudSunDir.copy(keyLightRef.current.position).normalize()");
    expect(loopBody).toContain("cloudSunDir.set(0.45, -0.35, 0.82)");
  });
});

describe("viewport orbit perf: pointer handlers do no work during a camera drag", () => {
  it("bails out of onMove for RMB/MMB orbit drags before grip/dolly/marquee/hover work", () => {
    const fastPath = onMoveSrc.indexOf("down.button !== 0 && !ctrlDollyRef.current");
    expect(fastPath).toBeGreaterThanOrEqual(0);
    expect(onMoveSrc.indexOf("if (gripDragRef.current && down?.startedOnGrip")).toBeGreaterThan(fastPath);
    expect(onMoveSrc.indexOf("/* Hover: route to the pane under the cursor")).toBeGreaterThan(fastPath);
    /* Ctrl+RMB dolly (button 2) is exempted and still handled below. */
    expect(onMoveSrc).toContain("if (ctrlDollyRef.current && down && down.button === 2)");
  });

  it("clears marquee state unconditionally on pointerup", () => {
    expect(endPointerSrc).toMatch(/^\s+setMarquee\(null\);/m);
    expect(endPointerSrc).not.toContain("if (down?.marquee) setMarquee(null);");
  });

  it("does not commit React state when re-selecting the already-active pane", () => {
    const setter = sliceBetween(rawViewport, "function setActivePanePreset", "function computeModelBox");
    expect(setter).toContain("if (activePaneRef.current !== preset)");
    expect(setter).not.toContain("prev === preset");
    /* Controls routing still runs for every call, as before. */
    expect(setter).toContain("updateControlsEnabled();");
  });
});
