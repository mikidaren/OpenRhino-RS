import {beforeEach, expect, it, vi} from "vitest";
import {TomoAIPanel} from "./TomoAIPanel";

const hooks=vi.hoisted(()=>{
  let index=0;
  let slots:unknown[]=[];
  let effects:(()=>unknown)[]=[];
  function position<T>(init:()=>T):[number,T] {
    const i=index++;
    if (!(i in slots)) slots[i]=init();
    return [i,slots[i] as T];
  }
  return {
    restart(){index=0;slots=[];effects=[];},
    render(){index=0;effects=[];},
    useEffect(effect:()=>unknown){effects.push(effect);},
    flushEffects(){for(const effect of effects)effect();},
    useRef<T>(value:T){return position(()=>({current:value}))[1];},
    useState<T>(init:T|(()=>T)){
      const [i,value]=position(()=>typeof init==="function" ? (init as ()=>T)() : init);
      const set=(next:T|((previous:T)=>T))=>{
        slots[i]=typeof next==="function" ? (next as (previous:T)=>T)(slots[i] as T) : next;
      };
      return [value,set];
    },
  };
});
vi.mock("react",async original=>({
  ...await original<typeof import("react")>(),
  useRef:hooks.useRef,useState:hooks.useState,
  useMemo:(compute:()=>unknown)=>compute(),useEffect:hooks.useEffect,
}));

type Node={type?:unknown;props?:Record<string,unknown>};
function all(node:unknown):Node[]{
  if(Array.isArray(node))return node.flatMap(all);
  if(!node||typeof node!=="object")return [];
  const child=node as Node;
  return [child,...all(child.props?.children)];
}
function findByLabel(tree:unknown,label:string):Node {
  return all(tree).find(n=>n.props?.["aria-label"]===label)!;
}
function findButton(tree:unknown,label:string):Node {
  function text(node:unknown):string{
    if(typeof node==="string")return node;
    return Array.isArray(node)?node.map(text).join(""):"";
  }
  return all(tree).find(n=>n.type==="button"&&text(n.props?.children).trim()===label)!;
}
function click(node:Node){return (node.props!.onClick as ()=>void|Promise<void>)();}
function type(node:Node,value:string){(node.props!.onChange as (e:{target:{value:string}})=>void)({target:{value}});}

beforeEach(()=>hooks.restart());
it.each([true,false])("does not fall back to raw Box when Run is replayed before state renders (confirmed=%s)",async accepted=>{
  const onRunCommand=vi.fn();
  const confirm=vi.fn(()=>accepted);
  const prepareExactBox=vi.fn(async()=>({cancel:vi.fn(),confirm}));
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBox});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4.125 × 2.75 × 1.9 m");
  await click(findButton(render(),"Generate Plan"));
  expect(prepareExactBox).toHaveBeenCalledWith({
    dims:[4.125,2.75,1.9],placement:{origin:{x:0,y:0,z:-.95},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  });
  const preview=render();
  expect(findByLabel(preview,"Command script (editable)").props?.readOnly).toBe(true);
  const run=findButton(preview,"Run");
  click(run);
  click(run); // Two synchronous callbacks from exactly the same committed render.
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(onRunCommand).not.toHaveBeenCalled();

  // A deliberately typed ordinary command belongs to a new render.
  type(findByLabel(render(),"Command script (editable)"),"ZoomExtents");
  click(findButton(render(),"Run"));
  expect(onRunCommand).toHaveBeenCalledTimes(1);
  expect(onRunCommand).toHaveBeenCalledWith("ZoomExtents");
});

