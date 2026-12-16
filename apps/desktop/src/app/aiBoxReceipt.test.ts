import { expect,it,vi } from "vitest";
import { prepareAiBoxReceipt } from "./aiBoxReceipt";
import { DocumentStore } from "./documentStore";

const prompt="Draw a box 4.125 × 2.75 × 1.9 m";
function setup(){
  const store=new DocumentStore<null>();
  let layer="A-Wall", active=true;
  const read=()=>active ? {session:store.session,revision:store.revision,layer}:null;
  const publish=vi.fn((mesh: Parameters<Parameters<typeof prepareAiBoxReceipt>[2]>[0], destination:string)=>
    store.commit({sceneMeshes:[...store.getSnapshot().sceneMeshes,{...mesh,id:"box",layer:destination}]},()=>null,()=>{}));
  return {store,read,publish,setLayer:()=>{layer="B-Wall";},block:()=>{active=false;},
    plan:()=>prepareAiBoxReceipt(prompt,read,publish)};
}

it("previews without writes, creates one exact box, and undoes it in one change",()=>{
  const {store,publish,plan}=setup();
  const p=plan()!;
  expect(p.layer).toBe("A-Wall");
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
  expect(publish).not.toHaveBeenCalled();
  expect(p.confirm()).toBe(true);
  expect(p.confirm()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(1);
  const m=store.getSnapshot().sceneMeshes[0];
  expect(m.layer).toBe("A-Wall");
  const dims=[0,1,2].map(i=>Math.max(...m.positions.map(v=>v[i]))-Math.min(...m.positions.map(v=>v[i])));
  expect(dims).toEqual([4.125,2.75,1.9]);
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
});
it.each(["layer","revision","new project","blocked","cancelled"])("cannot apply an old receipt after %s", state=>{
  const {store,publish,plan,setLayer,block}=setup();
  const p=plan()!;
  if(state==="layer") setLayer();
  if(state==="revision") store.commit({},()=>null,()=>{});
  if(state==="new project") store.commit({exactRegistry:null,sceneCurves:[],sceneMeshes:[]},()=>null,()=>{},"replace");
  if(state==="blocked") block();
  if(state==="cancelled") p.cancel();
  expect(p.confirm()).toBe(false);
  expect(publish).not.toHaveBeenCalled();
});
it.each(["Box Width=4 Depth=3 Height=2","create a schematic massing","Draw a box 1e100 × 2 × 3 m"])(
  "does not grant a transaction to %s",text=>{
    const {read,publish}=setup();
    expect(prepareAiBoxReceipt(text,read,publish)).toBeNull();
  });
