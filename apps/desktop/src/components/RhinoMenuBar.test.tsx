import {renderToStaticMarkup} from "react-dom/server";
import {expect,it,vi} from "vitest";
import {isMenuCommandPlanned} from "../rhino/ribbonAvailability";
import {RhinoMenuBar,RhinoMenuPanel,activateRhinoMenuItem} from "./RhinoMenuBar";
import {RHINO_MENUS,type MenuEntry,type MenuItemSpec} from "./rhinoMenuCatalog";

const menu=(id:string)=>RHINO_MENUS.find(value=>value.id===id)!;
const items=(entries:readonly MenuEntry[]):MenuItemSpec[]=>entries.flatMap(entry=>
  entry.kind==="item"?[entry]:entry.kind==="group"?items(entry.entries):[]);
const item=(id:string, label:string)=>items(menu(id).entries).find(entry=>entry.en===label)!;
const render=(id:string,openGroups:string[]=[])=>renderToStaticMarkup(<RhinoMenuPanel locale="zh" accessibleName={menu(id).zh}
  entries={menu(id).entries} openGroups={openGroups} onToggleGroup={()=>{}} activate={()=>{}} actions={{}}/>);

it("renders the 15 Rhino menu roles in native order with unique, correct Chinese mnemonics",()=>{
  const html=renderToStaticMarkup(<RhinoMenuBar language="zh-CN" onRunCommand={()=>{}}/>);
  const controls=[...html.matchAll(/<button[^>]*aria-keyshortcuts="Alt\+(.)"[^>]*>([^<]+)<\/button>/g)].map(m=>[m[1],m[2]]);
  expect(controls).toEqual([
    ["F","文件(F)"],["E","编辑(E)"],["V","查看(V)"],["C","曲线(C)"],["S","曲面(S)"],["O","实体(O)"],["U","细分物件(U)"],["M","网格(M)"],
    ["D","出图(D)"],["T","变动(T)"],["L","工具(L)"],["A","分析(A)"],["R","渲染(R)"],["W","视窗(W)"],["H","说明(H)"],
  ]);
  expect(new Set(controls.map(([key])=>key)).size).toBe(15);
});

it("renders a group as a keyboard disclosure, and shows native separators and planned screen-reader state",()=>{
  const closed=render("Transform");
  expect(closed).toMatch(/aria-expanded="false" data-menu-path="array"/);
  expect(closed).not.toContain("矩形阵列");
  const open=render("Transform",["array"]);
  expect(open).toContain('role="separator"');
  expect(open).toContain('role="menu" aria-label="阵列(Y)"');
  expect(open).toContain('aria-expanded="true" data-menu-path="array"');
  expect(open).toMatch(/aria-disabled="true"[^>]*data-priority="P1"[^>]*>[^]*?曲线阵列（规划中）/);
  expect(open.indexOf("矩形阵列")).toBeLessThan(open.indexOf("线性阵列"));
  expect(open.indexOf("线性阵列")).toBeLessThan(open.indexOf("极坐标阵列"));
});

it("dispatches only supported leaf actions, retaining distinct rectangular and linear array commands",()=>{
  const action=vi.fn(),run=vi.fn(),notify=vi.fn();
  expect(activateRhinoMenuItem(item("Edit","Copy"),"zh",{clipboardCopy:action},run,notify)).toBe(true);
  expect(action).toHaveBeenCalledTimes(1);expect(run).not.toHaveBeenCalled();
  for(const name of ["Copy","Rectangular Array","Linear Array"]){
    expect(activateRhinoMenuItem(item("Transform",name),"zh",{},run,notify)).toBe(true);
  }
  expect(run.mock.calls.map(call=>call[0])).toEqual(["Copy","Array","ArrayLinear"]);
  expect(activateRhinoMenuItem(item("Transform","Array Along Curve"),"zh",{},run,notify)).toBe(false);
  expect(notify).toHaveBeenCalledWith("曲线阵列：此 P1 功能尚未启用。");
  expect(activateRhinoMenuItem(item("Mesh","Mesh Primitives ▸"),"en",{},run,notify)).toBe(false);
  expect(notify).toHaveBeenLastCalledWith("Mesh Primitives ▸: this P1 feature is planned, not available yet.");
  expect(run).toHaveBeenCalledTimes(3);
});


