import { describe, expect, it, vi } from "vitest";
import { bindGlobalKeyboard, type GlobalKeyboardPorts } from "./globalKeyboard";
import { exactPointDefinitionV2 } from "./exactPointCatalogV2";
import { startExactPointCommandV2 } from "./exactPointCommandV2";
import type { InteractiveSessionState } from "../types/blueprint";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";

class NodeTarget extends EventTarget{
  parent:NodeTarget|null=null;
  tagName="";
  isContentEditable=false;
  classList={contains:(_name:string)=>false};
  selectionStart=0;selectionEnd=0;value="";
  isWidget=false;dataset:Record<string,string>={};
  closest(){return this.isWidget?this:null;}
  contains(node:NodeTarget|null){for(let n=node;n;n=n.parent){if(n===this)return true;}return false;}
}

function fixture(optionsOpen=false,nativeDesktop=false){
  const doc=Object.assign(new EventTarget(),{body:new NodeTarget(),documentElement:new NodeTarget(),
    activeElement:null as NodeTarget|null,querySelector:vi.fn(()=>null as NodeTarget|null)});
  const win=new EventTarget(), pane=new NodeTarget(), input=new NodeTarget(), field=new NodeTarget(), canvas=new NodeTarget(), slider=new NodeTarget();
  input.tagName=field.tagName="INPUT";input.classList.contains=name=>name==="command-bar__input";
  canvas.tagName="CANVAS";canvas.dataset.modelViewport="true";slider.isWidget=true;
  doc.activeElement=input;
  const a={undo:vi.fn(),redo:vi.fn(),executeRaw:vi.fn(),repeatLast:vi.fn(),escape:vi.fn(),deleteSmart:vi.fn(),
    focusCommand:vi.fn(),copySelection:vi.fn(),pasteClipboard:vi.fn(),duplicateSelection:vi.fn(),
    acceptPrompt:vi.fn(),cancelPrompt:vi.fn()};
  const ports={
    actionsRef:{current:a}, optionsOpen,nativeDesktop,
    rhinoEditShortcut:vi.fn((_name:string)=>true),rhinoDisplayShortcut:vi.fn((_name:string)=>true),
    viewportCameraAction:vi.fn((_name:string)=>true),viewportDirectionLock:vi.fn(()=>false),
    openSketchUpMaterials:vi.fn(),
    toggleSketchUpXRay:vi.fn(),
    rhinoPlatformShortcut:vi.fn((_name:string)=>true), blueprintPane:()=>pane as unknown as HTMLElement,documentStore:{session:{}},
    layoutModeRef:{current:"split" as "split"|"viewport"},rhinoOptionsRef:{current:{appearance:{language:"en"}}},
    clipboardRef:{current:{meshes:[] as unknown[],curves:[] as unknown[]}},
    subdCagesRef:{current:new Map<unknown,unknown>()},sketchKeysBusy:{current:false},
    interactiveSessionRef:{current:null as GlobalKeyboardPorts["interactiveSessionRef"]["current"]},
    viewportProfile:vi.fn<()=>"rhino"|"sketchup">(()=>"rhino"),
    cancelInteractiveSession:vi.fn(),exactPreviewCancel:vi.fn<()=>boolean>(()=>false),log:vi.fn(),
    pointerOwner:{current:null},pencilEscapeHeld:{current:false},
  };
  const dom={doc:doc as unknown as Document,win:win as unknown as Window,
    isNode:(x:unknown):x is Node=>x instanceof NodeTarget,
    isCanvas:(x:unknown):x is HTMLCanvasElement=>x===canvas,
    isInputOrTextArea:(x:unknown)=>x===input||x===field};
  const stop=bindGlobalKeyboard(ports,dom);
  function emit(to:EventTarget,type:string,target:NodeTarget,init:Record<string,unknown>={}){
    const e=new Event(type,{bubbles:true,cancelable:true});
    Object.defineProperty(e,"target",{value:target});
    const {alreadyPrevented,...props}=init;
    Object.assign(e,props);
    if(alreadyPrevented)e.preventDefault();
    to.dispatchEvent(e);
    return e;
  }
  function key(key:string,target=input,init:Partial<KeyboardEvent>={}){
    return emit(win,"keydown",target,{key,code:"",ctrlKey:false,metaKey:false,altKey:false,shiftKey:false,repeat:false,...init});
  }
  return {doc,win,a,ports,pane,input,field,canvas,slider,stop,key,emit};
}

