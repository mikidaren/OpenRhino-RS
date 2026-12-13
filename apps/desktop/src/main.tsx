import React from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { installChunkRecovery } from "./app/chunkRecovery";
import "./styles.css";

const rootEl = document.getElementById("root");
if (!rootEl) {
  throw new Error("OpenRhino-RS: #root element not found in index.html");
}

installChunkRecovery();
createRoot(rootEl).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