it("shows native-only Trim chord on desktop but routes Trim on both platforms",()=>{
  const renderTrim=(nativeDesktop:boolean)=>renderToStaticMarkup(<RhinoMenuPanel locale="en" accessibleName="Edit"
    entries={[item("Edit","Trim")]} openGroups={[]} onToggleGroup={()=>{}} activate={()=>{}} actions={{}} nativeDesktop={nativeDesktop}/>);
  expect(renderTrim(false)).not.toContain("Ctrl+T");
  expect(renderTrim(true)).toContain("Ctrl+T");
  const run=vi.fn(),notify=vi.fn();
  expect(activateRhinoMenuItem(item("Edit","Trim"),"en",{},run,notify)).toBe(true);
  expect(run.mock.calls).toEqual([["Trim"]]);
  expect(notify).not.toHaveBeenCalled();
});

it("aligns Curve Control Point Curve and Analyze Global Edge Continuity with real availability", () => {
  const run = vi.fn(), notify = vi.fn();
  const controlPointCurve = item("Curve", "Control Point Curve");
  expect(controlPointCurve.command).toBe("Curve");
  expect(activateRhinoMenuItem(controlPointCurve, "en", {}, run, notify)).toBe(true);
  expect(run).toHaveBeenCalledWith("Curve");

  const analyzeHtml = render("Analyze", ["surfaceAnalysis"]);
  expect(analyzeHtml).toMatch(/aria-disabled="true"[^>]*data-priority="P1"[^>]*>[^]*?整体边缘连续性（规划中）/);
  expect(activateRhinoMenuItem(item("Analyze", "Global Edge Continuity"), "zh", {}, run, notify)).toBe(false);
});

it("disables exact-unsupported menu commands when exactDocument is true while keeping supported ones enabled", () => {
  const renderExact = (id: string, openGroups: string[] = []) =>
    renderToStaticMarkup(<RhinoMenuPanel locale="en" menuId={id} exactDocument={true} accessibleName={menu(id).en}
      entries={menu(id).entries} openGroups={openGroups} onToggleGroup={() => {}} activate={() => {}} actions={{}} />);

  expect(renderExact("Solid")).not.toMatch(/aria-disabled="true"[^>]*>[^]*?Torus \(Planned\)/);
  expect(renderExact("Solid", ["box"])).not.toMatch(/<button[^>]*aria-disabled="true"[^>]*>(?:(?!<\/button>)[\s\S])*?Box/);
  const curveHtml=renderExact("Curve"),buttons=curveHtml.match(/<button\b[^>]*>.*?<\/button>/g)??[];
  const runCurve=vi.fn(),notifyCurve=vi.fn();
  for(const name of ["Helix","Spiral"]){
    const button=buttons.find(markup=>markup.includes(`>${name}<`));
    expect(button).toBeDefined();
    expect(button).not.toContain('aria-disabled="true"');
    const entry=item("Curve",name);
    expect(activateRhinoMenuItem(entry,"en",{},runCurve,notifyCurve,isMenuCommandPlanned("Curve",entry.command??"",true))).toBe(true);
  }
  expect(runCurve.mock.calls).toEqual([["Helix"],["Spiral"]]);
  expect(notifyCurve).not.toHaveBeenCalled();
  expect(renderExact("Curve", ["freeform"])).not.toMatch(/<button[^>]*aria-disabled="true"[^>]*>(?:(?!<\/button>)[\s\S])*?Control Point Curve/);
  const subdButtons=renderExact("SubD", ["subdPrimitives"]).match(/<button\b[^>]*>.*?<\/button>/g)??[];
  const subdRun=vi.fn(),subdNotify=vi.fn(),box=item("SubD","SubD Box"),fromObject=item("SubD","From Object");
  const boxButton=subdButtons.find(b=>b.includes(">SubD Box<"));
  expect(boxButton).toBeDefined();
  expect(boxButton).not.toContain('aria-disabled="true"');
  expect(activateRhinoMenuItem(box,"en",{},subdRun,subdNotify,isMenuCommandPlanned("SubD",box.command??"",true))).toBe(true);
  expect(subdRun).toHaveBeenCalledWith("SubDBox");
  const fromObjectButton=subdButtons.find(b=>b.includes(">From Object (Planned)<"));
  expect(fromObjectButton).toBeDefined();
  expect(fromObjectButton).toContain('aria-disabled="true"');
  expect(activateRhinoMenuItem(fromObject,"en",{},subdRun,subdNotify,isMenuCommandPlanned("SubD",fromObject.command??"",true))).toBe(false);
  expect(subdRun).toHaveBeenCalledTimes(1);
  const rebuildButton=(renderExact("Edit").match(/<button\b[^>]*>.*?<\/button>/g)??[]).find(b=>b.includes(">Rebuild<"));
  expect(rebuildButton).toBeDefined();
  expect(rebuildButton).not.toContain('aria-disabled="true"');
  const rebuildRun=vi.fn(),rebuildNotify=vi.fn(),rebuild=item("Edit","Rebuild");
  expect(activateRhinoMenuItem(rebuild,"en",{},rebuildRun,rebuildNotify,isMenuCommandPlanned("Edit","Rebuild",true))).toBe(true);
  expect(rebuildRun).toHaveBeenCalledWith("Rebuild");
  expect(rebuildNotify).not.toHaveBeenCalled();

  const run = vi.fn(), notify = vi.fn();
  expect(activateRhinoMenuItem(item("Solid", "Torus"), "en", {}, run, notify, true)).toBe(false);
  expect(run).not.toHaveBeenCalled();
  expect(notify).toHaveBeenCalledWith("Torus: this P1 feature is planned, not available yet.");
});

