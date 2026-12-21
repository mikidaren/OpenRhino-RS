import React from "react";
import { createRoot } from "react-dom/client";
import { RhinoDockResizeHandle, RhinoLeftDockFrame } from "../../src/components/RhinoDockResizeHandle";
import { RhinoLeftSidebar } from "../../src/components/RhinoToolbars";
import { useRhinoDockWidths } from "../../src/viewport/useRhinoDockWidths";
import "../../src/styles/tokens.css";
import "../../src/styles/layout.css";
import "../../src/styles/toolbars.css";

function Fixture() {
  const uiScale = Number(new URLSearchParams(location.search).get("scale") ?? 1.35);
  const enabled = !new URLSearchParams(location.search).has("sketchup");
  const widths = useRhinoDockWidths(uiScale, enabled);
  return <div className={`app${enabled ? "" : " app--sketchup-chrome"}`} style={{ "--tomo-ui-scale": uiScale, ...widths.style } as React.CSSProperties}>
    <div className="workspace" style={{ height: "calc(100vh - 8px)" }}>
      {enabled && <RhinoLeftDockFrame><RhinoLeftSidebar language="en" activeCommand={null} onRunCommand={() => {}} />
        <RhinoDockResizeHandle side="left" controller={widths.left} />
      </RhinoLeftDockFrame>}
      <div className="split-panes" style={{ flex: 1 }}><canvas data-canvas style={{ width: "100%", height: "100%" }} /></div>
      <aside className="right-dock" style={{ flex: "none", width:"var(--rhino9-right-width, 200px)" }}>
        {enabled && <RhinoDockResizeHandle side="right" controller={widths.right} />}
      </aside>
      <nav className="right-rail"></nav>
    </div></div>;
}

createRoot(document.getElementById("root")!).render(<Fixture />);
