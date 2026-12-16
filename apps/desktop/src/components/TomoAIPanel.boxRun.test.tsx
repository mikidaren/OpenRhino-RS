import {beforeEach, expect, it, vi} from "vitest";
import {TomoAIPanel} from "./TomoAIPanel";

const hooks=vi.hoisted(()=>{
  let index=0;
  let slots:unknown[]=[];
  function position<T>(init:()=>T):[number,T] {
    const i=index++;
    if (!(i in slots)) slots[i]=init();
    return [i,slots[i] as T];
  }
  return {
    restart(){index=0;slots=[];},
    render(){index=0;},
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
  useMemo:(compute:()=>unknown)=>compute(),useEffect:()=>undefined,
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
  const prepareBox=()=>({layer:"Default",cancel:vi.fn(),confirm});
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareBox});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4.125 × 2.75 × 1.9 m");
  await click(findButton(render(),"Generate Plan"));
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
  const prepareBox=vi.fn().mockReturnValueOnce({layer:"Default",cancel:vi.fn(),confirm:confirmOld})
    .mockReturnValueOnce({layer:"Default",cancel:vi.fn(),confirm:confirmNew});
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareBox});}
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