it("wires Render menu actions, BatchRenderNamedViews, View Raytraced, and Curve conic commands", () => {
  const render = vi.fn(), renderPreview = vi.fn(), renderWindow = vi.fn();
  const renderSafeFrame = vi.fn(), renderSafeFrameSettings = vi.fn(), renderProperties = vi.fn(), raytraced = vi.fn();
  const run = vi.fn(), notify = vi.fn();
  const actions = { render, renderPreview, renderWindow, renderSafeFrame, renderSafeFrameSettings, renderProperties, raytraced };
  expect(activateRhinoMenuItem(item("Render", "Render"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Render Preview"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Render Window"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Batch Render Named Views"), "zh", actions, run, notify, isMenuCommandPlanned("Render", "BatchRenderNamedViews", true))).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Show Safe Frame"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Safe Frame Settings"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("Render", "Render Properties…"), "zh", actions, run, notify)).toBe(true);
  expect(activateRhinoMenuItem(item("View", "Raytraced"), "zh", actions, run, notify)).toBe(true);
  for (const label of ["Parabola", "Hyperbola", "Catenary", "Conic"]) {
    expect(activateRhinoMenuItem(item("Curve", label), "zh", actions, run, notify, isMenuCommandPlanned("Curve", label, true))).toBe(true);
  }
  expect(render).toHaveBeenCalledTimes(1);
  expect(renderPreview).toHaveBeenCalledTimes(1);
  expect(renderWindow).toHaveBeenCalledTimes(1);
  expect(renderSafeFrame).toHaveBeenCalledTimes(1);
  expect(renderSafeFrameSettings).toHaveBeenCalledTimes(1);
  expect(renderProperties).toHaveBeenCalledTimes(1);
  expect(raytraced).toHaveBeenCalledTimes(1);
  expect(run.mock.calls.map(c => c[0])).toEqual(["BatchRenderNamedViews", "Parabola", "Hyperbola", "Catenary", "Conic"]);
  expect(notify).not.toHaveBeenCalled();
});
