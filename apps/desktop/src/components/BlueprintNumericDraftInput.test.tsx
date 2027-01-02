import type { ComponentProps } from "react";
import { expect, it, vi } from "vitest";
import { NumericDraftInput } from "./BlueprintCanvas";
import { isLengthField } from "../core/blueprint/lengthDraft";

const hooks=vi.hoisted(()=>({cursor:0,slots:[] as unknown[]}));
vi.mock("react",async(importOriginal)=>{
  const actual=await importOriginal<typeof import("react")>();
  return {...actual,useState:(initial:unknown)=>{
    const index=hooks.cursor++;
    if(!(index in hooks.slots))hooks.slots[index]=typeof initial==="function"?initial():initial;
    return [hooks.slots[index],(update:unknown)=>{
      hooks.slots[index]=typeof update==="function"?update(hooks.slots[index]):update;
    }];
  },useRef:(value:unknown)=>{
    const index=hooks.cursor++;
    return hooks.slots[index]??={current:value};
  }};
});

type DomInput={value:string;select():void;blur():void};
type Field={
  value:string;
  onFocus(e:{currentTarget:DomInput}):void;
  onChange(e:{currentTarget:DomInput}):void;
  onBlur(e:{currentTarget:DomInput}):void;
  onKeyDown(e:{key:string;currentTarget:DomInput;nativeEvent:KeyboardEvent;stopPropagation():void;preventDefault():void}):void;
};

// Drive the real editor's handlers with deliberate render boundaries, not a
// physical browser. The rapid sequence also covers a change and confirm
// arriving before React delivers the next parent value to the field.
function field(current:()=>ComponentProps<typeof NumericDraftInput>){
  hooks.slots=[];
  const dom:DomInput={value:"",select(){},blur(){throw Error("No blur target");}};
  const render=()=>{
    hooks.cursor=0;
    const input=NumericDraftInput(current()).props as Field;
    dom.value=input.value;
    return input;
  };
  const keyFrom=(input:Field,key:string)=>{
    dom.blur=()=>input.onBlur({currentTarget:dom});
    input.onKeyDown({key,currentTarget:dom,nativeEvent:{} as KeyboardEvent,
      stopPropagation(){},preventDefault(){}});
    render();
  };
  const type=(input:Field,value:string)=>{
    dom.value=value;
    input.onChange({currentTarget:dom});
  };
  return {
    render,focus:()=>render().onFocus({currentTarget:dom}),
    blur:()=>render().onBlur({currentTarget:dom}),
    change:(value:string)=>{type(render(),value);render();},
    key:(key:string)=>keyFrom(render(),key),
    changeAndEnter:(value:string)=>{const input=render();type(input,value);keyFrom(input,"Enter");},
  };
}

it("does not write a rounded slider caption when focused then blurred or confirmed without an edit",()=>{
  const commit=vi.fn();
  const input=field(()=>({value:.01234549,onCommit:commit}));
  expect(input.render().value).toBe("0.012345");
  input.focus();
  input.blur();
  input.focus();
  input.key("Enter");
  expect(commit).not.toHaveBeenCalled();
});

it("publishes exact ordinary typing live and does not write compensated or duplicate values on Enter",()=>{
  let value=.01234549;
  const commit=vi.fn((next:number)=>{value=next;});
  const input=field(()=>({value,onCommit:commit}));
  input.focus();
  input.change("0.01543249");
  expect(value).toBe(.01543249);
  input.key("Enter");
  expect(commit.mock.calls).toEqual([[.01543249]]);
  input.focus();
  input.change("0.01652491");
  input.changeAndEnter("0.02222249");
  expect(commit.mock.calls).toEqual([[.01543249],[.01652491],[.02222249]]);
  expect(value).toBe(.02222249);
});

it("keeps live Escape rollback and a valid ordinary blur without a second history write",()=>{
  let value=.01234549;
  const commit=vi.fn((next:number)=>{value=next;});
  const input=field(()=>({value,onCommit:commit}));
  input.focus();
  input.change("0.01543249");
  input.key("Escape");
  expect(value).toBe(.01234549);
  input.focus();
  input.change("0.01888849");
  input.blur();
  expect(value).toBe(.01888849);
  expect(commit.mock.calls).toEqual([[.01543249],[.01234549],[.01888849]]);
});

it("still commits an exact literal at confirmation and leaves a canceled literal unchanged",()=>{
  let value=.01234549;
  const commit=vi.fn((next:number)=>{value=next;});
  const input=field(()=>({value,literal:true,onCommit:commit}));
  input.focus();
  input.change("0.01543249");
  expect(commit).not.toHaveBeenCalled();
  input.key("Enter");
  expect(value).toBe(.01543249);
  input.focus();
  input.change("0.02222249");
  input.key("Escape");
  expect(commit.mock.calls).toEqual([[.01543249]]);
});

it("still commits complete length suffixes exactly once and never parses an untouched or canceled length",()=>{
  let value=.01234549;
  const commit=vi.fn((next:number)=>{value=next;});
  const notice=vi.fn();
  const input=field(()=>({value,onCommit:commit,lengthNotice:notice}));
  input.focus();
  input.key("Enter");
  expect(commit).not.toHaveBeenCalled();
  expect(notice).not.toHaveBeenCalled();
  input.focus();
  input.change("600mm");
  expect(commit).not.toHaveBeenCalled();
  input.key("Enter");
  expect(commit.mock.calls).toEqual([[.6]]);
  input.focus();
  input.change("1e");
  input.blur();
  input.focus();
  input.change("1200mm");
  input.key("Escape");
  expect(value).toBe(.6);
  expect(commit.mock.calls).toEqual([[.6]]);
  expect(notice.mock.calls).toEqual([[false],[true]]);
});


it("commits Sweep2 signed thickness in metres or millimetres only on confirmation",()=>{
  let value=.2;
  const commit=vi.fn((next:number)=>{value=next;});
  const notice=vi.fn();
  const input=field(()=>({value,onCommit:commit,lengthNotice:isLengthField("nurbs.sweep2","thickness")?notice:undefined}));
  for(const [draft,expected] of [["350mm",.35],["-350mm",-.35],[".35",.35],["0",0]] as const){
    const before=commit.mock.calls.length;
    input.focus();
    input.change(draft);
    expect(commit.mock.calls.length).toBe(before);
    input.key("Enter");
    expect(value).toBe(expected);
    expect(commit.mock.calls.length).toBe(before+1);
  }
  expect(notice).not.toHaveBeenCalled();
  input.focus();
  input.change("-350mm");
  input.key("Escape");
  expect(value).toBe(0);
  expect(commit.mock.calls).toEqual([[.35],[-.35],[.35],[0]]);
});
