import { describe, expect, it, vi } from "vitest";
import { bindGlobalKeyboard } from "./globalKeyboard";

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

function fixture(optionsOpen=false){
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
    actionsRef:{current:a}, optionsOpen, blueprintPane:()=>pane as unknown as HTMLElement,documentStore:{session:{}},
    layoutModeRef:{current:"split" as "split"|"viewport"},rhinoOptionsRef:{current:{appearance:{language:"en"}}},
    clipboardRef:{current:{meshes:[] as unknown[],curves:[] as unknown[]}},
    subdCagesRef:{current:new Map<unknown,unknown>()},sketchKeysBusy:{current:false},
    interactiveSessionRef:{current:null as null|{commandName:string;sketchPencil?:boolean}},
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
    expect(next.mock.calls).toEqual([["Save"],["ZoomSelected"]]);
    expect(f.key("a",f.canvas,{ctrlKey:true}).defaultPrevented).toBe(false); // active field owns Ctrl+A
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
    f.emit(f.doc,"pointerdown",node);
    f.key("c",f.canvas,{ctrlKey:true});
    expect(f.a.copySelection).not.toHaveBeenCalled();
    expect(f.ports.log).toHaveBeenCalledTimes(1);
    f.ports.documentStore.session={};
    f.key("c",f.canvas,{ctrlKey:true});
    expect(f.a.copySelection).toHaveBeenCalledTimes(1);
    f.emit(f.doc,"pointerdown",node);f.emit(f.win,"blur",f.canvas);
    f.key("c",f.canvas,{ctrlKey:true});expect(f.a.copySelection).toHaveBeenCalledTimes(2);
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
    expect(wa.mock.calls.map(([n])=>n)).toEqual(["blur","keydown"]);
    cleanup();
    expect(rr.mock.calls).toEqual(aa.mock.calls);
    expect(wr.mock.calls).toEqual(wa.mock.calls);
    f.key("z",f.canvas,{ctrlKey:true});expect(f.a.undo).not.toHaveBeenCalled();
  });
});
