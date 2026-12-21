import {renderToStaticMarkup} from "react-dom/server";
import {describe,expect,it} from "vitest";
import {DEFAULT_AIDS} from "../app/constants";
import RhinoStatusBar,{type RhinoStatusBarProps} from "./RhinoStatusBar";
import {availableStatusLayers,nextStatusLayerFocus} from "./RhinoStatusLayerMenu";

const base:RhinoStatusBarProps={
  cursorPos:[0,0,0],activeLayer:"Default",aids:DEFAULT_AIDS,selectedCount:0,totalObjects:0,lastCommand:null,isTauri:false,
  onToggleAid(){},onGumballModeChange(){},onRunCommand(){},
};
const layers=[{name:"Default"},{name:"Elements",visible:true,locked:false},{name:"Hidden",visible:false},{name:"Locked",locked:true}];

describe("Rhino status layer quick controls",()=>{
  it("announces the current layer popup as a keyboard-accessible menu button in both locales",()=>{
    const options={layers,onSelectActiveLayer(){},onOpenLayers(){}};
    const en=renderToStaticMarkup(<RhinoStatusBar {...base} {...options}/>);
    const zh=renderToStaticMarkup(<RhinoStatusBar {...base} {...options} language="zh-CN"/>);
    for(const markup of [en,zh]){
      expect(markup).toMatch(/<button[^>]*class="rhino-layer-pill"/);
      expect(markup).toContain('aria-haspopup="menu"');expect(markup).toContain('aria-expanded="false"');
    }
    expect(en).toContain("Active layer: Default");expect(en).toContain("Right-click to open Layers");
    expect(zh).toContain("当前图层：Default");expect(zh).toContain("右键打开图层面板");
    expect(renderToStaticMarkup(<RhinoStatusBar {...base}/>)).toContain('<span class="rhino-layer-pill"');
  });
  it("admits visible unlocked layer choices and implements the official first/last and arrow navigation",()=>{
    expect(availableStatusLayers(layers)).toEqual(["Default","Elements"]);
    expect(nextStatusLayerFocus("Home",1,2)).toBe(0);
    expect(nextStatusLayerFocus("End",0,2)).toBe(1);
    expect(nextStatusLayerFocus("ArrowDown",1,2)).toBe(0);
    expect(nextStatusLayerFocus("ArrowUp",0,2)).toBe(1);
    expect(nextStatusLayerFocus("ArrowUp",-1,2)).toBe(1);
    expect(nextStatusLayerFocus("Tab",1,2)).toBeUndefined();
    expect(nextStatusLayerFocus("Home",-1,0)).toBeUndefined();
  });
  it("renders only the available perspective focal length in millimetres independently of model units",()=>{
    const en=renderToStaticMarkup(<RhinoStatusBar {...base} units="ft" focalLengthMm={51.25}/>);
    const zh=renderToStaticMarkup(<RhinoStatusBar {...base} language="zh-CN" focalLengthMm={50}/>);
    expect(en).toContain("Focal length: 51.3 mm");expect(zh).toContain("焦距：50 mm");
    for(const focalLengthMm of [null,NaN,Infinity,0]){
      expect(renderToStaticMarkup(<RhinoStatusBar {...base} focalLengthMm={focalLengthMm}/>)).not.toContain("Focal length");
    }
  });
});
