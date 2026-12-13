import { Component, Suspense, type SuspenseProps } from "react";

const unavailable = new WeakSet<object>();
let cold = false;
export function endColdStart() { cold = false; }

// A failed React.lazy child must not unmount the document and its Save button.
// Keep real component bugs visible to the existing React error handling.
export class ChunkSuspense extends Component<SuspenseProps> {
  state = { failed: false };
  static getDerivedStateFromError(error: unknown) {
    if (!error || typeof error !== "object" || !unavailable.has(error)) throw error;
    return { failed: true };
  }
  render() {
    return this.state.failed ? null : <Suspense {...this.props} />;
  }
}

function notify() {
  if (document.getElementById("chunk-notice")) return;
  const box = document.createElement("div");
  box.id = "chunk-notice";
  box.setAttribute("role", "alert");
  box.style.cssText = "position:fixed;z-index:5000;bottom:48px;left:5%;max-width:90%;padding:10px;background:#283346;color:white;font:14px/1.6 system-ui";
  box.textContent = "部分工具未能加载。请先保存工程，再刷新重试。 Tools unavailable. Save before reloading. ";
  const retry = document.createElement("button");
  retry.textContent = "刷新重试 / Reload";
  retry.onclick = () => {
    if (window.confirm("刷新会丢失未保存的内容。确定刷新？ Unsaved edits will be lost. Reload?")) window.location.reload();
  };
  const dismiss = document.createElement("button");
  dismiss.textContent = "关闭 / Close";
  dismiss.onclick = () => box.remove();
  box.onkeydown = e => {
    if (e.key === "Enter" || e.key === " " || e.key === "Tab") e.stopPropagation();
  };
  box.append(retry, dismiss);
  document.body.append(box);
}

export function installChunkRecovery() {
  cold = true;
  const started = performance.now();
  const events = ["pointerdown","keydown","click","wheel","touchstart","drop","paste","input","change","pagehide"];
  for (const name of events) window.addEventListener(name, endColdStart, {capture:true, once:true, passive:true});
  window.addEventListener("vite:preloadError", event => {
    const error = (event as Event & {payload?:unknown}).payload;
    if (!(error instanceof Error) || !/Failed to fetch dynamically imported module|Importing a module script failed|error loading dynamically imported module|Unable to preload CSS/i.test(error.message)) return;
    // Do not preventDefault: Vite 5 would resolve imports with undefined.
    unavailable.add(error);
    const initialView = /\/assets\/(Viewport3D|BlueprintCanvas)-[\w-]+\.js$/.test(error.message);
    if (cold && initialView && performance.now()-started < 15000 && !document.querySelector(".viewport3d-canvas canvas")) {
      endColdStart();
      try {
        const key = "tomo:cold-reload:" + location.pathname;
        if (!sessionStorage.getItem(key)) {
          sessionStorage.setItem(key, "1");
          location.reload();
          return;
        }
      } catch { /* No session guard means no automatic reload. */ }
    }
    notify();
  });
}
