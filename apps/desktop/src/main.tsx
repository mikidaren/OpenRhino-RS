import React from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { preloadSketchRectangleProjectCodec } from "./app/sketchRectangleProjectCodec";
import { superLineFaceSplitPreference } from "./rhino/superLineFaceSplitPreference";
import { installChunkRecovery } from "./app/chunkRecovery";
import "./styles.css";

const rootEl = document.getElementById("root");
if (!rootEl) {
  throw new Error("TOMO3D: #root element not found in index.html");
}

installChunkRecovery();
const renderWorkspace=()=>createRoot(rootEl).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
if (superLineFaceSplitPreference().enabled || import.meta.env.VITE_SKETCH_RECTANGLE_REGIONS==="1") {
  // A saved opt-in must be ready before the first pointer event. The default workspace does not load this codec.
  void preloadSketchRectangleProjectCodec().then(renderWorkspace,()=>{
    rootEl.setAttribute("role","alert");
    rootEl.textContent="无法加载已启用的矩形工具，请刷新重试。 Could not load enabled rectangle tools. Reload to retry.";
  });
} else renderWorkspace();
