import {expect,it,vi} from "vitest";
import {createPaneCameras,syncPaneCameraSizes,type PaneState} from "../viewport/cameraController";
import {paneRectForLayout} from "../viewport/osnap";
import {createWorkspaceLayoutLink as link,finishWorkspaceSplitter,workspaceSplitterRatioAt} from "./workspaceLayoutLink";
import {WORKSPACE_LAYOUT_KEY} from "./workspaceLayoutPreference";

function memory(value:string|null=null){
  let text=value;
  return {getItem:vi.fn((key:string)=>key===WORKSPACE_LAYOUT_KEY?text:null),
    setItem:vi.fn((key:string,data:string)=>{if(key===WORKSPACE_LAYOUT_KEY)text=data;}),
    read:()=>text?JSON.parse(text):null};
}
const baseline={mode:"split",ratio:.68} as const;
const press={pointerId:7,startX:500,startViewportWidth:680,totalWidth:1000,initialRatio:.68};

it("default-off host does not open, read or write preference storage",()=>{
  const open=vi.fn(()=>{throw Error("must never touch storage");});
  expect(link(false,"rhino",baseline,open)).toBeNull();
  expect(open).not.toHaveBeenCalled();
});

it("only bundled explicit 3D/Split choices are stored; Controls and automatic reveals just present the layout",()=>{
  const data=memory();
  const ui=link(true,"rhino",baseline,()=>data)!;
  expect(ui.initial).toBe(baseline);
  const firstSwitch=ui.activate("sketchup",baseline);
  expect(firstSwitch).toBe(baseline);
  expect(data.setItem).not.toHaveBeenCalled();
  const su=ui.choose(firstSwitch,"viewport");
  expect(su).toEqual({mode:"viewport",ratio:.68});
  expect(data.read()).toEqual({version:1,profiles:{sketchup:{mode:"viewport"}}});
  const rhino=ui.activate("rhino",su);
  expect(rhino).toBe(su);
  const rhinoExplicit=ui.choose(rhino,"split");
  expect(rhinoExplicit.mode).toBe("split");
  const recorded=ui.commitSplit(rhinoExplicit,.59);
  expect(recorded).toEqual({mode:"split",ratio:.59});
  // Host temporarily revealed a different layout for CAD/Open/command. It
  // did not route it through either method that represents explicit intent.
  const revealed={mode:"viewport",ratio:.59} as const;
  expect(ui.activate("sketchup",revealed).mode).toBe("viewport");
  expect(ui.activate("rhino",revealed)).toEqual(recorded);
  expect(data.setItem).toHaveBeenCalledTimes(3);
  expect(data.read()).toEqual({version:1,profiles:{rhino:{mode:"split",ratio:.59},sketchup:{mode:"viewport"}}});
});

it("restores a saved startup card only for the active mode and never remounts an absent viewport on switch",()=>{
  const data=memory('{"version":1,"profiles":{"sketchup":{"mode":"viewport"},"rhino":{"mode":"split","ratio":0.57}}}');
  expect(link(true,"rhino",baseline,()=>data)?.initial).toEqual({mode:"split",ratio:.57});
  expect(link(true,"sketchup",baseline,()=>data)?.initial).toEqual({mode:"viewport",ratio:.68});
  const noViewport={mode:"blueprint",ratio:.75} as const;
  const ui=link(true,"rhino",noViewport,()=>data)!;
  expect(ui.initial).toBe(noViewport);
  expect(ui.activate("sketchup",noViewport)).toBe(noViewport);
  expect(ui.activate("rhino",noViewport)).toBe(noViewport);
  expect(data.setItem).not.toHaveBeenCalled();
  expect(ui.choose(noViewport,"viewport")).toEqual({mode:"viewport",ratio:.75});
  expect(data.read()).toEqual({version:1,profiles:{rhino:{mode:"viewport",ratio:.57},sketchup:{mode:"viewport"}}});
});