it("does not let an old Run callback consume the newer preview",async()=>{
  const onRunCommand=vi.fn();
  const confirmOld=vi.fn(()=>true),confirmNew=vi.fn(()=>true);
  const prepareExactBox=vi.fn().mockResolvedValueOnce({cancel:vi.fn(),confirm:confirmOld})
    .mockResolvedValueOnce({cancel:vi.fn(),confirm:confirmNew});
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBox});}
  const preview=async (prompt:string)=>{
    type(findByLabel(render(),"Natural-language plan prompt"),prompt);
    await click(findButton(render(),"Generate Plan"));
    return findButton(render(),"Run");
  };
  const old=await preview("Draw a box 4 × 3 × 2 m");
  const fresh=await preview("Draw a box 5 × 3 × 2 m");
  click(old);
  expect(confirmOld).not.toHaveBeenCalled();
  expect(confirmNew).not.toHaveBeenCalled();
  click(fresh);
  expect(confirmNew).toHaveBeenCalledTimes(1);
  expect(onRunCommand).not.toHaveBeenCalled();
});

it.each([false,true])("fails closed instead of routing Box to a mesh macro (exact port rejects=%s)",async rejects=>{
  const onRunCommand=vi.fn();
  const prepareExactBox=rejects ? vi.fn(async()=>{throw Error("kernel unavailable");}) : undefined;
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBox});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4 × 3 × 2 m");
  await click(findButton(render(),"Generate Plan"));
  expect(findByLabel(render(),"Command script (editable)").props?.value).toBe("");
  expect(findButton(render(),"Run").props?.disabled).toBe(true);
  expect(onRunCommand).not.toHaveBeenCalled();
});
it("cancels an exact preview that resolves after the operator starts a new prompt",async()=>{
  const cancel=vi.fn(),confirm=vi.fn(()=>true),onRunCommand=vi.fn();
  let finish!:(receipt:{cancel:()=>void;confirm:()=>boolean})=>void;
  const prepareExactBox=vi.fn(()=>new Promise<{cancel:()=>void;confirm:()=>boolean}>(resolve=>{finish=resolve;}));
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBox});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4 × 3 × 2 m");
  await click(findButton(render(),"Generate Plan"));
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 5 × 3 × 2 m");
  finish({cancel,confirm});
  await Promise.resolve();
  expect(cancel).toHaveBeenCalledTimes(1);
  expect(confirm).not.toHaveBeenCalled();
  expect(findByLabel(render(),"Command script (editable)").props?.value).toBe("");
  expect(onRunCommand).not.toHaveBeenCalled();
});

it("keeps generated, unregistered model programs informational and never recycles them as manual scripts",async()=>{
  const onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand});}
  type(findByLabel(render(),"Natural-language plan prompt"),"build a six-floor twisted tower");
  await click(findButton(render(),"Generate Plan"));
  const proposal=render();
  const readOnly=findByLabel(proposal,"AI model proposal (read-only)");
  expect(readOnly.props?.readOnly).toBe(true);
  expect(readOnly.props?.value).toMatch(/Tower|Rectangle|Extrude/i);
  expect(findButton(proposal,"Run").props?.disabled).toBe(true);
  type(readOnly,"Box Width=5 Depth=4 Height=3");
  click(findButton(proposal,"Run"));
  expect(onRunCommand).not.toHaveBeenCalled();
  click(findButton(render(),"New manual script"));
  expect(findByLabel(render(),"Command script (editable)").props?.value).toBe("");
  type(findByLabel(render(),"Command script (editable)"),"ZoomExtents");
  click(findButton(render(),"Run"));
  expect(onRunCommand).toHaveBeenCalledTimes(1);
  expect(onRunCommand).toHaveBeenCalledWith("ZoomExtents");
});

it("binds command-line AI aliases to the same read-only proposal boundary",()=>{
  const onRunCommand=vi.fn();
  const props={open:true,onClose:()=>{},onRunCommand,promptSignal:{
    seq:1,prompt:"build a six-floor twisted tower",session:{},
  }};
  hooks.render();
  TomoAIPanel(props);
  hooks.flushEffects(); // Explicitly deliver the CLI prompt signal effect.
  hooks.render();
  const preview=TomoAIPanel(props);
  expect(findByLabel(preview,"AI model proposal (read-only)").props?.value).toMatch(/Tower|Rectangle|Extrude/i);
  const run=findButton(preview,"Run");
  expect(run.props?.disabled).toBe(true);
  click(run);
  expect(onRunCommand).not.toHaveBeenCalled();
});
