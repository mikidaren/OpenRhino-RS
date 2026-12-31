import {expect,it,vi} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {findCommandSpec} from "../../rhino/commands";
import {SketchupToolStrip} from "../SketchupToolStrip";
import {SKETCHUP_MAIN_TOOL_GROUPS,SKETCHUP_SECONDARY_TOOL_GROUPS,SKETCHUP_TOOL_PRESETS} from "./sketchupToolCatalog";

const left=SKETCHUP_MAIN_TOOL_GROUPS.flatMap(g=>g.tools);
const right=SKETCHUP_SECONDARY_TOOL_GROUPS.flatMap(g=>g.tools);
it("keeps the verified twenty tool pairs and uses only real command names",()=>{
  expect(left).toHaveLength(40);
  expect(left.slice(0,6).map(t=>t.id)).toEqual(["select","lasso","paint","eraser","component","tag"]);
  expect(left.slice(38).map(t=>t.id)).toEqual(["look","section"]);
  expect(right.slice(0,4).map(t=>t.id)).toEqual(["group","ungroup","hide","show"]);
  const mapped=[...left,...right].flatMap(t=>"command"in t?[t.command]:[]);
  for(const cmd of [...mapped,...Object.values(SKETCHUP_TOOL_PRESETS).flatMap(list=>list.map(({command})=>command))])expect(findCommandSpec(cmd)?.name,cmd).toBe(cmd);
  expect(right.flatMap(t=>"command"in t?[t.command]:[])).toEqual(["Group","Ungroup","Hide","Show","BooleanIntersection","BooleanUnion","BooleanDifference","BooleanSplit","SelAll","SelNone","Undo","Redo"]);
  expect(left.length+right.length).toBe(54);expect([...left,...right].filter(t=>"unavailable" in t)).toHaveLength(7);
});
it("keeps unsupported tools disabled and materials falls back truthfully",()=>{
  const base={language:"en" as const,activeCommand:"Rectangle",onRunCommand:vi.fn(),onSelect:vi.fn()};
  const html=renderToStaticMarkup(<SketchupToolStrip {...base} onProperties={()=>{}}/>);
  expect(html).toMatch(/data-sketchup-tool="rectangle"[^>]*aria-pressed="true"/);
  expect(html).toMatch(/data-sketchup-tool="subtract"[^>]*data-command="BooleanDifference"/);
  expect(html).toMatch(/data-sketchup-tool="shell"[^>]*aria-disabled="true"/);
  expect(html).toMatch(/data-sketchup-tool="trim"[^>]*aria-disabled="true"/);
  expect(html).not.toContain("data-sketchup-tool=\"letters\"");
  expect(html).toContain("Open the existing Properties panel; does not paint faces.");
  const materials=renderToStaticMarkup(<SketchupToolStrip {...base} onMaterials={()=>{}} onProperties={()=>{}}/>);
  expect(materials).toContain("Choose a finish in Materials to paint a face (B).");
  expect(materials).not.toContain("Open the existing Properties panel");
  expect(base.onRunCommand).not.toHaveBeenCalled();
});

it("offers reversible view/work-plane choices and never writes an angle on the initial click",()=>{
  const lookup=(id:string)=>left.find(tool=>tool.id===id);
  expect(lookup("orbit")).toMatchObject({preset:"camera"});
  expect(lookup("axes")).toMatchObject({preset:"cplane"});
  expect(lookup("zoom")).toMatchObject({command:"ZoomSelected"});
  expect(lookup("angle")).toMatchObject({command:"DimAngle"});
  expect(findCommandSpec("DimAngle")?.interactive).toBe(true);
  for(const id of ["lasso","freehand","text3","camera","walk"]) expect(lookup(id)).toHaveProperty("unavailable");
  const commandById=new Map([...left,...right].map(tool=>[tool.id,tool]));
  for(const [id,command] of [["eraser","Delete"],["offset","Offset"],["sweep","Sweep1"],["flip","Mirror"],["subtract","BooleanDifference"],["split","BooleanSplit"]] as const)
    expect(commandById.get(id)).toMatchObject({command});
  expect(commandById.get("rotated")).toMatchObject({command:"Rectangle",args:"_3Point"});
  expect(commandById.get("arcThree")).toMatchObject({command:"Arc",args:"_StartPoint _ThroughPoint"});
  expect(commandById.get("paint")).toMatchObject({key:"B"});
  expect(lookup("zoomWindow")).toHaveProperty("missing");
  expect(lookup("previous")).toHaveProperty("missing");
  const base={language:"en" as const,activeCommand:"Rectangle",onRunCommand:vi.fn(),onSelect:vi.fn()};
  const html=renderToStaticMarkup(<SketchupToolStrip {...base} onProperties={()=>{}}/>);
  expect(html).toMatch(/data-sketchup-tool="zoomWindow"[^>]*aria-disabled="true"[^>]*disabled=""/);
  expect(html).toMatch(/data-sketchup-tool="previous"[^>]*aria-disabled="true"[^>]*disabled=""/);
  const withCallbacks=renderToStaticMarkup(<SketchupToolStrip {...base} onZoomWindow={()=>{}} onPreviousView={()=>{}} onPan={()=>{}} onFov={()=>{}} onLook={()=>{}}/>);
  for(const id of ["pan","fov","look"]){expect(lookup(id)).toHaveProperty("action");expect(withCallbacks).not.toMatch(new RegExp(`data-sketchup-tool="${id}"[^>]*disabled=`));}
  expect(withCallbacks).not.toMatch(/data-sketchup-tool="zoomWindow"[^>]*aria-disabled="true"/);
  expect(withCallbacks).not.toMatch(/data-sketchup-tool="zoomWindow"[^>]*disabled=""/);
  expect(withCallbacks).not.toMatch(/data-sketchup-tool="previous"[^>]*aria-disabled="true"/);
  expect(withCallbacks).not.toMatch(/data-sketchup-tool="previous"[^>]*disabled=""/);
});


it("opens a native Components dialog rather than inserting a fallback definition",()=>{
  const callbacks={onPrepareComponents:()=>({entries:[],canCreate:false,create:vi.fn(),choose:vi.fn()})};
  const markup=renderToStaticMarkup(<SketchupToolStrip language="en" activeCommand="ComponentInsert" onRunCommand={vi.fn()} onSelect={vi.fn()} {...callbacks}/>);
  expect(markup).toMatch(/data-sketchup-tool="component"[^>]*aria-label="Components"[^>]*aria-haspopup="dialog"[^>]*aria-pressed="true"/);
  expect(markup).not.toMatch(/data-sketchup-tool="component"[^>]*data-command="(?:Block|Insert)"/);
});
