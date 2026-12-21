import { useState, useRef } from "react";
import { createRoot } from "react-dom/client";
import { RhinoCommandTooltip } from "../../src/components/RhinoCommandTooltip";
import "../../src/styles/tokens.css";

function Fixture() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [count, setCount] = useState(0);
  const language = location.search.includes("zh") ? "zh-CN" : "en";
  const scale = Number(new URLSearchParams(location.search).get("scale") ?? 1.35);
  const copy = language === "zh-CN" ?
    { definition: "绘制穿过各点的曲线。", uses: "放样", steps: ["依次点击各点。", "按 Enter 结束。"] } :
    { definition: "Draw one curve through picked points.", uses: "Trace measured points.", steps: ["Pick each point.", "Press Enter to finish."] };
  const tip = (inDialog: boolean) => <RhinoCommandTooltip command="InterpCrv" label="内插点曲线" language={language}
    copy={copy} tier="P0" aliases={["IC"]} category={language === "zh-CN" ? "曲线" : "Curve"}>
    <button id={inDialog ? "modal-anchor" : "anchor"} title="REMOVE THIS TITLE" aria-describedby="existing-description"
      onClick={() => setCount(v => v + 1)}>Use tool</button>
  </RhinoCommandTooltip>;
  return <>
    <div style={{ zoom: scale, margin: "100px 30px", width: "max-content" }}>
      {tip(false)}
      <RhinoCommandTooltip command="Zebra" label="斑马纹" planned tier="P1" language={language}>
        <button id="planned" aria-disabled="true">Planned tool</button>
      </RhinoCommandTooltip>
      <button id="open" onClick={() => dialog.current!.showModal()}>Open More Tools</button>
      <dialog ref={dialog} aria-label="More Tools" style={{ padding: "40px 60px", overflow: "hidden" }}>{tip(true)}</dialog>
      <span id="existing-description">Original help</span>
    </div>
    <output id="count">{count}</output>
  </>;
}

createRoot(document.getElementById("root")!).render(<Fixture />);
