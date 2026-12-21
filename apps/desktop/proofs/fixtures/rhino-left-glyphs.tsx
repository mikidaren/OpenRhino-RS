import "../../src/styles.css";
import { createRoot } from "react-dom/client";
import { RhinoLeftPalette } from "../../src/components/RhinoLeftPalette";
import { leftToolbarCatalogPartA } from "../../src/rhino/leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "../../src/rhino/leftToolbarCatalogPartB";
import type { CSSProperties } from "react";

createRoot(document.getElementById("root")!).render(
  <main className="app" style={{"--tomo-ui-scale":1.35,display:"flex",minHeight:"100vh"} as CSSProperties}>
    <RhinoLeftPalette groups={[...leftToolbarCatalogPartA,...leftToolbarCatalogPartB]} activeCommand={null}
      onRunCommand={command=>{document.body.dataset.command=command;}} onNotice={notice=>{document.body.dataset.notice=notice;}} />
  </main>,
);