it("persists the real local splitter release, not its preview, foreign pointer, canceled or zero travel",()=>{
  const data=memory();
  const ui=link(true,"rhino",baseline,()=>data)!;
  expect(workspaceSplitterRatioAt(press,440)).toBe(.62);
  expect(data.setItem).not.toHaveBeenCalled();
  expect(finishWorkspaceSplitter(press,9,440,false)).toBeNull();
  expect(finishWorkspaceSplitter(press,7,440,true)).toEqual({ratio:.68,save:false});
  expect(finishWorkspaceSplitter(press,7,500,false)).toEqual({ratio:.68,save:false});
  expect(data.setItem).not.toHaveBeenCalled();
  const done=finishWorkspaceSplitter(press,7,440,false)!;
  expect(done).toEqual({ratio:.62,save:true});
  const display=done.save?ui.commitSplit(baseline,done.ratio):baseline;
  expect(display.ratio).toBe(.62);
  expect(data.setItem).toHaveBeenCalledTimes(1);
  expect(data.read()).toEqual({version:1,profiles:{rhino:{ratio:.62}}});
  expect(ui.activate("sketchup",display).ratio).toBe(.62);
  expect(data.setItem).toHaveBeenCalledTimes(1);
});

it("storage denied while enabled still retains settings in memory for this workbench",()=>{
  const ui=link(true,"rhino",baseline,()=>{throw Error("storage disabled");})!;
  const a=ui.choose(baseline,"viewport");
  const b=ui.activate("sketchup",a);
  const c=ui.choose(b,"split");
  expect(c.mode).toBe("split");
  expect(ui.activate("rhino",c).mode).toBe("viewport");
});


it("the real viewport resize helper reframes only projection, not current camera pose, zoom or target",()=>{
  const canvas=Object.assign(new EventTarget(),{
    style:{},clientWidth:800,clientHeight:600,getRootNode:()=>new EventTarget(),
    setPointerCapture(){},releasePointerCapture(){},
  });
  const panes=createPaneCameras(canvas as unknown as HTMLElement,4/3);
  const projection=(pane:PaneState)=>pane.camera.projectionMatrix.toArray();
  try{
    for(const pane of panes.values()){
      pane.target.set(8,-2,11);
      pane.camera.position.set(20,10,30);
      pane.camera.lookAt(pane.target);
      pane.camera.zoom=1.7;
      pane.camera.updateProjectionMatrix();
    }
    const read=()=>[...panes.values()].map(p=>({position:p.camera.position.toArray(),rotation:p.camera.quaternion.toArray(),
      target:p.controls.target.toArray(),zoom:p.camera.zoom}));
    const original=read();
    const cameraObjects=[...panes.values()].map(p=>p.camera);
    const originalProjection=[...panes.values()].map(projection);
    const data=memory('{"version":1,"profiles":{"rhino":{"mode":"split","ratio":0.57},"sketchup":{"mode":"viewport"}}}');
    const ui=link(true,"sketchup",baseline,()=>data)!;
    const size=(wire:typeof ui.initial)=>wire.mode==="split"?Math.round(970*wire.ratio):970;
    const rect=(preset:Parameters<typeof paneRectForLayout>[1],w:number,h:number)=>paneRectForLayout("single",preset,w,h);
    const rhino=ui.activate("rhino",ui.initial);
    syncPaneCameraSizes(panes,size(rhino),600,rect);
    expect([...panes.values()].map(projection)).not.toEqual(originalProjection);
    expect(read()).toEqual(original);
    const sketchup=ui.activate("sketchup",rhino);
    syncPaneCameraSizes(panes,size(sketchup),600,rect);
    expect(read()).toEqual(original);
    [...panes.values()].forEach((p,i)=>expect(p.camera).toBe(cameraObjects[i]));
    expect(data.setItem).not.toHaveBeenCalled();
  }finally{panes.forEach(p=>p.controls.dispose());}
});