describe("App global keyboard listener integration",()=>{
  it("respects editing/IME and leaves browser function keys and prevented input alone",()=>{
    const f=fixture();
    f.input.value="typed command";
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(false);
    expect(f.key("s",f.input,{ctrlKey:true,isComposing:true}).defaultPrevented).toBe(false);
    expect(f.key("s",f.input,{ctrlKey:true,keyCode:229}).defaultPrevented).toBe(false);
    expect(f.key("Escape",f.input).defaultPrevented).toBe(false);
    f.key("F1",f.canvas,{code:"F1",ctrlKey:true});
    f.emit(f.win,"keydown",f.canvas,{key:"Escape",alreadyPrevented:true});
    expect(f.a.undo).not.toHaveBeenCalled();
    expect(f.a.escape).not.toHaveBeenCalled();
    expect(f.a.executeRaw).not.toHaveBeenCalled();
    f.stop();
  });
  it("routes empty command-line Undo/Redo and explicit Save to the latest App actions, not active text selection",()=>{
    const f=fixture();
    expect(f.key("z",f.field,{ctrlKey:true}).defaultPrevented).toBe(false);
    expect(f.key("ز",f.input,{code:"KeyZ",metaKey:true}).defaultPrevented).toBe(true);
    expect(f.a.undo).toHaveBeenCalledTimes(1);
    f.key("y",f.input,{ctrlKey:true});
    f.key("z",f.input,{shiftKey:true,ctrlKey:true});
    expect(f.a.redo).toHaveBeenCalledTimes(2);
    const next=vi.fn();f.ports.actionsRef.current={...f.a,executeRaw:next};
    f.key("s",f.field,{code:"KeyS",ctrlKey:true});
    f.key("s",f.input,{code:"KeyS",ctrlKey:true,shiftKey:true});
    expect(next.mock.calls).toEqual([["Save"]]);
    expect(f.key("a",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(false); // active field owns Ctrl+A
    f.stop();
  });
  it.each(["rhino", "sketchup"] as const)("preserves an actual whitespace command draft before %s clipboard and history shortcuts", profile => {
    const f=fixture();
    f.ports.viewportProfile.mockReturnValue(profile);
    f.ports.clipboardRef.current.meshes=[{}];
    f.input.value=" ";
    f.input.selectionStart=f.input.selectionEnd=1;
    for (const key of ["c", "v", "d", "z", "y", "h"]) {
      expect(f.key(key,f.input,{ctrlKey:true}).defaultPrevented).toBe(false);
    }
    expect(f.a.copySelection).not.toHaveBeenCalled();
    expect(f.a.pasteClipboard).not.toHaveBeenCalled();
    expect(f.a.duplicateSelection).not.toHaveBeenCalled();
    expect(f.a.undo).not.toHaveBeenCalled();
    expect(f.a.redo).not.toHaveBeenCalled();
    expect(f.a.executeRaw).not.toHaveBeenCalled();
    // Clearing the draft really does restore model actions.
    f.input.value="";
    f.input.selectionStart=f.input.selectionEnd=0;
    for (const key of ["c", "v", "d", "z", "y", "h"]) {
      expect(f.key(key,f.input,{ctrlKey:true}).defaultPrevented).toBe(true);
    }
    expect(f.a.copySelection).toHaveBeenCalledOnce();
    expect(f.a.pasteClipboard).toHaveBeenCalledOnce();
    expect(f.a.duplicateSelection).toHaveBeenCalledOnce();
    expect(f.a.undo).toHaveBeenCalledOnce();
    expect(f.a.redo).toHaveBeenCalledOnce();
    expect(f.a.executeRaw).toHaveBeenCalledWith("Hide");
    f.stop();
  });
  it.each([
    ["Points",2],["Polyline",2],["Curve",2],["InterpCrv",2],["NurbsCurve",2],
    ["Rectangle",1],["Polygon",1],["Circle",1],["CircleDiameter",1],["Circle3Pt",2],["Arc",2],["ArcCenter",2],["Ellipse",2],
    ["Helix",2],["Spiral",2],
  ] as const)("undoes %s draft points without touching document history",(commandName,pointCount)=>{
    const f=fixture();
    let draft=exactPointDefinitionV2(commandName)!.start(commandName==="Polygon"?"NumSides=6":"",
      {id:"geometry",plane:WORLD_TOP_CPLANE,units:"m"})!;
    const points=([[0,0,0],[2,0,0]] as const).slice(0,pointCount);
    for(const point of points){
      const next=draft.step({kind:"point",point:[...point]});
      if(!("step" in next))throw Error("Expected the accepted point to update the draft");
      draft=next;
    }
    const text=vi.fn((value:string)=>{
      const next=draft.step({kind:"text",text:value});
      if("step" in next)draft=next;
    });
    f.ports.interactiveSessionRef.current={commandName,exactCurveConstruction:{text,point:vi.fn(),preview:()=>null}};
    f.doc.activeElement=f.canvas;
    expect(f.key("z",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(draft.points).toEqual(points.slice(0,-1));
    f.doc.activeElement=f.input;
    f.input.value="100";
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(false);
    expect(text).toHaveBeenCalledTimes(1);
    f.input.value="";
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(draft.points).toEqual([]);
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(draft.points).toEqual([]);
    expect(text.mock.calls).toEqual([["Undo"],["Undo"],["Undo"]]);
    expect(f.a.undo).not.toHaveBeenCalled();
    f.ports.interactiveSessionRef.current=null;
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.a.undo).toHaveBeenCalledOnce();
    f.stop();
  });
  it("routes Ctrl+Z to document history after a single Point is placed",async()=>{
    const f=fixture(),lease={documentId:"doc",revision:2};
    const execute=vi.fn().mockResolvedValue({kind:"published"}),owner={controller:{execute}};
    const session:{current:InteractiveSessionState|null}={current:null};
    startExactPointCommandV2(exactPointDefinitionV2("Point")!,{
      name:"Point",raw:"",context:{id:"p",plane:WORLD_TOP_CPLANE,units:"m"},
      operation:{current:()=>lease,active:()=>owner} as never,current:()=>true,eligible:()=>true,
      session:()=>session.current,setSession:value=>{
        session.current=value;
        f.ports.interactiveSessionRef.current=value;
      },log:f.ports.log,
    });
    session.current!.exactCurveConstruction!.point([2,3,4]);
    await vi.waitFor(()=>expect(session.current).toBeNull());
    expect(execute.mock.calls).toEqual([[lease,{type:"point",id:"p",point:{x:2,y:3,z:4}}]]);
    expect(f.key("z",f.input,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.a.undo).toHaveBeenCalledOnce();
    f.stop();
  });
  it("routes Delete and Backspace through an empty focused command draft only",()=>{
    const f=fixture();
    expect(f.key("Delete").defaultPrevented).toBe(true);
    expect(f.key("Backspace").defaultPrevented).toBe(true);
    expect(f.key("Backspace",f.input,{repeat:true}).defaultPrevented).toBe(true);
    expect(f.a.deleteSmart).toHaveBeenCalledTimes(2);
    f.input.value="12";
    expect(f.key("Backspace").defaultPrevented).toBe(false); // edit the draft
    f.input.value=" ";
    f.input.selectionEnd=1;
    expect(f.key("Delete").defaultPrevented).toBe(false);
    f.input.selectionEnd=0;
    expect(f.key("Delete").defaultPrevented).toBe(false);
    f.input.value="";
    expect(f.key("Delete",f.field).defaultPrevented).toBe(false);
    expect(f.key("Delete",f.input,{isComposing:true}).defaultPrevented).toBe(false);
    expect(f.key("Delete",f.input,{ctrlKey:true}).defaultPrevented).toBe(false);
    f.doc.activeElement=f.field;
    expect(f.key("Delete").defaultPrevented).toBe(false);
    expect(f.a.deleteSmart).toHaveBeenCalledTimes(2);
    f.stop();
  });

  it("lets the working modal and native slider handle activation without synthesizing a command",()=>{
    const modal=fixture(true);
    expect(modal.key("s",modal.input,{ctrlKey:true}).defaultPrevented).toBe(false);
    expect(modal.a.executeRaw).not.toHaveBeenCalled();
    modal.stop();
    const f=fixture();
    for(const k of ["Tab","Enter"," "])expect(f.key(k,f.slider).defaultPrevented).toBe(false);
    expect(f.a.repeatLast).not.toHaveBeenCalled();
    expect(f.a.executeRaw).not.toHaveBeenCalled();
    f.stop();
  });
  it("prevents held Pencil Esc, held confirm, and held wall-preview Delete from affecting the next state",()=>{
    const f=fixture();
    f.ports.interactiveSessionRef.current={commandName:"Line",sketchPencil:true};
    f.key("Escape",f.canvas);
    f.ports.interactiveSessionRef.current=null;
    f.key("Escape",f.canvas,{repeat:true});
    expect(f.a.escape).toHaveBeenCalledTimes(1);
    f.key("Escape",f.canvas);
    expect(f.a.escape).toHaveBeenCalledTimes(2);
    f.key("Enter",f.canvas);f.key("Enter",f.canvas,{repeat:true});
    expect(f.a.repeatLast).toHaveBeenCalledTimes(1);
    f.ports.exactPreviewCancel.mockReturnValueOnce(true);
    f.key("Delete",f.canvas);f.key("Delete",f.canvas,{repeat:true});
    expect(f.ports.exactPreviewCancel).toHaveBeenCalledTimes(1);
    expect(f.a.deleteSmart).not.toHaveBeenCalled();
    f.key("Delete",f.canvas);
    expect(f.a.deleteSmart).toHaveBeenCalledTimes(1);
    f.stop();
  });
  it("requires real active SketchUp canvas and leaves native modals and stale Blueprint focus isolated",()=>{
    const f=fixture();f.ports.viewportProfile.mockReturnValue("sketchup");
    f.doc.activeElement=f.canvas;
    f.key("l",f.canvas);expect(f.a.executeRaw).toHaveBeenCalledWith("Line");
    f.doc.querySelector.mockReturnValueOnce(new NodeTarget());
    f.key("r",f.canvas);expect(f.a.executeRaw).not.toHaveBeenCalledWith("Rectangle");
    const node=new NodeTarget();node.parent=f.pane;
    const graphCopy=vi.fn((event:Event)=>{(event as Event&{message?:string}).message="Copied Blueprint nodes.";});
    f.pane.addEventListener("tomo3d:blueprint-copy",graphCopy);
    f.emit(f.doc,"pointerdown",node);
    f.key("c",f.canvas,{ctrlKey:true});
    expect(f.a.copySelection).not.toHaveBeenCalled();
    expect(graphCopy).toHaveBeenCalledOnce();
    expect(f.ports.log).toHaveBeenCalledTimes(1);
    f.ports.documentStore.session={};
    f.key("c",f.canvas,{ctrlKey:true});
    expect(f.a.copySelection).toHaveBeenCalledTimes(1);
    f.emit(f.doc,"pointerdown",node);f.emit(f.win,"blur",f.canvas);
    f.key("c",f.canvas,{ctrlKey:true});expect(f.a.copySelection).toHaveBeenCalledTimes(2);
    expect(graphCopy).toHaveBeenCalledOnce();
    f.stop();
  });
  it("routes SketchUp single-key tools, Shift+Z, view history and group chords on a focused canvas",()=>{
    const f=fixture();f.ports.viewportProfile.mockReturnValue("sketchup");f.doc.activeElement=f.canvas;
    for(const [key,name] of [["a","Arc"],["t","Distance"],["f","Offset"],["e","Delete"],["g","Group"]] as const){
      expect(f.key(key,f.canvas).defaultPrevented).toBe(true);
      expect(f.a.executeRaw).toHaveBeenCalledWith(name);
    }
    expect(f.key("Z",f.canvas,{shiftKey:true}).defaultPrevented).toBe(true);
    expect(f.key("Home",f.canvas).defaultPrevented).toBe(true);
    expect(f.key("End",f.canvas).defaultPrevented).toBe(true);
    expect(f.a.executeRaw.mock.calls.map(([name])=>name)).toEqual(["Arc","Distance","Offset","Delete","Group","ZoomExtents"]);
    expect(f.ports.viewportCameraAction.mock.calls.map(([name])=>name)).toEqual(["undoView","redoView"]);
    expect(f.key("g",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.key("G",f.canvas,{ctrlKey:true,shiftKey:true}).defaultPrevented).toBe(true);
    expect(f.a.executeRaw.mock.calls.slice(6).map(([name])=>name)).toEqual(["Group","Ungroup"]);
    f.stop();
  });
  it("cleans up the actual keydown and all captured DOM listeners with matching callbacks/capture",()=>{
    const f=fixture();f.stop();
    const aa=vi.spyOn(f.doc,"addEventListener"),rr=vi.spyOn(f.doc,"removeEventListener");
    const wa=vi.spyOn(f.win,"addEventListener"),wr=vi.spyOn(f.win,"removeEventListener");
    const dom={doc:f.doc as unknown as Document,win:f.win as unknown as Window,
      isNode:(x:unknown):x is Node=>x instanceof NodeTarget,
      isCanvas:(_x:unknown):_x is HTMLCanvasElement=>false,isInputOrTextArea:()=>false};
    const cleanup=bindGlobalKeyboard(f.ports,dom);
    expect(aa.mock.calls.map(([n,_,capture])=>[n,capture])).toEqual([["pointerdown",true],["focusin",true]]);
    expect(wa.mock.calls.map(([n])=>n)).toEqual(["blur","keydown","keyup"]);
    cleanup();
    expect(rr.mock.calls).toEqual(aa.mock.calls);
    expect(wr.mock.calls).toEqual(wa.mock.calls);
    f.key("z",f.canvas,{ctrlKey:true});expect(f.a.undo).not.toHaveBeenCalled();
  });
});


describe("Rhino-only keyboard ownership",()=>{
  it("uses the precise edit chords and leaves their defaults untouched in text and neutral focus",()=>{
    const f=fixture(),control={ctrlKey:true};
    f.doc.activeElement=f.canvas;
    const keys=[
      ["g",{}, "Group"],["g",{shiftKey:true},"Ungroup"],["j",{},"Join"],
      ["x",{},"Cut"],["l",{},"Lock"],["l",{altKey:true},"UnlockAll"],["l",{shiftKey:true},"UnlockSelected"],
      ["h",{shiftKey:true},"ShowSelected"],["s",{shiftKey:true},"Split"],["b",{},"Block"],
    ] as const;
    for(const [key, extra] of keys)expect(f.key(key,f.canvas,{...control,...extra}).defaultPrevented).toBe(true);
    expect(f.ports.rhinoEditShortcut.mock.calls.map(([name])=>name)).toEqual(keys.map(x=>x[2]));
    f.doc.activeElement=f.field;
    for(const [key,extra] of keys)expect(f.key(key,f.field,{...control,...extra}).defaultPrevented).toBe(false);
    f.doc.activeElement=f.doc.body;
    expect(f.key("b",f.doc.body,control).defaultPrevented).toBe(false);
    expect(f.a.executeRaw).not.toHaveBeenCalled();
    expect(f.ports.rhinoEditShortcut).toHaveBeenCalledTimes(keys.length);
    f.stop();
  });

  it("compiles only a genuinely focused Blueprint and never double-routes Blueprint editing",()=>{
    const f=fixture(),inside=new NodeTarget();inside.parent=f.pane;f.doc.activeElement=inside;
    expect(f.key("b",inside,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.a.executeRaw.mock.calls).toEqual([["Build"]]);
    f.field.parent=f.pane;f.doc.activeElement=f.field;
    expect(f.key("b",f.doc.body,{ctrlKey:true}).defaultPrevented).toBe(false);
    f.doc.activeElement=inside;
    for(const k of ["g","z","y","d"])expect(f.key(k,inside,{ctrlKey:true}).defaultPrevented).toBe(false);
    expect(f.ports.rhinoEditShortcut).not.toHaveBeenCalled();expect(f.a.undo).not.toHaveBeenCalled();
    expect(f.a.duplicateSelection).not.toHaveBeenCalled();
    f.doc.activeElement=f.canvas;f.emit(f.doc,"pointerdown",inside);f.ports.documentStore.session={};
    expect(f.key("b",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.ports.rhinoEditShortcut.mock.calls).toEqual([["Block"]]);
    expect(f.a.executeRaw).toHaveBeenCalledTimes(1);
    f.stop();
  });

  it("selects the five actual display modes and guards AltGraph, repeat, IME, and modal focus",()=>{
    const f=fixture(),chord={ctrlKey:true,altKey:true};f.doc.activeElement=f.canvas;
    for(const k of ["w","s","r","g","x"])expect(f.key(k,f.canvas,chord).defaultPrevented).toBe(true);
    expect(f.ports.rhinoDisplayShortcut.mock.calls.map(([name])=>name)).toEqual(["wireframe","shaded","rendered","ghosted","xray"]);
    expect(f.key("s",f.canvas,{...chord,getModifierState:(name:string)=>name==="AltGraph"}).defaultPrevented).toBe(false);
    f.key("s",f.canvas,{...chord,repeat:true});f.key("s",f.canvas,{...chord,isComposing:true});
    f.doc.querySelector.mockReturnValue(new NodeTarget());f.key("s",f.canvas,chord);
    expect(f.ports.rhinoDisplayShortcut).toHaveBeenCalledTimes(5);
    f.stop();
  });

  it("hands camera and direction to real claiming ports and leaves browser-reserved keys",()=>{
    const f=fixture();f.doc.activeElement=f.canvas;
    expect(f.key("m",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.key("Home",f.canvas).defaultPrevented).toBe(true);
    expect(f.key("End",f.canvas).defaultPrevented).toBe(true);
    expect(f.ports.viewportCameraAction.mock.calls.map(([key])=>key)).toEqual(["maximize","undoView","redoView"]);
    f.ports.viewportDirectionLock.mockReturnValue(true);
    f.ports.subdCagesRef.current.set("legacy",{});
    expect(f.key("Tab",f.canvas).defaultPrevented).toBe(true);
    expect(f.key("Tab",f.canvas,{repeat:true}).defaultPrevented).toBe(true);
    expect(f.ports.viewportDirectionLock).toHaveBeenCalledOnce();
    expect(f.a.executeRaw).not.toHaveBeenCalledWith("SubDTab");
    f.ports.viewportCameraAction.mockReturnValue(false);
    expect(f.key("Home",f.canvas).defaultPrevented).toBe(false);
    for(const k of ["F1","F5","F11","F12"])expect(f.key(k,f.canvas,{code:k}).defaultPrevented).toBe(false);
    expect(f.key("F10",f.canvas,{code:"F10"}).defaultPrevented).toBe(true);
    expect(f.key("F10",f.canvas,{code:"F10",repeat:true}).defaultPrevented).toBe(true);
    expect(f.key("F8",f.canvas,{code:"F8",repeat:true}).defaultPrevented).toBe(false);
    f.emit(f.win,"keyup",f.canvas,{key:"F10",code:"F10"});
    expect(f.key("F10",f.canvas,{code:"F10",repeat:true}).defaultPrevented).toBe(false);
    expect(f.ports.rhinoPlatformShortcut.mock.calls).toEqual([["PointsOn"]]);
    expect(f.key("t",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(false);
    f.stop();
  });

  it("preserves SketchUp bindings and delegates native-only platform IDs without fake web handling",()=>{
    const old=fixture();old.ports.viewportProfile.mockReturnValue("sketchup");old.doc.activeElement=old.canvas;
    old.key("s",old.canvas,{ctrlKey:true,shiftKey:true});old.key("b",old.canvas,{ctrlKey:true});
    expect(old.a.executeRaw.mock.calls).toEqual([["ZoomSelected"],["Build"]]);
    expect(old.ports.rhinoEditShortcut).not.toHaveBeenCalled();old.stop();
    const desktop=fixture(false,true);desktop.doc.activeElement=desktop.canvas;
    for(const [key,init] of [["F11",{code:"F11"}],["F1",{code:"F1",ctrlKey:true}],["t",{code:"KeyT",ctrlKey:true}]] as const)
      expect(desktop.key(key,desktop.canvas,init).defaultPrevented).toBe(true);
    expect(desktop.ports.rhinoPlatformShortcut.mock.calls.map(([name])=>name)).toEqual(["PointsOff","MaxTop","Trim"]);
    desktop.stop();
  });
  it("routes the Rhino camera keys only to the focused model (never text or Blueprint)",()=>{
    const f=fixture();f.doc.activeElement=f.canvas;
    const keys=[
      ["ArrowLeft",{},"rotateLeft"],["ArrowRight",{shiftKey:true},"panRight"],
      ["ArrowUp",{ctrlKey:true},"panUp"],["ArrowDown",{},"rotateDown"],
      ["PageUp",{},"zoomIn"],["PageDown",{},"zoomOut"],["PageUp",{ctrlKey:true},"dollyIn"],
      ["PageDown",{ctrlKey:true},"dollyOut"],["PageUp",{shiftKey:true},"lensIn"],
      ["PageDown",{shiftKey:true},"lensOut"],["PageUp",{ctrlKey:true,shiftKey:true},"tiltLeft"],
      ["PageDown",{ctrlKey:true,shiftKey:true},"tiltRight"],
      ["e",{code:"KeyE",ctrlKey:true,altKey:true},"zoomAllExtents"],
      ["e",{code:"KeyE",ctrlKey:true,shiftKey:true},"zoomExtents"],
    ] as const;
    for(const [key,init] of keys)expect(f.key(key,f.canvas,init).defaultPrevented).toBe(true);
    expect(f.ports.viewportCameraAction.mock.calls.map(([a])=>a)).toEqual(keys.map(k=>k[2]));
    expect(f.key("ArrowRight",f.canvas,{ctrlKey:true,shiftKey:true}).defaultPrevented).toBe(false);
    expect(f.key("PageUp",f.canvas,{altKey:true}).defaultPrevented).toBe(false);
    f.doc.activeElement=f.input;
    expect(f.key("ArrowLeft",f.input).defaultPrevented).toBe(false);
    f.doc.activeElement=f.pane;
    expect(f.key("e",f.pane,{ctrlKey:true,altKey:true}).defaultPrevented).toBe(false);
    f.ports.viewportProfile.mockReturnValue("sketchup");
    f.doc.activeElement=f.canvas;
    expect(f.key("PageUp",f.canvas).defaultPrevented).toBe(false);
    expect(f.ports.viewportCameraAction).toHaveBeenCalledTimes(keys.length);
    f.stop();
  });

  it("opens SketchUp Materials on bare B key on focused canvas and cancels active drawing tool",()=>{
    const f=fixture();
    f.ports.viewportProfile.mockReturnValue("sketchup");
    f.doc.activeElement=f.canvas;
    f.ports.interactiveSessionRef.current={commandName:"Line"};
    expect(f.key("b",f.canvas).defaultPrevented).toBe(true);
    expect(f.ports.cancelInteractiveSession).toHaveBeenCalledTimes(1);
    expect(f.ports.openSketchUpMaterials).toHaveBeenCalledTimes(1);
    f.stop();
  });

  it("toggles SketchUp X-Ray on K without cancelling an active drawing tool and forwards * and / to the command bar", () => {
    const f = fixture();
    f.ports.viewportProfile.mockReturnValue("sketchup");
    f.doc.activeElement = f.canvas;
    f.ports.interactiveSessionRef.current = { commandName: "Line" };
    const k = f.key("k", f.canvas);
    expect(k.defaultPrevented).toBe(true);
    expect(f.ports.toggleSketchUpXRay).toHaveBeenCalledTimes(1);
    expect(f.ports.cancelInteractiveSession).not.toHaveBeenCalled();

    f.ports.interactiveSessionRef.current = null;
    expect(f.key("*", f.canvas).defaultPrevented).toBe(true);
    expect(f.a.focusCommand).toHaveBeenCalledWith("*");
    expect(f.key("/", f.canvas).defaultPrevented).toBe(true);
    expect(f.a.focusCommand).toHaveBeenCalledWith("/");
    f.stop();
  });
});

describe("Blueprint-local graph clipboard ownership",()=>{
  it.each(["rhino","sketchup"] as const)("routes copy/paste from the actual %s graph pane without CAD clipboard calls", profile=>{
    const f=fixture(); f.ports.viewportProfile.mockReturnValue(profile);
    const graphNode=new NodeTarget();graphNode.parent=f.pane;f.doc.activeElement=graphNode;
    const copy=vi.fn(),paste=vi.fn();
    f.pane.addEventListener("tomo3d:blueprint-copy",copy);f.pane.addEventListener("tomo3d:blueprint-paste",paste);
    expect(f.key("c",graphNode,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(f.key("v",graphNode,{ctrlKey:true}).defaultPrevented).toBe(true);
    expect(copy).toHaveBeenCalledOnce();expect(paste).toHaveBeenCalledOnce();
    f.key("v",graphNode,{ctrlKey:true,repeat:true});
    expect(paste).toHaveBeenCalledOnce();
    expect(f.a.copySelection).not.toHaveBeenCalled();expect(f.a.pasteClipboard).not.toHaveBeenCalled();f.stop();
  });
  it("retains Blueprint pointer ownership without hijacking typed text or a later model pointer",()=>{
    const f=fixture(),graphNode=new NodeTarget();graphNode.parent=f.pane;
    const copy=vi.fn();f.pane.addEventListener("tomo3d:blueprint-copy",copy);
    f.emit(f.doc,"pointerdown",graphNode);
    expect(f.key("c",f.input,{ctrlKey:true}).defaultPrevented).toBe(true);expect(copy).toHaveBeenCalledOnce();
    f.input.value="text";expect(f.key("c",f.input,{ctrlKey:true}).defaultPrevented).toBe(false);expect(copy).toHaveBeenCalledOnce();
    f.emit(f.doc,"pointerdown",f.canvas);f.doc.activeElement=f.canvas;
    f.key("c",f.canvas,{ctrlKey:true});expect(f.a.copySelection).toHaveBeenCalledOnce();expect(copy).toHaveBeenCalledOnce();f.stop();
  });
});
